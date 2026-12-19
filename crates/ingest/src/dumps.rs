//! Finds the Discogs dumps in a directory and checks them against their
//! checksum file.
//!
//! Discogs names the dumps `discogs_<date>_<kind>.xml.gz`, for example
//! `discogs_20261201_releases.xml.gz`, with the SHA-256 checksums of that
//! month in `discogs_<date>_CHECKSUM.txt`. We take the latest date for which
//! artists, masters and releases are all present.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, bail};
use sha2::{Digest, Sha256};

use crate::progress::{Progress, Stage};

/// The three dumps of one month.
#[derive(Debug, Clone)]
pub struct DumpSet {
    pub date: String,
    pub artists: PathBuf,
    pub masters: PathBuf,
    pub releases: PathBuf,
    /// `discogs_<date>_CHECKSUM.txt`; it may be missing.
    pub checksums: PathBuf,
}

impl DumpSet {
    /// Finds the latest complete set of dumps in `dir`.
    pub fn find_latest(dir: &Path) -> anyhow::Result<Self> {
        let mut by_date: BTreeMap<String, [Option<PathBuf>; 3]> = BTreeMap::new();
        let entries =
            std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))?;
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
                let checksums = dir.join(format!("discogs_{date}_CHECKSUM.txt"));
                return Ok(DumpSet {
                    date,
                    artists,
                    masters,
                    releases,
                    checksums,
                });
            }
        }
        bail!(
            "no complete set of Discogs dumps (artists, masters, releases) found in {}",
            dir.display()
        )
    }

    /// Checks the three dumps against the checksum file. The dumps are
    /// hashed in parallel; `on_progress` hears how far along that is.
    pub fn verify(&self, on_progress: &mut impl FnMut(Progress)) -> anyhow::Result<()> {
        let expected = read_checksum_file(&self.checksums)?;
        let files = [&self.artists, &self.masters, &self.releases];
        let mut wanted = Vec::new();
        let mut total_bytes = 0;
        for path in files {
            let name = file_name(path);
            let Some(sum) = expected.get(name) else {
                bail!("{} has no checksum for {name}", self.checksums.display());
            };
            total_bytes += std::fs::metadata(path)
                .with_context(|| format!("cannot read {}", path.display()))?
                .len();
            wanted.push((path, sum));
        }

        let done = AtomicU64::new(0);
        let report = |done_bytes| Progress {
            stage: Stage::Checksum,
            done_bytes,
            total_bytes,
            records: 0,
        };
        let results = std::thread::scope(|scope| {
            let workers: Vec<_> = wanted
                .iter()
                .map(|&(path, _)| scope.spawn(|| sha256_hex(path, &done)))
                .collect();
            while !workers.iter().all(|worker| worker.is_finished()) {
                on_progress(report(done.load(Ordering::Relaxed)));
                std::thread::sleep(Duration::from_millis(200));
            }
            workers
                .into_iter()
                .map(|worker| worker.join().expect("checksum thread panicked"))
                .collect::<Vec<_>>()
        });

        for ((path, expected), actual) in wanted.into_iter().zip(results) {
            let actual = actual?;
            if !actual.eq_ignore_ascii_case(expected) {
                bail!(
                    "checksum of {} does not match {}: the download is damaged or incomplete \
                     (expected {expected}, got {actual})",
                    file_name(path),
                    file_name(&self.checksums),
                );
            }
        }
        on_progress(report(total_bytes));
        Ok(())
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

/// The checksum file: one `<sha256> <file name>` per line.
fn read_checksum_file(path: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    let text = std::fs::read_to_string(path).with_context(|| {
        format!(
            "cannot read the checksum file {}: download it from Discogs next to the dumps",
            path.display()
        )
    })?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let (sum, name) = line.trim().split_once(char::is_whitespace)?;
            Some((name.trim().to_owned(), sum.to_owned()))
        })
        .collect())
}

fn file_name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

/// The SHA-256 of a file in hex; adds the bytes hashed to `done` as it goes.
fn sha256_hex(path: &Path, done: &AtomicU64) -> anyhow::Result<String> {
    let mut file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file
            .read(&mut buf)
            .with_context(|| format!("cannot read {}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        done.fetch_add(n as u64, Ordering::Relaxed);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}
