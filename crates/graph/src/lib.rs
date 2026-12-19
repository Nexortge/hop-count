//! Network core: the network of artists and their connections.
//!
//! The ingest builds a [`Network`] with a [`NetworkBuilder`] and stores it
//! with [`Network::save`]; the server loads it with [`Network::load`] and asks
//! it two questions: [`Network::find_artists`] and [`Network::search`]. For
//! each artist found, [`Network::detail`] tells namesakes apart.
//!
//! The proof track of every connection is not in the network, but in a
//! SQLite file on disk ([`Proofs`]): it is only needed for the few hops of a
//! path that was found.
//!
//! From the outside, artists are addressed by their Discogs id. Internally the
//! network is a CSR adjacency: flat arrays with, per artist, an offset into
//! the list of neighbors.

use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path as FsPath;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

mod names;
mod proofs;

use names::{NameIndex, NameKind, Quality, TypoAutomata};
pub use proofs::{PROOFS_FILE, Proof, Proofs};

/// File name of the network in the build directory.
pub const NETWORK_FILE: &str = "network.bin";

const MAGIC: &[u8; 8] = b"HOPNET\0\0";
const FORMAT_VERSION: u32 = 5;

/// Discogs id of an artist.
pub type DiscogsId = u32;

/// Index of an artist within the network.
type ArtistIndex = u32;

/// Identifies one track made together, across all its versions, for
/// [`NetworkBuilder::connect`]: the same two artists connected again on
/// the same track don't make the connection heavier.
pub type TrackId = u64;

/// The kind of connection between two artists.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Feature,
    Production,
    Member,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Feature, Kind::Production, Kind::Member];

    /// The name in the API and the proof file: "feature", "production" or
    /// "member".
    pub fn name(self) -> &'static str {
        match self {
            Kind::Feature => "feature",
            Kind::Production => "production",
            Kind::Member => "member",
        }
    }

    /// The kind with this [`Kind::name`].
    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// What proves a connection, as the ingest finds it: a track, a release, or
/// for a member the group. Of all the evidence for a connection, the best
/// known becomes its proof track (see [`Proof`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Evidence {
    /// The track, or the release or group if that is the proof.
    pub title: String,
    /// The credit as printed on the record, for example "Featuring".
    pub credit: String,
    /// The album (release) the track is on; `None` if the proof is not a
    /// track but the release itself (a producer of the whole album) or a
    /// group.
    pub album: Option<String>,
    pub year: Option<u16>,
    /// The Discogs master and release, for the cover.
    pub master: Option<u32>,
    pub release: Option<u32>,
    /// How well known the track is: the number of releases of its master,
    /// 1 for a release without a master, 0 for a group.
    pub master_releases: u32,
    /// The artists that were credited under an alias, with that alias.
    pub credited_as: Vec<CreditedAs>,
}

impl Evidence {
    /// Whether this is better proof than `other`: a track before a whole
    /// release or a group, then the track whose master has the most
    /// releases, then the earliest, then the lowest release id.
    fn better_than(&self, other: &Evidence) -> bool {
        self.rank() > other.rank()
    }

    /// Whether this is a track (or whole release) the two made together,
    /// rather than a group they are both in.
    fn is_made_together(&self) -> bool {
        self.release.is_some()
    }

    fn rank(&self) -> impl Ord {
        (
            self.album.is_some(),
            self.master_releases,
            std::cmp::Reverse(self.year.unwrap_or(u16::MAX)),
            std::cmp::Reverse(self.release.unwrap_or(u32::MAX)),
        )
    }
}

/// An artist credited under one of their aliases.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CreditedAs {
    /// The Discogs id of the alias, such as that of Viktor Vaughn.
    pub id: DiscogsId,
    /// The alias's name, such as "Viktor Vaughn".
    pub name: String,
}

/// The names of an artist, for [`NetworkBuilder::name_artist`].
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ArtistNames {
    /// The Discogs id the artist is known by from the outside.
    pub id: DiscogsId,
    /// The name shown.
    pub name: String,
    /// The Discogs ids of the aliases merged into this artist; they lead to
    /// this artist too.
    pub alias_ids: Vec<DiscogsId>,
    /// The names of those aliases.
    pub aliases: Vec<String>,
    /// Other spellings of the name and the aliases (Discogs: name variations).
    pub variations: Vec<String>,
}

/// The names of an artist in the network, as [`Network::names`] gives them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Names<'a> {
    pub name: &'a str,
    pub aliases: Vec<&'a str>,
    pub variations: Vec<&'a str>,
}

