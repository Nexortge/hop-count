//! Network core: the network of artists and their connections.
//!
//! The ingest builds a [`Network`] with a [`NetworkBuilder`] and stores it
//! with [`Network::save`]; the server loads it with [`Network::load`] and asks
//! it two questions: [`Network::find_artists`] and [`Network::path`].
//!
//! From the outside, artists are addressed by their Discogs id. Internally the
//! network is a CSR adjacency: flat arrays with, per artist, an offset into
//! the list of neighbors.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path as FsPath;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

/// File name of the network in the build directory.
pub const NETWORK_FILE: &str = "network.bin";

const MAGIC: &[u8; 8] = b"HOPNET\0\0";
const FORMAT_VERSION: u32 = 2;

/// Discogs id of an artist.
pub type DiscogsId = u32;

/// Index of an artist within the network.
type ArtistIndex = u32;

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
    /// Number of times the two artists were credited together.
    pub weight: u32,
    pub evidence: &'a Evidence,
    /// The two only share tracks with more than three artists (a posse
    /// cut). Such a connection is kept, but a path never uses it.
    pub large_tracks_only: bool,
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
    ids: Vec<DiscogsId>,
    names: Vec<String>,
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
        network.by_id = index_by_id(&network.ids);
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
            .map(|slot| self.hop_at(slot))
    }

    /// The artist with this Discogs id, if it is in the network.
    pub fn artist(&self, id: DiscogsId) -> Option<Artist<'_>> {
        self.by_id.get(&id).map(|&artist| self.artist_at(artist))
    }

    /// Finds artists by name. For now only the exact name, ignoring case.
    pub fn find_artists(&self, query: &str) -> Vec<Artist<'_>> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        (0..self.ids.len() as ArtistIndex)
            .filter(|&artist| self.names[artist as usize].to_lowercase() == query)
            .map(|artist| self.artist_at(artist))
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

        Some(Path {
            artists: path_artists
                .into_iter()
                .map(|n| self.artist_at(n))
                .collect(),
            hops: slots.into_iter().map(|e| self.hop_at(e)).collect(),
        })
    }

    fn artist_at(&self, artist: ArtistIndex) -> Artist<'_> {
        Artist {
            id: self.ids[artist as usize],
            name: &self.names[artist as usize],
        }
    }

    fn hop_at(&self, slot: usize) -> Hop<'_> {
        Hop {
            kind: self.kinds[slot],
            weight: self.weights[slot],
            evidence: &self.evidence[self.slot_evidence[slot] as usize],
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

/// Builds a [`Network`] from artists and connections.
#[derive(Default)]
pub struct NetworkBuilder {
    ids: Vec<DiscogsId>,
    names: Vec<String>,
    by_id: HashMap<DiscogsId, ArtistIndex>,
    connections: HashMap<(ArtistIndex, ArtistIndex), Connection>,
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

    /// Connects two artists. Each time the same two are connected again, the
    /// connection's weight goes up by one; the first kind and evidence are
    /// kept. Unknown artists are added with `name`.
    pub fn connect(
        &mut self,
        a: (DiscogsId, &str),
        b: (DiscogsId, &str),
        kind: Kind,
        evidence: Evidence,
    ) {
        self.add_connection(a, b, kind, evidence, false);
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
    ) {
        self.add_connection(a, b, kind, evidence, true);
    }

    fn add_connection(
        &mut self,
        (a, a_name): (DiscogsId, &str),
        (b, b_name): (DiscogsId, &str),
        kind: Kind,
        evidence: Evidence,
        large_tracks_only: bool,
    ) {
        let a = self.index_of(a, a_name);
        let b = self.index_of(b, b_name);
        if a == b {
            return;
        }
        let key = (a.min(b), a.max(b));
        match self.connections.get_mut(&key) {
            Some(connection) => {
                connection.weight += 1;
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

        Network {
            by_id: self.by_id,
            ids: self.ids,
            names: self.names,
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

fn index_by_id(ids: &[DiscogsId]) -> HashMap<DiscogsId, ArtistIndex> {
    ids.iter()
        .enumerate()
        .map(|(artist, &id)| (id, artist as ArtistIndex))
        .collect()
}
