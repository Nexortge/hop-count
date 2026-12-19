//! Network core: the network of artists and their connections.
//!
//! The ingest builds a [`Network`] with a [`NetworkBuilder`] and stores it
//! with [`Network::save`]; the server loads it with [`Network::load`] and asks
//! it two questions: [`Network::find_artists`] and [`Network::path`].
//!
//! From the outside, artists are addressed by their Discogs id. Internally the
//! network is a CSR adjacency: flat arrays with, per artist, an offset into
//! the list of neighbors.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path as FsPath;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

/// File name of the network in the build directory.
pub const NETWORK_FILE: &str = "network.bin";

const MAGIC: &[u8; 8] = b"HOPNET\0\0";
const FORMAT_VERSION: u32 = 3;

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

/// The track that proves a connection.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Evidence {
    pub title: String,
    /// The credit as printed on the record, for example "Featuring".
    pub credit: String,
    pub album: Option<String>,
    pub year: Option<u16>,
    /// The artists that were credited under an alias, with that alias.
    pub credited_as: Vec<CreditedAs>,
}

/// An artist credited under one of their aliases.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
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

/// One hop in a path, or any connection between two artists.
#[derive(Clone, Copy, Debug)]
pub struct Hop<'a> {
    pub kind: Kind,
    /// Number of different tracks the two artists made together.
    pub weight: u32,
    pub evidence: &'a Evidence,
    /// The two only share tracks with more than three artists (a posse
    /// cut). Such a connection is kept, but a path never uses it.
    pub large_tracks_only: bool,
    /// The alias the first artist was credited under, if not the name shown.
    /// In a path the first artist is `artists[i]`; for
    /// [`Network::connection`] it is `a`.
    pub from_as: Option<&'a str>,
    /// The same for the second artist: `artists[i + 1]`, or `b`.
    pub to_as: Option<&'a str>,
}

/// A path: `hops[i]` is the connection between `artists[i]` and `artists[i + 1]`.
#[derive(Clone, Debug)]
pub struct Path<'a> {
    pub artists: Vec<Artist<'a>>,
    pub hops: Vec<Hop<'a>>,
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
    /// Every connection appears twice in the flat arrays (a → b and b → a);
    /// each such position is called a slot. The slots `offsets[a]..offsets[a + 1]`
    /// belong to artist `a`, and `neighbors[slot]` is the artist on the other side.
    offsets: Vec<u32>,
    neighbors: Vec<ArtistIndex>,
    kinds: Vec<Kind>,
    weights: Vec<u32>,
    /// Per slot: see [`Hop::large_tracks_only`].
    large_tracks_only: Vec<bool>,
    /// Per slot, an index into `evidence`.
    slot_evidence: Vec<u32>,
    evidence: Vec<Evidence>,
    #[serde(skip)]
    by_id: HashMap<DiscogsId, ArtistIndex>,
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
    pub fn connection(&self, a: DiscogsId, b: DiscogsId) -> Option<Hop<'_>> {
        let a = *self.by_id.get(&a)?;
        let b = *self.by_id.get(&b)?;
        self.slots_of(a)
            .find(|&slot| self.neighbors[slot] == b)
            .map(|slot| self.hop_at(slot, a, b))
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

    /// Finds artists by name: the name shown, an alias or a name variation.
    /// For now only the exact name, ignoring case.
    pub fn find_artists(&self, query: &str) -> Vec<Artist<'_>> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let matches = |name: &String| name.to_lowercase() == query;
        (0..self.ids.len())
            .filter(|&artist| {
                matches(&self.names[artist])
                    || self.aliases_of(artist).iter().any(matches)
                    || self.variations_of(artist).iter().any(matches)
            })
            .map(|artist| self.artist_at(artist as ArtistIndex))
            .collect()
    }

    /// The shortest path from `from` to `to`, or `None` if there is no path or
    /// either artist is not in the network.
    pub fn path(&self, from: DiscogsId, to: DiscogsId) -> Option<Path<'_>> {
        let from = *self.by_id.get(&from)?;
        let to = *self.by_id.get(&to)?;

        // Breadth-first search; `via[n]` is the connection through which n was reached.
        let mut via: Vec<Option<usize>> = vec![None; self.ids.len()];
        let mut seen = vec![false; self.ids.len()];
        let mut queue = VecDeque::from([from]);
        seen[from as usize] = true;
        while let Some(artist) = queue.pop_front() {
            if artist == to {
                break;
            }
            for slot in self.slots_of(artist) {
                if self.large_tracks_only[slot] {
                    continue;
                }
                let next = self.neighbors[slot];
                if !seen[next as usize] {
                    seen[next as usize] = true;
                    via[next as usize] = Some(slot);
                    queue.push_back(next);
                }
            }
        }
        if !seen[to as usize] {
            return None;
        }

        // Walk back from `to` to `from`.
        let mut path_artists = vec![to];
        let mut slots = Vec::new();
        let mut artist = to;
        while artist != from {
            let slot = via[artist as usize].expect("every reached artist has a connection");
            artist = self.owner_of_slot(slot);
            path_artists.push(artist);
            slots.push(slot);
        }
        path_artists.reverse();
        slots.reverse();

        let hops = slots
            .into_iter()
            .zip(path_artists.windows(2))
            .map(|(slot, pair)| self.hop_at(slot, pair[0], pair[1]))
            .collect();
        Some(Path {
            artists: path_artists
                .into_iter()
                .map(|n| self.artist_at(n))
                .collect(),
            hops,
        })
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

    /// The connection at `slot`, between `from` and `to`.
    fn hop_at(&self, slot: usize, from: ArtistIndex, to: ArtistIndex) -> Hop<'_> {
        let evidence = &self.evidence[self.slot_evidence[slot] as usize];
        let credited_as = |artist: ArtistIndex| {
            evidence
                .credited_as
                .iter()
                .find(|alias| {
                    self.by_id.get(&alias.id) == Some(&artist)
                        && alias.name != self.names[artist as usize]
                })
                .map(|alias| alias.name.as_str())
        };
        Hop {
            kind: self.kinds[slot],
            weight: self.weights[slot],
            evidence,
            large_tracks_only: self.large_tracks_only[slot],
            from_as: credited_as(from),
            to_as: credited_as(to),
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
    connections: HashMap<(ArtistIndex, ArtistIndex), Connection>,
    /// Per connection, the tracks it was made on so far. Kept apart from
    /// `connections`, so that a connection on one track (most of them)
    /// takes no room for a list.
    tracks: HashSet<(ArtistIndex, ArtistIndex, TrackId)>,
}

