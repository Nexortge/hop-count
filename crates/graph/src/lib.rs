//! Netwerk-kern: het netwerk van artiesten en hun verbindingen.
//!
//! De ingest bouwt een [`Network`] met een [`NetworkBuilder`] en bewaart het
//! met [`Network::save`]; de server laadt het met [`Network::load`] en stelt
//! er twee vragen aan: [`Network::find_artists`] en [`Network::path`].
//!
//! Artiesten worden van buiten aangesproken met hun Discogs-id. Van binnen is
//! het netwerk een CSR-adjacency: platte arrays met per artiest een offset in
//! de lijst van buren.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path as FsPath;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

/// Bestandsnaam van het netwerk in de build-map.
pub const NETWORK_FILE: &str = "network.bin";

const MAGIC: &[u8; 8] = b"HOPNET\0\0";
const FORMAT_VERSION: u32 = 1;

/// Discogs-id van een artiest.
pub type DiscogsId = u32;

/// Index van een artiest binnen het netwerk.
type ArtistIndex = u32;

/// Het soort verbinding tussen twee artiesten.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Feature,
    Productie,
    Bandlid,
}

/// Het nummer dat een verbinding bewijst.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Evidence {
    pub title: String,
    /// De credit zoals op de plaat, bijvoorbeeld "Featuring".
    pub credit: String,
    pub album: Option<String>,
    pub year: Option<u16>,
}

/// Een artiest zoals het netwerk hem kent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Artist<'a> {
    pub id: DiscogsId,
    pub name: &'a str,
}

/// Eén hop in een pad.
#[derive(Clone, Copy, Debug)]
pub struct Hop<'a> {
    pub kind: Kind,
    /// Aantal keer dat de twee artiesten samen gecrediteerd zijn.
    pub weight: u32,
    pub evidence: &'a Evidence,
}

/// Een pad: `hops[i]` is de verbinding tussen `artists[i]` en `artists[i + 1]`.
#[derive(Clone, Debug)]
pub struct Path<'a> {
    pub artists: Vec<Artist<'a>>,
    pub hops: Vec<Hop<'a>>,
}

/// Het ingelezen netwerk, klaar om in te zoeken.
#[derive(Serialize, Deserialize)]
pub struct Network {
    ids: Vec<DiscogsId>,
    names: Vec<String>,
    /// Elke verbinding staat twee keer in de platte arrays (a → b en b → a);
    /// zo'n plek heet een slot. De slots `offsets[a]..offsets[a + 1]` horen bij
    /// artiest `a`, en `neighbors[slot]` is de artiest aan de andere kant.
    offsets: Vec<u32>,
    neighbors: Vec<ArtistIndex>,
    kinds: Vec<Kind>,
    weights: Vec<u32>,
    /// Per slot een index in `evidence`.
    slot_evidence: Vec<u32>,
    evidence: Vec<Evidence>,
    #[serde(skip)]
    by_id: HashMap<DiscogsId, ArtistIndex>,
}

impl Network {
    /// Laadt een netwerk dat eerder met [`Network::save`] is bewaard.
    pub fn load(path: &FsPath) -> anyhow::Result<Self> {
        let mut file = BufReader::new(
            File::open(path).with_context(|| format!("kan {} niet openen", path.display()))?,
        );
        let mut header = [0u8; 12];
        file.read_exact(&mut header)?;
        if &header[..8] != MAGIC {
            bail!("{} is geen Hop Count-netwerk", path.display());
        }
        let version = u32::from_le_bytes(header[8..].try_into()?);
        if version != FORMAT_VERSION {
            bail!(
                "{} heeft formaatversie {version}, verwacht {FORMAT_VERSION}: draai de ingest opnieuw",
                path.display()
            );
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let mut network: Network = postcard::from_bytes(&bytes)?;
        network.by_id = index_by_id(&network.ids);
        Ok(network)
    }

    /// Bewaart het netwerk als compact binair bestand. Er wordt eerst naar een
    /// tijdelijk bestand geschreven, zodat een afgebroken run nooit een half
    /// netwerk achterlaat.
    pub fn save(&self, path: &FsPath) -> anyhow::Result<()> {
        let temp = path.with_extension("tmp");
        let mut file = BufWriter::new(
            File::create(&temp).with_context(|| format!("kan {} niet maken", temp.display()))?,
        );
        file.write_all(MAGIC)?;
        file.write_all(&FORMAT_VERSION.to_le_bytes())?;
        file.write_all(&postcard::to_stdvec(self)?)?;
        file.into_inner()?.sync_all()?;
        std::fs::rename(&temp, path)
            .with_context(|| format!("kan {} niet maken", path.display()))?;
        Ok(())
    }

    /// Aantal artiesten in het netwerk.
    pub fn artist_count(&self) -> usize {
        self.ids.len()
    }

    /// Aantal verbindingen in het netwerk.
    pub fn connection_count(&self) -> usize {
        self.neighbors.len() / 2
    }

    /// De artiest met dit Discogs-id, als die in het netwerk staat.
    pub fn artist(&self, id: DiscogsId) -> Option<Artist<'_>> {
        self.by_id.get(&id).map(|&artist| self.artist_at(artist))
    }

