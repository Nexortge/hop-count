//! Who counts as a composer on classical releases, also where Discogs
//! leaves out the "Composed By" credit (ticket 16): phase B counts that in
//! a first round over the releases.

use std::collections::{HashMap, HashSet};
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::Context;

use crate::filters::{composed_by, extra_artists, is_classical, performers};
use crate::raw::{RawRecord, RawRelease, read_raw};
use crate::role_table::RoleTable;

/// File name of the overview of artists credited "Composed By" on classical
/// releases, in the build directory.
pub const CLASSICAL_COMPOSERS_FILE: &str = "classical-composers.tsv";

/// On how many classical releases an artist must be credited "Composed By"
/// to count as a composer on every classical release, also where the
/// credit is missing. Measured on the real dump (ticket 16): see
/// [`CLASSICAL_COMPOSERS_FILE`].
const COMPOSER_RELEASES: u32 = 20;

/// The artists who count as a composer on every classical release: those
/// credited "Composed By" on at least [`COMPOSER_RELEASES`] of them, and on
/// more of them than they have a performing role on. Leonard Bernstein
/// composed, but conducted far more often: on a release that names him
/// without a role, he is the conductor.
#[derive(Debug)]
pub struct Composers {
    known: HashSet<u32>,
}

impl Composers {
    /// Counts in the intermediate file at `raw_path` on how many classical
    /// releases each artist composed and performed, with the performing
    /// roles of `table`. Writes that count to `overview` (see
    /// [`CLASSICAL_COMPOSERS_FILE`]) and returns who counts as a composer.
    pub fn count_and_write(
        raw_path: &Path,
        table: &RoleTable,
        overview: &Path,
    ) -> anyhow::Result<Self> {
        let mut count = ComposerCount::default();
        read_raw(raw_path, |record| {
            if let RawRecord::Release(release) = record {
                count.add(&release, table);
            }
            Ok(())
        })?;
        count.write_tsv(overview)?;
        Ok(Composers {
            known: count
                .artists
                .into_iter()
                .filter(|(_, artist)| {
                    artist.composed >= COMPOSER_RELEASES && artist.composed > artist.performed
                })
                .map(|(id, _)| id)
                .collect(),
        })
    }

    /// Whether this artist counts as a composer.
    pub fn contains(&self, artist: u32) -> bool {
        self.known.contains(&artist)
    }

    /// Number of artists that count as a composer.
    pub fn len(&self) -> usize {
        self.known.len()
    }
}

/// Per artist on classical releases: on how many they composed and on how
/// many they performed.
#[derive(Default)]
struct ComposerCount {
    artists: HashMap<u32, ClassicalArtist>,
}

struct ClassicalArtist {
    /// The name as credited the first time.
    name: String,
    composed: u32,
    performed: u32,
}

impl ComposerCount {
    fn add(&mut self, release: &RawRelease, table: &RoleTable) {
        if !is_classical(release) {
            return;
        }
        // Each artist once per release, however many tracks they are on.
        let composed = composed_by(release);
        let performed = performers(release, table);
        for &artist in composed.union(&performed) {
            let counts = self.artists.entry(artist).or_insert_with(|| {
                let name = extra_artists(release)
                    .find(|credit| credit.artist == artist)
                    .map_or_else(String::new, |credit| credit.name.clone());
                ClassicalArtist {
                    name,
                    composed: 0,
                    performed: 0,
                }
            });
            counts.composed += u32::from(composed.contains(&artist));
            counts.performed += u32::from(performed.contains(&artist));
        }
    }

    /// Writes `composed<TAB>performed<TAB>id<TAB>name` lines for the
    /// artists who composed, most releases composed first.
    fn write_tsv(&self, path: &Path) -> anyhow::Result<()> {
        let mut rows: Vec<_> = self
            .artists
            .iter()
            .filter(|(_, artist)| artist.composed > 0)
            .collect();
        rows.sort_by_key(|&(id, artist)| (std::cmp::Reverse(artist.composed), *id));
        let file = std::fs::File::create(path)
            .with_context(|| format!("cannot create {}", path.display()))?;
        let mut out = BufWriter::new(file);
        writeln!(out, "composed\tperformed\tid\tname")?;
        for (id, artist) in rows {
            let name = artist.name.replace(['\t', '\n', '\r'], " ");
            writeln!(
                out,
                "{}\t{}\t{id}\t{name}",
                artist.composed, artist.performed
            )?;
        }
        out.flush()?;
        Ok(())
    }
}