/// An artist as the network knows them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Artist<'a> {
    pub id: DiscogsId,
    pub name: &'a str,
}

/// One hop in a path, or any connection between two artists. Its proof
/// track is in [`Proofs`].
#[derive(Clone, Copy, Debug)]
pub struct Hop {
    pub kind: Kind,
    /// Number of different tracks the two artists made together; being in
    /// a group counts as one.
    pub weight: u32,
    /// The two only share tracks with more than three artists (a posse
    /// cut). Such a connection is kept, but a path never uses it.
    pub large_tracks_only: bool,
}

/// A path: `hops[i]` is the connection between `artists[i]` and `artists[i + 1]`.
#[derive(Clone, Debug)]
pub struct Path<'a> {
    pub artists: Vec<Artist<'a>>,
    pub hops: Vec<Hop>,
}

/// What [`Network::search`] found, and what it looked at on the way.
#[derive(Clone, Debug)]
pub struct Search<'a> {
    /// `None` if there is no path.
    pub path: Option<Path<'a>>,
    /// Number of connections the search looked at.
    pub checked: u64,
    /// Up to [`VISITED_NAMES`] artists the search reached, the best
    /// connected ones, in the order it reached them; for the search
    /// animation. Each name once, and never the two artists searched
    /// between.
    pub visited: Vec<Artist<'a>>,
}

/// The most artists [`Search::visited`] names.
pub const VISITED_NAMES: usize = 12;

/// The most artists [`Network::find_artists`] finds.
pub const FOUND_ARTISTS: usize = 10;

/// What tells an artist apart from namesakes, as [`Network::detail`] gives
/// it: such as "active 2006–2024 · 340 releases · among others with Rihanna".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Detail<'a> {
    /// Number of releases the artist made music on, of those that make
    /// connections.
    pub releases: u32,
    /// The first and the last year of those releases; `None` if none has a
    /// year.
    pub years: Option<(u16, u16)>,
    /// The artist with whom they made the most tracks; `None` without
    /// connections a path can use.
    pub partner: Option<Artist<'a>>,
}

/// The loaded network, ready to be searched.
#[derive(Serialize, Deserialize)]
pub struct Network {
    /// Per artist, the Discogs id and the name shown.
    ids: Vec<DiscogsId>,
    names: Vec<String>,
    /// Per artist, the names of the merged aliases:
    /// `aliases[alias_offsets[a]..alias_offsets[a + 1]]`.
    alias_offsets: Vec<u32>,
    aliases: Vec<String>,
    /// The same for the name variations.
    variation_offsets: Vec<u32>,
    variations: Vec<String>,
    /// Discogs ids of merged aliases and the artist they lead to.
    alias_ids: Vec<(DiscogsId, ArtistIndex)>,
    /// Every name of every artist, to find them by.
    name_index: NameIndex,
    /// Per artist, the releases they made music on.
    releases: Vec<Releases>,
    /// Every connection appears twice in the flat arrays (a → b and b → a);
    /// each such position is called a slot. The slots `offsets[a]..offsets[a + 1]`
    /// belong to artist `a`, and `neighbors[slot]` is the artist on the other side.
    offsets: Vec<u32>,
    neighbors: Vec<ArtistIndex>,
    kinds: Vec<Kind>,
    weights: Vec<u32>,
    /// Per slot: see [`Hop::large_tracks_only`].
    large_tracks_only: Vec<bool>,
    #[serde(skip)]
    by_id: HashMap<DiscogsId, ArtistIndex>,
    #[serde(skip)]
    typos: TypoAutomata,
}

