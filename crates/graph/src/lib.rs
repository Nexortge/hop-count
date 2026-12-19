//! Network core: the network of artists and their connections.
//!
//! The ingest builds a [`Network`] with a [`NetworkBuilder`] and stores it
//! with [`Network::save`]; the server loads it with [`Network::load`] and asks
//! it three questions: [`Network::find_artists`], [`Network::search`] and
//! [`Network::strongest_routes`]. For each artist found, [`Network::detail`]
//! tells namesakes apart.
//!
//! The proof track of every connection is not in the network, but in a
//! SQLite file on disk ([`Proofs`]): it is only needed for the few hops of a
//! path that was found.
//!
//! From the outside, artists are addressed by their Discogs id. Internally the
//! network is a CSR adjacency: flat arrays with, per artist, an offset into
//! the list of neighbors. Everything is kept in flat arrays, with no
//! allocation per artist, so the network of millions of artists stays small
//! in memory (see [`Network::memory`]).

use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path as FsPath;
use std::sync::Arc;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

mod names;
mod proofs;

use names::{NameIndex, NameKind, Quality, TypoAutomata};
pub use proofs::{PROOFS_FILE, Proof, Proofs};

/// File name of the network in the build directory.
pub const NETWORK_FILE: &str = "network.bin";

const MAGIC: &[u8; 8] = b"HOPNET\0\0";
const FORMAT_VERSION: u32 = 6;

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

/// One line of the credits under the title of a proof track, such as
/// "Featuring: Drake": a role, and the artists credited with it by the names
/// printed on the record, in the order of Discogs. The main artists have no
/// role.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct CreditLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub names: Vec<String>,
}

/// What proves a connection, as the ingest finds it: a track, a release, or
/// for a member the group. Of all the evidence for a connection, the best
/// known becomes its proof track (see [`Proof`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Evidence {
    /// The track, or the release or group if that is the proof.
    pub title: String,
    /// The credits of the track (or release), a line per role, as shown
    /// under its title. Shared by all pairs of artists on the same track.
    pub credits: Arc<[CreditLine]>,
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

impl Path<'_> {
    /// How strong the path is: the sum of [`Hop::weight`], the number of
    /// tracks made together along it.
    pub fn strength(&self) -> u64 {
        self.hops.iter().map(|hop| u64::from(hop.weight)).sum()
    }
}

/// What [`Network::search`] found, and what it looked at on the way.
#[derive(Clone, Debug)]
pub struct Search<'a> {
    /// `None` if there is no path.
    pub path: Option<Path<'a>>,
    /// Number of other routes as short as the path: other ways through
    /// other artists, not more tracks by the same two. At most [`ROUTE_LIMIT`],
    /// which stands for a million or more; 0 without a path.
    pub other_routes: u64,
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

/// The most [`Search::other_routes`] counts: a million.
pub const ROUTE_LIMIT: u64 = 1_000_000;

/// The most routes [`Network::strongest_routes`] gives.
pub const STRONGEST_ROUTES: usize = 50;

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

/// How much memory a loaded [`Network`] takes, in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Memory {
    /// The connections, for finding paths.
    pub connections: usize,
    /// The artists: ids, names shown, the names to find them by, and the
    /// releases for the detail line.
    pub artists: usize,
}

impl Memory {
    pub fn total(self) -> usize {
        self.connections + self.artists
    }
}

