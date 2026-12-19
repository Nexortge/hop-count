//! A folder with gzipped Discogs dumps for the ingest tests.

#![allow(dead_code)]

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

/// A folder with gzipped dumps of one month, like Discogs publishes them.
pub struct Dumps {
    dir: TempDir,
}

impl Dumps {
    /// The three dumps plus a correct checksum file.
    pub fn new(artists: &str, masters: &str, releases: &str) -> Self {
        let dumps = Dumps::without_checksums(artists, masters, releases);
        dumps.write_checksums(|_| None);
        dumps
    }

    pub fn without_checksums(artists: &str, masters: &str, releases: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("dumps")).unwrap();
        let dumps = Dumps { dir };
        for (kind, xml) in [
            ("artists", artists),
            ("masters", masters),
            ("releases", releases),
        ] {
            let out = File::create(dumps.dump(kind)).unwrap();
            let mut gz = GzEncoder::new(out, Compression::default());
            gz.write_all(xml.as_bytes()).unwrap();
            gz.finish().unwrap();
        }
        dumps
    }

    /// Writes the checksum file; `replace` may give another checksum for a kind.
    pub fn write_checksums(&self, replace: impl Fn(&str) -> Option<String>) {
        let mut text = String::new();
        // Discogs also lists the labels dump, which we don't use.
        text.push_str(&format!(
            "{} discogs_20261201_labels.xml.gz\n",
            "0".repeat(64)
        ));
        for kind in ["masters", "artists", "releases"] {
            let sum = replace(kind).unwrap_or_else(|| sha256(&self.dump(kind)));
            text.push_str(&format!("{sum} discogs_20261201_{kind}.xml.gz\n"));
        }
        std::fs::write(self.dumps_dir().join("discogs_20261201_CHECKSUM.txt"), text).unwrap();
    }

    pub fn dumps_dir(&self) -> PathBuf {
        self.dir.path().join("dumps")
    }

    pub fn build_dir(&self) -> PathBuf {
        self.dir.path().join("build")
    }

    pub fn dump(&self, kind: &str) -> PathBuf {
        self.dumps_dir()
            .join(format!("discogs_20261201_{kind}.xml.gz"))
    }

    pub fn read(&self) -> anyhow::Result<ingest::ReadSummary> {
        ingest::read(&self.dumps_dir(), &self.build_dir(), |_| {})
    }

    /// The proof track phase B stored for two artists.
    pub fn proof(&self, a: u32, b: u32) -> graph::Proof {
        graph::Proofs::open(&self.build_dir().join(graph::PROOFS_FILE))
            .unwrap()
            .proof(a, b)
            .unwrap()
            .unwrap_or_else(|| panic!("no proof track for {a} and {b}"))
    }
}

fn sha256(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