impl Network {
    /// Loads a network previously stored with [`Network::save`].
    pub fn load(path: &FsPath) -> anyhow::Result<Self> {
        let mut file = BufReader::new(
            File::open(path).with_context(|| format!("cannot open {}", path.display()))?,
        );
        let mut header = [0u8; 12];
        file.read_exact(&mut header)?;
        if &header[..8] != MAGIC {
            bail!("{} is not a Hop Count network", path.display());
        }
        let version = u32::from_le_bytes(header[8..].try_into()?);
        if version != FORMAT_VERSION {
            bail!(
                "{} has format version {version}, expected {FORMAT_VERSION}: run the ingest again",
                path.display()
            );
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let mut network: Network = postcard::from_bytes(&bytes)?;
        network.by_id = index_by_id(HashMap::new(), &network.ids, &network.alias_ids);
        Ok(network)
    }

    /// Stores the network as a compact binary file. It is written to a
    /// temporary file first, so an interrupted run never leaves a half-written
    /// network behind.
    pub fn save(&self, path: &FsPath) -> anyhow::Result<()> {
        let temp = path.with_extension("tmp");
        let mut file = BufWriter::new(
            File::create(&temp).with_context(|| format!("cannot create {}", temp.display()))?,
        );
        file.write_all(MAGIC)?;
        file.write_all(&FORMAT_VERSION.to_le_bytes())?;
        file.write_all(&postcard::to_stdvec(self)?)?;
        file.into_inner()?.sync_all()?;
        std::fs::rename(&temp, path)
            .with_context(|| format!("cannot create {}", path.display()))?;
        Ok(())
    }

    /// Number of artists in the network.
    pub fn artist_count(&self) -> usize {
        self.ids.len()
    }

    /// Number of connections a path can use.
    pub fn connection_count(&self) -> usize {
        self.neighbors.len() / 2 - self.large_track_connection_count()
    }

    /// Number of connections only on tracks with more than three artists,
    /// which a path doesn't use.
    pub fn large_track_connection_count(&self) -> usize {
        self.large_tracks_only.iter().filter(|&&flag| flag).count() / 2
    }

    /// The connection between two artists, if there is one, including one
    /// that a path doesn't use.
    pub fn connection(&self, a: DiscogsId, b: DiscogsId) -> Option<Hop> {
        let a = *self.by_id.get(&a)?;
        let b = *self.by_id.get(&b)?;
        self.slots_of(a)
            .find(|&slot| self.neighbors[slot] == b)
            .map(|slot| self.hop_at(slot))
    }

    /// The artist with this Discogs id, if it is in the network. The id of
    /// a merged alias gives the artist it was merged into.
    pub fn artist(&self, id: DiscogsId) -> Option<Artist<'_>> {
        self.by_id.get(&id).map(|&artist| self.artist_at(artist))
    }