/// The loaded network, ready to be searched.
///
/// Only artists with a connection or a release they made music on are in
/// it: the others (credited only as a writer, designer or engineer) can
/// never be on a path, and would only crowd the namesakes.
#[derive(Serialize, Deserialize)]
pub struct Network {
    /// Per artist, the Discogs id, ascending: the artist with an id is
    /// found by a binary search.
    ids: Vec<DiscogsId>,
    /// Per artist, the name shown.
    names: Strings,
    /// Discogs ids of merged aliases, ascending, and the artist they lead to.
    alias_ids: Vec<(DiscogsId, ArtistIndex)>,
    /// Every name of every artist (shown, aliases, variations), to find
    /// them by.
    name_index: NameIndex,
    /// Per artist, the releases they made music on.
    releases: Vec<Releases>,
    /// Every connection appears twice in the flat arrays (a → b and b → a);
    /// each such position is called a slot. The slots `offsets[a]..offsets[a + 1]`
    /// belong to artist `a`, and `neighbors[slot]` is the artist on the other side.
    offsets: Vec<u32>,
    neighbors: Vec<ArtistIndex>,
    /// Per slot, [`Hop::weight`], at most `u16::MAX`.
    weights: Vec<u16>,
    /// Per slot, [`Hop::kind`] and [`Hop::large_tracks_only`].
    kinds: Vec<SlotKind>,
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
        // Straight from the file, without holding all of it in memory
        // first: the network holds no strings to borrow, so the scratch
        // space can stay small.
        let mut scratch = [0u8; 1024];
        let (network, _): (Network, _) = postcard::from_io((file, &mut scratch[..]))?;
        network
            .validate()
            .with_context(|| format!("{} is damaged: run the ingest again", path.display()))?;
        Ok(network)
    }

    /// Whether the arrays fit together, so that no lookup can go out of
    /// bounds on a damaged file.
    fn validate(&self) -> anyhow::Result<()> {
        let artists = self.ids.len();
        let slots = self.neighbors.len();
        if self.releases.len() != artists || self.offsets.len() != artists + 1 {
            bail!("per artist arrays of different lengths");
        }
        if self.weights.len() != slots || self.kinds.len() != slots {
            bail!("per slot arrays of different lengths");
        }
        if self.offsets.first() != Some(&0)
            || self.offsets.last() != Some(&(slots as u32))
            || !self.offsets.is_sorted()
        {
            bail!("offsets out of order");
        }
        let in_network = |artist: &ArtistIndex| (*artist as usize) < artists;
        if !self.neighbors.iter().all(in_network)
            || !self
                .alias_ids
                .iter()
                .map(|(_, artist)| artist)
                .all(in_network)
            || !self.kinds.iter().all(|slot| slot.is_valid())
        {
            bail!("an artist or kind out of range");
        }
        self.names.validate(artists)?;
        Ok(())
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

    /// Number of connections of this kind a path can use.
    pub fn connection_count_of(&self, kind: Kind) -> usize {
        self.count_connections(|slot| slot.kind() == kind && !slot.large_tracks_only())
    }

    /// Number of connections only on tracks with more than three artists,
    /// which a path doesn't use.
    pub fn large_track_connection_count(&self) -> usize {
        self.count_connections(SlotKind::large_tracks_only)
    }

    /// Number of connections for which `counts` holds; each has two slots.
    fn count_connections(&self, counts: impl Fn(SlotKind) -> bool) -> usize {
        self.kinds.iter().filter(|&&slot| counts(slot)).count() / 2
    }

    /// How much memory the network takes.
    pub fn memory(&self) -> Memory {
        fn bytes<T>(items: &[T]) -> usize {
            std::mem::size_of_val(items)
        }
        Memory {
            connections: bytes(&self.offsets)
                + bytes(&self.neighbors)
                + bytes(&self.weights)
                + bytes(&self.kinds),
            artists: bytes(&self.ids)
                + self.names.memory_bytes()
                + bytes(&self.alias_ids)
                + self.name_index.memory_bytes()
                + bytes(&self.releases),
        }
    }

    /// The connection between two artists, if there is one, including one
    /// that a path doesn't use.
    pub fn connection(&self, a: DiscogsId, b: DiscogsId) -> Option<Hop> {
        let a = self.index_of(a)?;
        let b = self.index_of(b)?;
        self.slots_of(a)
            .find(|&slot| self.neighbors[slot] == b)
            .map(|slot| self.hop_at(slot))
    }

    /// The artist with this Discogs id, if it is in the network. The id of
    /// a merged alias gives the artist it was merged into.
    pub fn artist(&self, id: DiscogsId) -> Option<Artist<'_>> {
        self.index_of(id).map(|artist| self.artist_at(artist))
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
        let artist = self.index_of(id)?;
        let at = artist as usize;
        // The most tracks together; of equally many, the best known.
        let partner = self
            .slots_of(artist)
            .filter(|&slot| !self.kinds[slot].large_tracks_only())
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
        let meeting = self.meet(self.index_of(from)?, self.index_of(to)?);
        let path = meeting
            .strongest
            .map(|artist| self.path_of(&meeting.path_through(self, artist)));
        Some(Search {
            other_routes: meeting.shortest_paths.saturating_sub(1),
            path,
            checked: meeting.trace.checked,
            visited: meeting.trace.visited(self),
        })
    }

    /// The [`STRONGEST_ROUTES`] strongest of all routes from `from` to `to`
    /// as short as the path, the strongest first: the path that
    /// [`Network::search`] finds, then the others by [`Path::strength`].
    /// Equally strong routes come in a fixed order. Empty if there is no
    /// path; `None` if either artist is not in the network.
    ///
    /// The routes are not all walked, as there may be millions: after the
    /// search, every artist on a shortest route knows the strongest way on
    /// from there to `to`, and the routes are built up hop by hop, always
    /// going on with the one that can still become the strongest.
    pub fn strongest_routes(&self, from: DiscogsId, to: DiscogsId) -> Option<Vec<Path<'_>>> {
        let meeting = self.meet(self.index_of(from)?, self.index_of(to)?);
        let Some(strongest) = meeting.strongest else {
            return Some(Vec::new());
        };
        let path = meeting.path_through(self, strongest);
        let mut routes = vec![self.path_of(&path)];
        routes.extend(
            RouteWalk::new(self, &meeting)
                .filter(|route| route.artists != path.artists)
                .take(STRONGEST_ROUTES - 1)
                .map(|route| self.path_of(&route)),
        );
        Some(routes)
    }

    /// Searches breadth-first from both artists at once until the two
    /// sides meet; see [`Network::search`].
    fn meet(&self, from: ArtistIndex, to: ArtistIndex) -> Meeting {
        let mut sides = [Side::new(from), Side::new(to)];
        let mut trace = Trace::new(from, to);
        if from == to {
            return Meeting {
                sides,
                trace,
                artists: vec![from],
                strongest: Some(from),
                shortest_paths: 1,
            };
        }
        // Number of shortest paths, the one shown included, up to
        // PATHS_COUNTED.
        let mut shortest_paths: u64 = 0;
        loop {
            if sides.iter().any(|side| side.layer.is_empty()) {
                return Meeting {
                    sides,
                    trace,
                    artists: Vec::new(),
                    strongest: None,
                    shortest_paths: 0,
                };
            }
            let smaller = usize::from(sides[1].layer.len() < sides[0].layer.len());
            self.expand(&mut sides[smaller], &mut trace);
            let (side, other) = (&sides[smaller], &sides[1 - smaller]);
            // The new layer is the first to touch the other side, so every
            // artist where they touch lies on a shortest path; the strongest
            // such path wins. Ties go to the first. Every shortest path
            // crosses the new layer exactly once, so the paths through each
            // of those artists add up.
            let mut artists = Vec::new();
            let mut best: Option<(u64, ArtistIndex)> = None;
            for &artist in &side.layer {
                let Some(there) = other.reached.get(&artist) else {
                    continue;
                };
                let here = &side.reached[&artist];
                let through = here.paths.saturating_mul(there.paths);
                shortest_paths = shortest_paths.saturating_add(through).min(PATHS_COUNTED);
                let strength = here.strength + there.strength;
                if best.is_none_or(|(strongest, _)| strength > strongest) {
                    best = Some((strength, artist));
                }
                artists.push(artist);
            }
            if let Some((_, strongest)) = best {
                return Meeting {
                    sides,
                    trace,
                    artists,
                    strongest: Some(strongest),
                    shortest_paths,
                };
            }
        }
    }

    /// A route of artists and slots as a [`Path`].
    fn path_of(&self, route: &Route) -> Path<'_> {
        Path {
            artists: route.artists.iter().map(|&a| self.artist_at(a)).collect(),
            hops: route.slots.iter().map(|&slot| self.hop_at(slot)).collect(),
        }
    }

    /// Reaches the next layer of `side` from its current one.
    fn expand(&self, side: &mut Side, trace: &mut Trace) {
        let depth = side.depth + 1;
        let mut next_layer = Vec::new();
        for &artist in &side.layer {
            let (strength, paths) = {
                let here = &side.reached[&artist];
                (here.strength, here.paths)
            };
            for slot in self.slots_of(artist) {
                if self.kinds[slot].large_tracks_only() {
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
                    paths,
                    via: Some(slot as u32),
                };
                match side.reached.entry(next) {
                    Entry::Vacant(entry) => {
                        entry.insert(reached);
                        next_layer.push(next);
                        trace.reach(next, self.slots_of(next).len());
                    }
                    // Reached before in this same layer: one more way there;
                    // keep the strongest path.
                    Entry::Occupied(mut entry) => {
                        let known = entry.get_mut();
                        if known.depth == depth {
                            let paths = (known.paths + paths).min(PATHS_COUNTED);
                            if reached.strength > known.strength {
                                *known = reached;
                            }
                            known.paths = paths;
                        }
                    }
                }
            }
        }
        side.depth = depth;
        side.layer = next_layer;
    }

    /// The artist with this Discogs id, or that of an alias merged into them.
    fn index_of(&self, id: DiscogsId) -> Option<ArtistIndex> {
        index_of(&self.ids, &self.alias_ids, id)
    }

    fn artist_at(&self, artist: ArtistIndex) -> Artist<'_> {
        Artist {
            id: self.ids[artist as usize],
            name: self.names.get(artist as usize),
        }
    }

    /// The connection at `slot`.
    fn hop_at(&self, slot: usize) -> Hop {
        Hop {
            kind: self.kinds[slot].kind(),
            weight: u32::from(self.weights[slot]),
            large_tracks_only: self.kinds[slot].large_tracks_only(),
        }
    }

    fn slots_of(&self, artist: ArtistIndex) -> std::ops::Range<usize> {
        self.offsets[artist as usize] as usize..self.offsets[artist as usize + 1] as usize
    }

    /// The slots of `artist` that a path can use: not those only on large
    /// tracks.
    fn path_slots(&self, artist: ArtistIndex) -> impl Iterator<Item = usize> + '_ {
        self.slots_of(artist)
            .filter(|&slot| !self.kinds[slot].large_tracks_only())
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