struct Connection {
    kind: Kind,
    weight: u32,
    evidence: Evidence,
    large_tracks_only: bool,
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

    /// Connects two artists on `track`. Each time the same two are connected
    /// on another track, the connection's weight goes up by one; the first
    /// kind and evidence are kept. Unknown artists are added with `name`.
    pub fn connect(
        &mut self,
        a: (DiscogsId, &str),
        b: (DiscogsId, &str),
        kind: Kind,
        evidence: Evidence,
        track: TrackId,
    ) {
        self.add_connection(a, b, kind, evidence, track, false);
    }

    /// Like [`NetworkBuilder::connect`], for two artists on a track with
    /// more than three artists. If the two are never connected otherwise,
    /// the connection gets the flag [`Hop::large_tracks_only`]. Once they
    /// are, the kind and evidence of that other connection win.
    pub fn connect_on_large_track(
        &mut self,
        a: (DiscogsId, &str),
        b: (DiscogsId, &str),
        kind: Kind,
        evidence: Evidence,
        track: TrackId,
    ) {
        self.add_connection(a, b, kind, evidence, track, true);
    }

    fn add_connection(
        &mut self,
        (a, a_name): (DiscogsId, &str),
        (b, b_name): (DiscogsId, &str),
        kind: Kind,
        evidence: Evidence,
        track: TrackId,
        large_tracks_only: bool,
    ) {
        let a = self.index_of(a, a_name);
        let b = self.index_of(b, b_name);
        if a == b {
            return;
        }
        let key = (a.min(b), a.max(b));
        let new_track = self.tracks.insert((key.0, key.1, track));
        match self.connections.get_mut(&key) {
            Some(connection) => {
                if new_track {
                    connection.weight += 1;
                }
                if connection.large_tracks_only && !large_tracks_only {
                    connection.large_tracks_only = false;
                    connection.kind = kind;
                    connection.evidence = evidence;
                }
            }
            None => {
                self.connections.insert(
                    key,
                    Connection {
                        kind,
                        weight: 1,
                        evidence,
                        large_tracks_only,
                    },
                );
            }
        }
    }

    pub fn build(self) -> Network {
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
        let mut slot_evidence = vec![0; slot_count];
        let mut evidence = Vec::with_capacity(self.connections.len());
        let mut next = offsets[..artist_count].to_vec();

        // Fixed order, so the same input produces the same file.
        let mut connections: Vec<_> = self.connections.into_iter().collect();
        connections.sort_unstable_by_key(|(key, _)| *key);
        for ((a, b), connection) in connections {
            let evidence_index = evidence.len() as u32;
            evidence.push(connection.evidence);
            for (from, to) in [(a, b), (b, a)] {
                let slot = next[from as usize] as usize;
                next[from as usize] += 1;
                neighbors[slot] = to;
                kinds[slot] = connection.kind;
                weights[slot] = connection.weight;
                large_tracks_only[slot] = connection.large_tracks_only;
                slot_evidence[slot] = evidence_index;
            }
        }

        let (alias_offsets, aliases) = flatten(artist_count, self.aliases);
        let (variation_offsets, variations) = flatten(artist_count, self.variations);
        let mut alias_ids = self.alias_ids;
        alias_ids.sort_unstable();
        alias_ids.dedup();
        Network {
            // Every key an artist was added under is their own id or an
            // alias id, so the builder's index can be reused.
            by_id: index_by_id(self.by_id, &self.ids, &alias_ids),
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
            slot_evidence,
            evidence,
        }
    }

    fn index_of(&mut self, id: DiscogsId, name: &str) -> ArtistIndex {
        if let Some(&artist) = self.by_id.get(&id) {
            return artist;
        }
        let artist = self.ids.len() as ArtistIndex;
        self.ids.push(id);
        self.names.push(name.to_owned());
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