    /// All names of the artist with this Discogs id (or the id of a merged
    /// alias).
    pub fn names(&self, id: DiscogsId) -> Option<Names<'_>> {
        let artist = *self.by_id.get(&id)? as usize;
        Some(Names {
            name: &self.names[artist],
            aliases: self.aliases_of(artist).iter().map(String::as_str).collect(),
            variations: self
                .variations_of(artist)
                .iter()
                .map(String::as_str)
                .collect(),
        })
    }

    /// Finds up to [`FOUND_ARTISTS`] artists by name: the name shown, an
    /// alias or a name variation, ignoring case, accents and punctuation.
    /// Under three letters only the exact name counts, and name variations
    /// only from four.
    ///
    /// Exact names and names that start with the query (while typing) go
    /// first, the best known first: the most releases, where an exact name
    /// counts ten times its releases ("the" finds The Beatles before an
    /// artist called The, but "air" finds Air before Air Supply). Then
    /// names with one typo, then with two, again the best known first. A
    /// match on a name variation counts a tenth of the releases: Discogs
    /// makes one of every way an artist was credited, mistakes included
    /// (Brahms credited as "Mozart"), and Pete Drake, credited "Drake" on
    /// some records, shouldn't go before Drake. Still Wolfgang Amadeus
    /// Mozart goes before the artists called just Mozart.
    pub fn find_artists(&self, query: &str) -> Vec<Artist<'_>> {
        let hits = self.name_index.find(query, FOUND_ARTISTS, &self.typos);
        let mut hits: Vec<_> = hits.into_iter().collect();
        hits.sort_unstable_by_key(|&(artist, hit)| {
            let artist = artist as usize;
            // In tenths of a release.
            let mut weight = u64::from(self.releases[artist].count);
            if hit.kind == NameKind::Name {
                weight *= 10;
            }
            if hit.quality == Quality::Exact {
                weight *= 10;
            }
            (hit.quality.tier(), Reverse(weight), self.ids[artist])
        });
        hits.truncate(FOUND_ARTISTS);
        hits.into_iter()
            .map(|(artist, _)| self.artist_at(artist))
            .collect()
    }

    /// What tells the artist with this Discogs id (or that of a merged
    /// alias) apart from namesakes.
    pub fn detail(&self, id: DiscogsId) -> Option<Detail<'_>> {
        let artist = *self.by_id.get(&id)?;
        let at = artist as usize;
        // The most tracks together; of equally many, the best known.
        let partner = self
            .slots_of(artist)
            .filter(|&slot| !self.large_tracks_only[slot])
            .max_by_key(|&slot| {
                let other = self.neighbors[slot] as usize;
                (
                    self.weights[slot],
                    self.releases[other].count,
                    Reverse(self.ids[other]),
                )
            })
            .map(|slot| self.artist_at(self.neighbors[slot]));
        Some(Detail {
            releases: self.releases[at].count,
            years: self.releases[at].years(),
            partner,
        })
    }

    /// Searches the path from `from` to `to`: the fewest hops, and of all
    /// paths that short the strongest, with the highest sum of
    /// [`Hop::weight`]. There is no maximum number of hops; a connection
    /// only on tracks with more than three artists is never used. `None` if
    /// either artist is not in the network.
    ///
    /// The search goes breadth-first from both artists at once, a whole
    /// layer at a time, always on the side with the smaller layer, until
    /// the two meet.
    pub fn search(&self, from: DiscogsId, to: DiscogsId) -> Option<Search<'_>> {
        let from = *self.by_id.get(&from)?;
        let to = *self.by_id.get(&to)?;
        let mut sides = [Side::new(from), Side::new(to)];
        let mut trace = Trace::new(from, to);

        let meeting = if from == to {
            Some(from)
        } else {
            loop {
                if sides.iter().any(|side| side.layer.is_empty()) {
                    break None;
                }
                let smaller = usize::from(sides[1].layer.len() < sides[0].layer.len());
                self.expand(&mut sides[smaller], &mut trace);
                let (side, other) = (&sides[smaller], &sides[1 - smaller]);
                // The new layer is the first to touch the other side, so
                // every artist where they touch lies on a shortest path;
                // the strongest such path wins. Ties go to the first.
                let best = side
                    .layer
                    .iter()
                    .filter_map(|&artist| {
                        let there = other.reached.get(&artist)?;
                        Some((side.reached[&artist].strength + there.strength, artist))
                    })
                    .reduce(|best, next| if next.0 > best.0 { next } else { best });
                if let Some((_, artist)) = best {
                    break Some(artist);
                }
            }
        };

        let path = meeting.map(|meeting| {
            // From `from` to where the two met, then on to `to`.
            let (mut artists, mut slots) = sides[0].path_back(self, meeting);
            artists.reverse();
            slots.reverse();
            let (to_artists, to_slots) = sides[1].path_back(self, meeting);
            artists.extend(&to_artists[1..]);
            slots.extend(to_slots);
            Path {
                artists: artists.into_iter().map(|a| self.artist_at(a)).collect(),
                hops: slots.into_iter().map(|slot| self.hop_at(slot)).collect(),
            }
        });
        Some(Search {
            path,
            checked: trace.checked,
            visited: trace.visited(self),
        })
    }

    /// Reaches the next layer of `side` from its current one.
    fn expand(&self, side: &mut Side, trace: &mut Trace) {
        let depth = side.depth + 1;
        let mut next_layer = Vec::new();
        for &artist in &side.layer {
            let strength = side.reached[&artist].strength;
            for slot in self.slots_of(artist) {
                if self.large_tracks_only[slot] {
                    continue;
                }
                let next = self.neighbors[slot];
                // Count every connection once: not again back to the layer
                // before, and within one layer only from the lower end.
                let looked_at_before = side.reached.get(&next).is_some_and(|known| {
                    known.depth + 2 == depth || (known.depth + 1 == depth && next < artist)
                });
                if !looked_at_before {
                    trace.checked += 1;
                }
                let reached = Reached {
                    depth,
                    strength: strength + u64::from(self.weights[slot]),
                    via: Some(slot as u32),
                };
                match side.reached.entry(next) {
                    Entry::Vacant(entry) => {
                        entry.insert(reached);
                        next_layer.push(next);
                        trace.reach(next, self.slots_of(next).len());
                    }
                    // Reached before in this same layer: keep the strongest
                    // path there.
                    Entry::Occupied(mut entry) => {
                        let known = entry.get_mut();
                        if known.depth == depth && reached.strength > known.strength {
                            *known = reached;
                        }
                    }
                }
            }
        }
        side.depth = depth;
        side.layer = next_layer;
    }

    fn aliases_of(&self, artist: usize) -> &[String] {
        &self.aliases[self.alias_offsets[artist] as usize..self.alias_offsets[artist + 1] as usize]
    }

    fn variations_of(&self, artist: usize) -> &[String] {
        &self.variations
            [self.variation_offsets[artist] as usize..self.variation_offsets[artist + 1] as usize]
    }

    fn artist_at(&self, artist: ArtistIndex) -> Artist<'_> {
        Artist {
            id: self.ids[artist as usize],
            name: &self.names[artist as usize],
        }
    }

    /// The connection at `slot`.
    fn hop_at(&self, slot: usize) -> Hop {
        Hop {
            kind: self.kinds[slot],
            weight: self.weights[slot],
            large_tracks_only: self.large_tracks_only[slot],
        }
    }

    fn slots_of(&self, artist: ArtistIndex) -> std::ops::Range<usize> {
        self.offsets[artist as usize] as usize..self.offsets[artist as usize + 1] as usize
    }

    /// The artist at whom connection `slot` starts.
    fn owner_of_slot(&self, slot: usize) -> ArtistIndex {
        // `offsets` is ascending: the last artist with offset <= slot.
        (self
            .offsets
            .partition_point(|&offset| offset as usize <= slot)
            - 1) as ArtistIndex
    }
}