/// The most shortest paths a search counts, the one shown included: one
/// more than [`ROUTE_LIMIT`] other routes. Past that the exact number no
/// longer matters, and the counts can't overflow.
const PATHS_COUNTED: u64 = ROUTE_LIMIT + 1;

/// One side of a [`Network::search`]: everything reached from one artist.
struct Side {
    /// The artist this side started from.
    start: ArtistIndex,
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
    /// Number of paths there in `depth` hops, at most [`PATHS_COUNTED`].
    paths: u64,
    /// The slot through which that path comes in; `None` for the start.
    via: Option<u32>,
}

impl Side {
    /// A side that has only reached `start`.
    fn new(start: ArtistIndex) -> Side {
        let reached = Reached {
            depth: 0,
            strength: 0,
            paths: 1,
            via: None,
        };
        Side {
            start,
            reached: HashMap::from([(start, reached)]),
            layer: vec![start],
            depth: 0,
        }
    }

    /// Number of hops from the start to `artist`, if this side reached them.
    fn depth_of(&self, artist: ArtistIndex) -> Option<u32> {
        self.reached.get(&artist).map(|reached| reached.depth)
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

/// Where the two sides of a search met: see [`Network::meet`].
struct Meeting {
    /// `sides[0]` searched from the from-artist, `sides[1]` from the
    /// to-artist. Each reached the artists where they met in its last layer.
    sides: [Side; 2],
    /// What the search looked at, for [`Search`].
    trace: Trace,
    /// Every artist where the two sides met; every shortest path goes
    /// through exactly one of them. Empty if there is no path.
    artists: Vec<ArtistIndex>,
    /// The one of them that the strongest path goes through; the first of
    /// equally strong ones.
    strongest: Option<ArtistIndex>,
    /// Number of shortest paths, up to [`PATHS_COUNTED`].
    shortest_paths: u64,
}

impl Meeting {
    /// The strongest path through `artist`, one of [`Meeting::artists`]:
    /// from the from-artist to there, then on to the to-artist.
    fn path_through(&self, network: &Network, artist: ArtistIndex) -> Route {
        let (mut artists, mut slots) = self.sides[0].path_back(network, artist);
        artists.reverse();
        slots.reverse();
        let (to_artists, to_slots) = self.sides[1].path_back(network, artist);
        artists.extend(&to_artists[1..]);
        slots.extend(to_slots);
        Route { artists, slots }
    }
}

/// A route by index: `slots[i]` is a slot of the connection between
/// `artists[i]` and `artists[i + 1]`, of either of the two.
struct Route {
    artists: Vec<ArtistIndex>,
    slots: Vec<usize>,
}

/// The shortest routes of a [`Meeting`], the strongest first; see
/// [`Network::strongest_routes`].
///
/// Routes are begun at the from-artist and go on one hop at a time, only
/// along shortest routes. Each artist there knows the strength of the
/// strongest way on from them to the to-artist, so a route begun knows the
/// most it can still become; the one that can become the most goes on
/// first. The first route finished is then the strongest, and so on.
struct RouteWalk<'a> {
    network: &'a Network,
    meeting: &'a Meeting,
    /// Number of hops from the from-artist to where the sides met.
    middle: u32,
    /// Number of hops of every route.
    length: u32,
    /// Per artist on a shortest route on the side of the from-artist, up
    /// to where the sides met: the strength of the strongest way on from
    /// there to the to-artist.
    onward: HashMap<ArtistIndex, u64>,
    /// Every route begun, as its last step.
    steps: Vec<Step>,
    /// The routes begun that may go on, as (the most it can still become,
    /// hops so far, `Reverse` of its step): the longest first of equally
    /// strong ones, so a route is finished before the next is begun, then
    /// the first begun.
    queue: BinaryHeap<(u64, u32, Reverse<usize>)>,
}

/// The last step of a route begun by a [`RouteWalk`].
struct Step {
    artist: ArtistIndex,
    /// The slot it came in by, and the step before; `None` at the start.
    from: Option<(usize, usize)>,
    /// The sum of the weights so far.
    strength: u64,
}

impl<'a> RouteWalk<'a> {
    /// The walk over the routes of `meeting`, with only the from-artist
    /// begun; nothing to walk if the sides did not meet.
    fn new(network: &'a Network, meeting: &'a Meeting) -> Self {
        let [from_side, to_side] = &meeting.sides;
        let middle = from_side.depth;
        // From where the sides met back to the from-artist, a layer at a
        // time: the strongest way on from each artist on a shortest route.
        let mut onward: HashMap<ArtistIndex, u64> = meeting
            .artists
            .iter()
            .map(|&artist| (artist, to_side.reached[&artist].strength))
            .collect();
        let mut layer = meeting.artists.clone();
        for depth in (0..middle).rev() {
            let mut next_layer = Vec::new();
            for &artist in &layer {
                let on = onward[&artist];
                for slot in network.path_slots(artist) {
                    let before = network.neighbors[slot];
                    if from_side.depth_of(before) != Some(depth) {
                        continue;
                    }
                    let strength = on + u64::from(network.weights[slot]);
                    match onward.entry(before) {
                        Entry::Vacant(entry) => {
                            entry.insert(strength);
                            next_layer.push(before);
                        }
                        Entry::Occupied(mut entry) => {
                            let known = entry.get_mut();
                            *known = (*known).max(strength);
                        }
                    }
                }
            }
            layer = next_layer;
        }

        let mut walk = RouteWalk {
            network,
            meeting,
            middle,
            length: middle + to_side.depth,
            onward,
            steps: Vec::new(),
            queue: BinaryHeap::new(),
        };
        let start = from_side.start;
        if let Some(&most) = walk.onward.get(&start) {
            walk.begin(
                Step {
                    artist: start,
                    from: None,
                    strength: 0,
                },
                most,
                0,
            );
        }
        walk
    }