    /// Zoekt artiesten op naam. Voorlopig alleen de exacte naam, zonder
    /// onderscheid tussen hoofdletters en kleine letters.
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

    /// Het kortste pad van `from` naar `to`, of `None` als er geen pad is of
    /// een van beide artiesten niet in het netwerk staat.
    pub fn path(&self, from: DiscogsId, to: DiscogsId) -> Option<Path<'_>> {
        let from = *self.by_id.get(&from)?;
        let to = *self.by_id.get(&to)?;

        // Breedte-eerst zoeken; `via[n]` is de verbinding waarlangs n bereikt werd.
        let mut via: Vec<Option<usize>> = vec![None; self.ids.len()];
        let mut seen = vec![false; self.ids.len()];
        let mut queue = VecDeque::from([from]);
        seen[from as usize] = true;
        while let Some(artist) = queue.pop_front() {
            if artist == to {
                break;
            }
            for slot in self.slots_of(artist) {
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

        // Terugwandelen van `to` naar `from`.
        let mut path_artists = vec![to];
        let mut slots = Vec::new();
        let mut artist = to;
        while artist != from {
            let slot = via[artist as usize].expect("elke bereikte artiest heeft een verbinding");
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
        }
    }

    fn slots_of(&self, artist: ArtistIndex) -> std::ops::Range<usize> {
        self.offsets[artist as usize] as usize..self.offsets[artist as usize + 1] as usize
    }

    /// De artiest bij wie verbinding `slot` begint.
    fn owner_of_slot(&self, slot: usize) -> ArtistIndex {
        // `offsets` is oplopend: de laatste artiest met offset <= slot.
        (self
            .offsets
            .partition_point(|&offset| offset as usize <= slot)
            - 1) as ArtistIndex
    }
}

/// Bouwt een [`Network`] op uit artiesten en verbindingen.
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
}

impl NetworkBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Voegt een artiest toe. Bestaat het id al, dan blijft de eerste naam staan.
    pub fn add_artist(&mut self, id: DiscogsId, name: &str) {
        self.index_of(id, name);
    }

    /// Verbindt twee artiesten. Elke keer dat dezelfde twee opnieuw verbonden
    /// worden, telt de verbinding één keer zwaarder; het eerste bewijs blijft.
    /// Onbekende artiesten worden toegevoegd met `name`.
    pub fn connect(
        &mut self,
        (a, a_name): (DiscogsId, &str),
        (b, b_name): (DiscogsId, &str),
        kind: Kind,
        evidence: Evidence,
    ) {
        let a = self.index_of(a, a_name);
        let b = self.index_of(b, b_name);
        if a == b {
            return;
        }
        let key = (a.min(b), a.max(b));
        self.connections
            .entry(key)
            .and_modify(|connection| connection.weight += 1)
            .or_insert(Connection {
                kind,
                weight: 1,
                evidence,
            });
    }

    pub fn build(self) -> Network {
        let artist_count = self.ids.len();

        // Elke verbinding komt twee keer in de adjacency: a → b en b → a.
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
        let mut slot_evidence = vec![0; slot_count];
        let mut evidence = Vec::with_capacity(self.connections.len());
        let mut next = offsets[..artist_count].to_vec();

        // Vaste volgorde, zodat dezelfde invoer hetzelfde bestand geeft.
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