/// One side of a [`Network::search`]: everything reached from one artist.
struct Side {
    /// Every artist this side reached, and how.
    reached: HashMap<ArtistIndex, Reached>,
    /// The artists reached last, `depth` hops away.
    layer: Vec<ArtistIndex>,
    depth: u32,
}

/// How a [`Side`] reached an artist.
struct Reached {
    /// Number of hops from where the side started.
    depth: u32,
    /// The highest sum of weights of a path there in `depth` hops.
    strength: u64,
    /// The slot through which that path comes in; `None` for the start.
    via: Option<u32>,
}

impl Side {
    /// A side that has only reached `start`.
    fn new(start: ArtistIndex) -> Side {
        let reached = Reached {
            depth: 0,
            strength: 0,
            via: None,
        };
        Side {
            reached: HashMap::from([(start, reached)]),
            layer: vec![start],
            depth: 0,
        }
    }

    /// The strongest path from `artist` back to where this side started:
    /// the artists,
    /// and the slots between them (`slots[i]` connects `artists[i]` and
    /// `artists[i + 1]`).
    fn path_back(&self, network: &Network, artist: ArtistIndex) -> (Vec<ArtistIndex>, Vec<usize>) {
        let (mut artists, mut slots) = (vec![artist], Vec::new());
        let mut artist = artist;
        while let Some(slot) = self.reached[&artist].via {
            let slot = slot as usize;
            artist = network.owner_of_slot(slot);
            artists.push(artist);
            slots.push(slot);
        }
        (artists, slots)
    }
}

/// What a [`Network::search`] looked at, for the search animation.
struct Trace {
    /// Number of connections looked at; see [`Search::checked`].
    checked: u64,
    /// The two artists searched between, never named.
    ends: [ArtistIndex; 2],
    /// Number of artists reached so far, by both sides.
    reached_count: u64,
    /// The best-connected artists reached: (connections, `Reverse` of
    /// when, artist). The least connected of them on top.
    best: BinaryHeap<Reverse<(usize, Reverse<u64>, ArtistIndex)>>,
}

impl Trace {
    /// Nothing looked at yet, on a search from `from` to `to`.
    fn new(from: ArtistIndex, to: ArtistIndex) -> Trace {
        Trace {
            checked: 0,
            ends: [from, to],
            reached_count: 0,
            best: BinaryHeap::with_capacity(VISITED_NAMES + 1),
        }
    }

    /// One side of the search reached `artist`, who has `connections`
    /// connections. The other side may reach them too.
    fn reach(&mut self, artist: ArtistIndex, connections: usize) {
        self.reached_count += 1;
        if self.ends.contains(&artist) {
            return;
        }
        let candidate = Reverse((connections, Reverse(self.reached_count), artist));
        let full = self.best.len() == VISITED_NAMES;
        // `Reverse`: smaller is better connected.
        if full && self.best.peek().is_some_and(|least| candidate >= *least) {
            return;
        }
        if self
            .best
            .iter()
            .any(|Reverse((_, _, known))| *known == artist)
        {
            return;
        }
        if full {
            self.best.pop();
        }
        self.best.push(candidate);
    }

    /// The best-connected artists reached, in the order they were reached,
    /// each name once: namesakes would look like one artist twice.
    fn visited<'a>(&self, network: &'a Network) -> Vec<Artist<'a>> {
        let mut best: Vec<_> = self.best.iter().map(|Reverse(entry)| *entry).collect();
        best.sort_unstable_by_key(|&(_, Reverse(when), _)| when);
        let mut visited: Vec<Artist<'a>> = Vec::with_capacity(best.len());
        for (_, _, artist) in best {
            let artist = network.artist_at(artist);
            if !visited.iter().any(|known| known.name == artist.name) {
                visited.push(artist);
            }
        }
        visited
    }
}