    /// Begins a route that ends with `step`, after `hops` hops, and can
    /// become at most `most` strong.
    fn begin(&mut self, step: Step, most: u64, hops: u32) {
        self.steps.push(step);
        self.queue.push((most, hops, Reverse(self.steps.len() - 1)));
    }

    /// The strength of the strongest way on from `artist`, the next artist
    /// after `hops` hops, if they are on a shortest route there.
    fn onward_from(&self, artist: ArtistIndex, hops: u32) -> Option<u64> {
        let [from_side, to_side] = &self.meeting.sides;
        if hops <= self.middle {
            if from_side.depth_of(artist) != Some(hops) {
                return None;
            }
            self.onward.get(&artist).copied()
        } else {
            let there = to_side.reached.get(&artist)?;
            (there.depth == self.length - hops).then_some(there.strength)
        }
    }

    /// The route that ends with step `at`.
    fn route_to(&self, mut at: usize) -> Route {
        let (mut artists, mut slots) = (Vec::new(), Vec::new());
        loop {
            let step = &self.steps[at];
            artists.push(step.artist);
            let Some((slot, before)) = step.from else {
                break;
            };
            slots.push(slot);
            at = before;
        }
        artists.reverse();
        slots.reverse();
        Route { artists, slots }
    }
}

impl Iterator for RouteWalk<'_> {
    type Item = Route;

