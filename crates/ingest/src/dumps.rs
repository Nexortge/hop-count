//! Vindt de Discogs-dumps in een map.
//!
//! Discogs noemt de dumps `discogs_<datum>_<soort>.xml.gz`, bijvoorbeeld
//! `discogs_20261201_releases.xml.gz`. We nemen de nieuwste datum waarvoor
//! artists, masters en releases alle drie aanwezig zijn.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};

/// De drie dumps van één maand.
#[derive(Debug, Clone)]
pub struct DumpSet {
    pub date: String,
    pub artists: PathBuf,
    pub masters: PathBuf,
    pub releases: PathBuf,
}

impl DumpSet {
    /// Zoekt de nieuwste volledige set dumps in `dir`.
    pub fn find_latest(dir: &Path) -> anyhow::Result<Self> {
        let mut by_date: BTreeMap<String, [Option<PathBuf>; 3]> = BTreeMap::new();
        let entries =
            std::fs::read_dir(dir).with_context(|| format!("kan {} niet lezen", dir.display()))?;
        for entry in entries {
            let path = entry?.path();
            let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Some((date, kind)) = parse_dump_name(file_name) else {
                continue;
            };
            let slot = match kind {
                "artists" => 0,
                "masters" => 1,
                "releases" => 2,
                _ => continue,
            };
            let date = date.to_owned();
            by_date.entry(date).or_default()[slot] = Some(path);
        }

        for (date, files) in by_date.into_iter().rev() {
            if let [Some(artists), Some(masters), Some(releases)] = files {
                return Ok(DumpSet {
                    date,
                    artists,
                    masters,
                    releases,
                });
            }
        }
        bail!(
            "geen volledige set Discogs-dumps (artists, masters, releases) gevonden in {}",
            dir.display()
        )
    }
}

/// `discogs_20261201_releases.xml.gz` → `("20261201", "releases")`.
fn parse_dump_name(file_name: &str) -> Option<(&str, &str)> {
    let rest = file_name
        .strip_prefix("discogs_")?
        .strip_suffix(".xml.gz")?;
    let (date, kind) = rest.split_once('_')?;
    (date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit())).then_some((date, kind))
}