/// The releases an artist made music on: how many, and the first and last
/// year among them; see [`Detail`].
#[derive(Serialize, Deserialize, Clone, Copy, Default)]
struct Releases {
    count: u32,
    /// 0 while none has a year; kept this small for ten million artists.
    first_year: u16,
    last_year: u16,
}

impl Releases {
    fn add(&mut self, year: Option<u16>) {
        self.count += 1;
        if let Some(year) = year.filter(|&year| year > 0) {
            if self.first_year == 0 || year < self.first_year {
                self.first_year = year;
            }
            self.last_year = self.last_year.max(year);
        }
    }

    fn years(self) -> Option<(u16, u16)> {
        (self.first_year != 0).then_some((self.first_year, self.last_year))
    }
}

/// Builds a [`Network`] from artists and connections.
#[derive(Default)]
pub struct NetworkBuilder {
    ids: Vec<DiscogsId>,
    names: Vec<String>,
    /// See [`ArtistNames`]; filled in by `name_artist`, per artist.
    aliases: Vec<(ArtistIndex, String)>,
    variations: Vec<(ArtistIndex, String)>,
    alias_ids: Vec<(DiscogsId, ArtistIndex)>,
    by_id: HashMap<DiscogsId, ArtistIndex>,
    /// Per artist, see [`Detail`].
    releases: Vec<Releases>,
    connections: HashMap<(ArtistIndex, ArtistIndex), Connection>,
    /// Per connection, the tracks it was made on so far. Kept apart from
    /// `connections`, so that a connection on one track (most of them)
    /// takes no room for a list.
    tracks: HashSet<(ArtistIndex, ArtistIndex, TrackId)>,
}

struct Connection {
    kind: Kind,
    weight: u32,
    /// The best evidence so far: the proof track.
    evidence: Evidence,
    large_tracks_only: bool,
    /// One is a member of the other, a group: the kind stays `Member`.
    member: bool,
}

impl Connection {
    /// Number of other tracks the two made together, besides the proof.
    fn others(&self) -> u32 {
        let tracks = self.weight - u32::from(self.member);
        tracks.saturating_sub(u32::from(self.evidence.is_made_together()))
    }
}