    fn next(&mut self) -> Option<Route> {
        while let Some((_, hops, Reverse(at))) = self.queue.pop() {
            if hops == self.length {
                return Some(self.route_to(at));
            }
            let (artist, strength) = (self.steps[at].artist, self.steps[at].strength);
            for slot in self.network.path_slots(artist) {
                let next = self.network.neighbors[slot];
                let Some(onward) = self.onward_from(next, hops + 1) else {
                    continue;
                };
                let strength = strength + u64::from(self.network.weights[slot]);
                let step = Step {
                    artist: next,
                    from: Some((slot, at)),
                    strength,
                };
                self.begin(step, strength + onward, hops + 1);
            }
        }
        None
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
    /// [`Proofs::write`]. Artists without a connection and without a
    /// release they made music on are left out.
    pub fn build(self) -> (Network, Vec<Proof>) {
        // Who stays, in the order of their Discogs id.
        let mut connected = vec![false; self.ids.len()];
        for &(a, b) in self.connections.keys() {
            connected[a as usize] = true;
            connected[b as usize] = true;
        }
        let mut kept: Vec<ArtistIndex> = (0..self.ids.len() as ArtistIndex)
            .filter(|&a| connected[a as usize] || self.releases[a as usize].count > 0)
            .collect();
        kept.sort_unstable_by_key(|&a| self.ids[a as usize]);
        let mut new_index = vec![LEFT_OUT; self.ids.len()];
        for (new, &old) in kept.iter().enumerate() {
            new_index[old as usize] = new as ArtistIndex;
        }
        let renumber =
            |old: ArtistIndex| Some(new_index[old as usize]).filter(|&new| new != LEFT_OUT);

        let artist_count = kept.len();
        let ids: Vec<DiscogsId> = kept.iter().map(|&a| self.ids[a as usize]).collect();
        let releases = kept.iter().map(|&a| self.releases[a as usize]).collect();
        let mut names = Strings::default();
        for &a in &kept {
            names.push(&self.names[a as usize]);
        }
        let mut alias_ids: Vec<(DiscogsId, ArtistIndex)> = self
            .alias_ids
            .into_iter()
            .filter_map(|(id, artist)| Some((id, renumber(artist)?)))
            .collect();
        alias_ids.sort_unstable();
        alias_ids.dedup_by_key(|(id, _)| *id);

        // Every connection goes into the adjacency twice: a → b and b → a.
        // Fixed order, so the same input produces the same file.
        let mut connections: Vec<_> = self
            .connections
            .into_iter()
            .map(|((a, b), connection)| {
                let (a, b) = (new_index[a as usize], new_index[b as usize]);
                ((a.min(b), a.max(b)), connection)
            })
            .collect();
        connections.sort_unstable_by_key(|(key, _)| *key);
        let mut offsets = vec![0u32; artist_count + 1];
        for &((a, b), _) in &connections {
            offsets[a as usize + 1] += 1;
            offsets[b as usize + 1] += 1;
        }
        for artist in 0..artist_count {
            offsets[artist + 1] += offsets[artist];
        }
        let slot_count = offsets[artist_count] as usize;
        let mut neighbors = vec![0; slot_count];
        let mut kinds = vec![SlotKind::new(Kind::Feature, false); slot_count];
        let mut weights = vec![0; slot_count];
        let mut next = offsets[..artist_count].to_vec();

        let mut proofs = Vec::with_capacity(connections.len());
        for ((a, b), connection) in connections {
            for (from, to) in [(a, b), (b, a)] {
                let slot = next[from as usize] as usize;
                next[from as usize] += 1;
                neighbors[slot] = to;
                kinds[slot] = SlotKind::new(connection.kind, connection.large_tracks_only);
                weights[slot] = connection.weight.min(u32::from(u16::MAX)) as u16;
            }
            // The alias an artist was credited under, if not the name shown.
            let credited_as = |artist: ArtistIndex| {
                connection
                    .evidence
                    .credited_as
                    .iter()
                    .find(|alias| {
                        index_of(&ids, &alias_ids, alias.id) == Some(artist)
                            && alias.name != names.get(artist as usize)
                    })
                    .map(|alias| alias.name.clone())
            };
            proofs.push(Proof {
                from: ids[a as usize],
                to: ids[b as usize],
                kind: connection.kind,
                others: connection.others(),
                from_as: credited_as(a),
                to_as: credited_as(b),
                title: connection.evidence.title,
                credits: connection.evidence.credits.to_vec(),
                album: connection.evidence.album,
                year: connection.evidence.year,
                master: connection.evidence.master,
                release: connection.evidence.release,
            });
        }

        let shown = (0..artist_count)
            .map(|artist| (artist as ArtistIndex, NameKind::Name, names.get(artist)));
        let aliases = self
            .aliases
            .iter()
            .filter_map(|(artist, name)| Some((renumber(*artist)?, NameKind::Name, name.as_str())));
        let variations = self.variations.iter().filter_map(|(artist, name)| {
            Some((renumber(*artist)?, NameKind::Variation, name.as_str()))
        });
        let name_index = NameIndex::build(shown.chain(aliases).chain(variations));
        let network = Network {
            typos: TypoAutomata::default(),
            name_index,
            releases,
            ids,
            names,
            alias_ids,
            offsets,
            neighbors,
            kinds,
            weights,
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

/// The index of an artist left out of the network, in [`NetworkBuilder::build`].
const LEFT_OUT: ArtistIndex = ArtistIndex::MAX;

/// The artist with Discogs id `id`: `ids` is ascending, and so is
/// `alias_ids`, the ids of merged aliases with the artist they lead to.
fn index_of(
    ids: &[DiscogsId],
    alias_ids: &[(DiscogsId, ArtistIndex)],
    id: DiscogsId,
) -> Option<ArtistIndex> {
    if let Ok(artist) = ids.binary_search(&id) {
        return Some(artist as ArtistIndex);
    }
    let alias = alias_ids
        .binary_search_by_key(&id, |&(alias, _)| alias)
        .ok()?;
    Some(alias_ids[alias].1)
}

/// Many strings as one text, without an allocation per string: string `i`
/// is `text[ends[i - 1]..ends[i]]`. The text is UTF-8, kept as bytes so it
/// loads without a buffer the size of all of it.
#[derive(Serialize, Deserialize, Default)]
struct Strings {
    text: Vec<u8>,
    ends: Vec<u32>,
}

impl Strings {
    fn push(&mut self, string: &str) {
        self.text.extend_from_slice(string.as_bytes());
        self.ends
            .push(u32::try_from(self.text.len()).expect("the names fit in 4 GB"));
    }

    fn get(&self, i: usize) -> &str {
        let start = if i == 0 { 0 } else { self.ends[i - 1] as usize };
        std::str::from_utf8(&self.text[start..self.ends[i] as usize]).expect("checked when loaded")
    }

    /// Whether there are `count` strings, each UTF-8, as [`Strings::get`]
    /// expects.
    fn validate(&self, count: usize) -> anyhow::Result<()> {
        if self.ends.len() != count {
            bail!("{} names for {count} artists", self.ends.len());
        }
        let mut start = 0;
        for &end in &self.ends {
            let string = self
                .text
                .get(start..end as usize)
                .context("a name is cut off")?;
            std::str::from_utf8(string).context("a name is not UTF-8")?;
            start = end as usize;
        }
        Ok(())
    }

    /// Memory taken, in bytes.
    fn memory_bytes(&self) -> usize {
        self.text.len() + std::mem::size_of_val(self.ends.as_slice())
    }
}

/// The kind of a connection and whether it is only on large tracks, in one
/// byte per slot.
#[derive(Serialize, Deserialize, Clone, Copy)]
struct SlotKind(u8);

impl SlotKind {
    const LARGE_TRACKS_ONLY: u8 = 0b100;

    fn new(kind: Kind, large_tracks_only: bool) -> SlotKind {
        let flag = if large_tracks_only {
            Self::LARGE_TRACKS_ONLY
        } else {
            0
        };
        SlotKind(kind as u8 | flag)
    }

    fn is_valid(self) -> bool {
        usize::from(self.0 & !Self::LARGE_TRACKS_ONLY) < Kind::ALL.len()
    }

    fn kind(self) -> Kind {
        Kind::ALL[usize::from(self.0 & !Self::LARGE_TRACKS_ONLY)]
    }

    fn large_tracks_only(self) -> bool {
        self.0 & Self::LARGE_TRACKS_ONLY != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evidence(title: &str, release: Option<u32>) -> Evidence {
        Evidence {
            title: title.to_owned(),
            credits: Arc::default(),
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