impl NetworkBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an artist. If the id already exists, the first name is kept.
    pub fn add_artist(&mut self, id: DiscogsId, name: &str) {
        self.index_of(id, name);
    }

    /// Whether an artist with this id was added (or connected).
    pub fn contains(&self, id: DiscogsId) -> bool {
        self.by_id.contains_key(&id)
    }

    /// The name of the artist with this id so far, if they were added.
    pub fn name_of(&self, id: DiscogsId) -> Option<&str> {
        self.by_id
            .get(&id)
            .map(|&artist| self.names[artist as usize].as_str())
    }

    /// Gives the artist added under `key` all their names, and from the
    /// outside the id `names.id`; adds the artist if `key` is new. Call it
    /// once per artist. The id `key` itself should be `names.id` or one of
    /// `names.alias_ids`, or it no longer leads to the artist.
    pub fn name_artist(&mut self, key: DiscogsId, names: ArtistNames) {
        let artist = self.index_of(key, &names.name);
        self.ids[artist as usize] = names.id;
        self.names[artist as usize] = names.name;
        self.alias_ids
            .extend(names.alias_ids.into_iter().map(|id| (id, artist)));
        self.aliases
            .extend(names.aliases.into_iter().map(|name| (artist, name)));
        self.variations
            .extend(names.variations.into_iter().map(|name| (artist, name)));
    }

    /// Counts one more release for the artist with this id (added before),
    /// for [`Network::detail`]: call it once per release they are credited
    /// on, with its year. An unknown id is ignored.
    pub fn add_release(&mut self, id: DiscogsId, year: Option<u16>) {
        let Some(&artist) = self.by_id.get(&id) else {
            return;
        };
        self.releases[artist as usize].add(year);
    }

    /// Connects two artists on `track`. Each time the same two are connected
    /// on another track, the connection's weight goes up by one. The best
    /// evidence becomes the proof track (see [`Evidence`]), and the
    /// connection gets its kind. Unknown artists are added with `name`.
    pub fn connect(
        &mut self,
        a: (DiscogsId, &str),
        b: (DiscogsId, &str),
        kind: Kind,
        evidence: Evidence,
        track: TrackId,
    ) {
        self.add_connection(a, b, kind, evidence, Some(track), false);
    }

    /// Like [`NetworkBuilder::connect`], for two artists on a track with
    /// more than three artists. If the two are never connected otherwise,
    /// the connection gets the flag [`Hop::large_tracks_only`]. Once they
    /// are, only that other evidence can be the proof.
    pub fn connect_on_large_track(
        &mut self,
        a: (DiscogsId, &str),
        b: (DiscogsId, &str),
        kind: Kind,
        evidence: Evidence,
        track: TrackId,
    ) {
        self.add_connection(a, b, kind, evidence, Some(track), true);
    }

    /// Connects a member with their group. Being in the group counts as one
    /// track made together, and the connection's kind is `Member`, whatever
    /// track becomes the proof.
    pub fn connect_member(
        &mut self,
        group: (DiscogsId, &str),
        member: (DiscogsId, &str),
        evidence: Evidence,
    ) {
        self.add_connection(group, member, Kind::Member, evidence, None, false);
    }

    /// `track` is `None` for a member and their group.
    fn add_connection(
        &mut self,
        (a, a_name): (DiscogsId, &str),
        (b, b_name): (DiscogsId, &str),
        kind: Kind,
        evidence: Evidence,
        track: Option<TrackId>,
        large_tracks_only: bool,
    ) {
        let a = self.index_of(a, a_name);
        let b = self.index_of(b, b_name);
        if a == b {
            return;
        }
        let key = (a.min(b), a.max(b));
        let member = track.is_none();
        let new_track = match track {
            Some(track) => self.tracks.insert((key.0, key.1, track)),
            None => true,
        };
        let Some(connection) = self.connections.get_mut(&key) else {
            self.connections.insert(
                key,
                Connection {
                    kind,
                    weight: 1,
                    evidence,
                    large_tracks_only,
                    member,
                },
            );
            return;
        };
        if member && connection.member {
            return;
        }
        if new_track {
            connection.weight += 1;
        }
        connection.member |= member;
        // Evidence on a large track never replaces other evidence.
        let better = match (connection.large_tracks_only, large_tracks_only) {
            (true, false) => true,
            (false, true) => false,
            _ => evidence.better_than(&connection.evidence),
        };
        if better {
            connection.evidence = evidence;
            connection.kind = kind;
        }
        connection.large_tracks_only &= large_tracks_only;
        if connection.member {
            connection.kind = Kind::Member;
        }
    }

    /// The network, and the proof track of every connection, for
    /// [`Proofs::write`].
    pub fn build(self) -> (Network, Vec<Proof>) {
        let artist_count = self.ids.len();

        // Every connection goes into the adjacency twice: a → b and b → a.
        let mut degree = vec![0u32; artist_count];
        for &(a, b) in self.connections.keys() {
            degree[a as usize] += 1;
            degree[b as usize] += 1;
        }
        let mut offsets = Vec::with_capacity(artist_count + 1);
        offsets.push(0u32);
        for d in &degree {
            offsets.push(offsets.last().unwrap() + d);
        }

        let slot_count = *offsets.last().unwrap() as usize;
        let mut neighbors = vec![0; slot_count];
        let mut kinds = vec![Kind::Feature; slot_count];
        let mut weights = vec![0; slot_count];
        let mut large_tracks_only = vec![false; slot_count];
        let mut next = offsets[..artist_count].to_vec();

        let mut alias_ids = self.alias_ids;
        alias_ids.sort_unstable();
        alias_ids.dedup();
        // Every key an artist was added under is their own id or an alias
        // id, so the builder's index can be reused.
        let by_id = index_by_id(self.by_id, &self.ids, &alias_ids);

        // Fixed order, so the same input produces the same file.
        let mut connections: Vec<_> = self.connections.into_iter().collect();
        connections.sort_unstable_by_key(|(key, _)| *key);
        let mut proofs = Vec::with_capacity(connections.len());
        for ((a, b), connection) in connections {
            for (from, to) in [(a, b), (b, a)] {
                let slot = next[from as usize] as usize;
                next[from as usize] += 1;
                neighbors[slot] = to;
                kinds[slot] = connection.kind;
                weights[slot] = connection.weight;
                large_tracks_only[slot] = connection.large_tracks_only;
            }
            // The alias an artist was credited under, if not the name shown.
            let credited_as = |artist: ArtistIndex| {
                connection
                    .evidence
                    .credited_as
                    .iter()
                    .find(|alias| {
                        by_id.get(&alias.id) == Some(&artist)
                            && alias.name != self.names[artist as usize]
                    })
                    .map(|alias| alias.name.clone())
            };
            proofs.push(Proof {
                from: self.ids[a as usize],
                to: self.ids[b as usize],
                kind: connection.kind,
                others: connection.others(),
                from_as: credited_as(a),
                to_as: credited_as(b),
                title: connection.evidence.title,
                credit: connection.evidence.credit,
                album: connection.evidence.album,
                year: connection.evidence.year,
                master: connection.evidence.master,
                release: connection.evidence.release,
            });
        }

        let name_index = NameIndex::build(
            self.names
                .iter()
                .enumerate()
                .map(|(artist, name)| (artist as ArtistIndex, NameKind::Name, name.as_str()))
                .chain(
                    self.aliases
                        .iter()
                        .map(|(artist, name)| (*artist, NameKind::Name, name.as_str())),
                )
                .chain(
                    self.variations
                        .iter()
                        .map(|(artist, name)| (*artist, NameKind::Variation, name.as_str())),
                ),
        );
        let (alias_offsets, aliases) = flatten(artist_count, self.aliases);
        let (variation_offsets, variations) = flatten(artist_count, self.variations);
        let network = Network {
            by_id,
            typos: TypoAutomata::default(),
            name_index,
            releases: self.releases,
            ids: self.ids,
            names: self.names,
            alias_offsets,
            aliases,
            variation_offsets,
            variations,
            alias_ids,
            offsets,
            neighbors,
            kinds,
            weights,
            large_tracks_only,
        };
        (network, proofs)
    }

    fn index_of(&mut self, id: DiscogsId, name: &str) -> ArtistIndex {
        if let Some(&artist) = self.by_id.get(&id) {
            return artist;
        }
        let artist = self.ids.len() as ArtistIndex;
        self.ids.push(id);
        self.names.push(name.to_owned());
        self.releases.push(Releases::default());
        self.by_id.insert(id, artist);
        artist
    }
}

/// Names per artist as one flat list with offsets: the names of artist `a`
/// are `flat[offsets[a]..offsets[a + 1]]`, in the order they were given.
fn flatten(artist_count: usize, mut names: Vec<(ArtistIndex, String)>) -> (Vec<u32>, Vec<String>) {
    names.sort_by_key(|&(artist, _)| artist);
    let mut offsets = vec![0u32; artist_count + 1];
    for &(artist, _) in &names {
        offsets[artist as usize + 1] += 1;
    }
    for artist in 0..artist_count {
        offsets[artist + 1] += offsets[artist];
    }
    (offsets, names.into_iter().map(|(_, name)| name).collect())
}

/// Every Discogs id that leads to an artist: their own, and those of the
/// aliases merged into them. Added to `by_id`.
fn index_by_id(
    mut by_id: HashMap<DiscogsId, ArtistIndex>,
    ids: &[DiscogsId],
    alias_ids: &[(DiscogsId, ArtistIndex)],
) -> HashMap<DiscogsId, ArtistIndex> {
    by_id.extend(alias_ids.iter().copied());
    by_id.extend(
        ids.iter()
            .enumerate()
            .map(|(artist, &id)| (id, artist as ArtistIndex)),
    );
    by_id
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evidence(title: &str, release: Option<u32>) -> Evidence {
        Evidence {
            title: title.to_owned(),
            credit: String::new(),
            album: release.map(|_| "Album".to_owned()),
            year: None,
            master: None,
            release,
            master_releases: u32::from(release.is_some()),
            credited_as: Vec::new(),
        }
    }

    #[test]
    fn a_group_as_proof_leaves_every_track_made_together_among_the_others() {
        // The two only share a posse cut; the group is the proof a path can use.
        let mut builder = NetworkBuilder::new();
        let (group, member) = ((1, "Group"), (2, "Member"));
        builder.connect_on_large_track(
            group,
            member,
            Kind::Feature,
            evidence("Posse Cut", Some(100)),
            7,
        );
        builder.connect_member(group, member, evidence("Group", None));

        let (network, proofs) = builder.build();

        let hop = network.connection(1, 2).unwrap();
        assert_eq!(
            (hop.kind, hop.weight, hop.large_tracks_only),
            (Kind::Member, 2, false)
        );
        assert_eq!(proofs[0].title, "Group");
        assert_eq!(proofs[0].others, 1);
    }
}
