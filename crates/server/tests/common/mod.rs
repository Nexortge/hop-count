//! Helpers for the backend tests: run the mini-Discogs through the real
//! ingest, then query the server's API without a network port.

#![allow(dead_code)]

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use flate2::Compression;
use flate2::write::GzEncoder;
use http_body_util::BodyExt;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tower::ServiceExt;

/// The dump kinds Discogs publishes every month.
const DUMP_KINDS: [&str; 3] = ["artists", "masters", "releases"];

/// A mini-Discogs that went through the full ingest (phase A and B), with
/// the server API on top.
pub struct Backend {
    dir: TempDir,
    app: Router,
}

impl Backend {
    /// Gzips the mini-Discogs fixtures like the real dumps, runs the whole
    /// ingest and loads the result into the server.
    pub fn from_mini_discogs() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let dumps = dir.path().join("dumps");
        let build = dir.path().join("build");
        write_gzipped_dumps(&fixtures_dir(), &dumps);

        let role_table = fixtures_dir().join("role-table.txt");
        ingest::run_all(&dumps, &build, &role_table, |_| {}).unwrap();
        let app = server::router_from_build_dir(&build, None).unwrap();

        Backend { dir, app }
    }

    /// The ingest's build directory, with the network and the overviews.
    pub fn build_dir(&self) -> PathBuf {
        self.dir.path().join("build")
    }

    /// Sends a GET request to the API and returns the status and JSON.
    pub async fn get(&self, uri: &str) -> (StatusCode, Value) {
        let request = Request::get(uri).body(Body::empty()).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| panic!("no JSON from {uri}: {bytes:?}"));
        (status, json)
    }

    /// Looks up an artist by exact name and returns their id.
    pub async fn artist_id(&self, name: &str) -> Value {
        let (status, json) = self.get(&format!("/api/artists?q={}", encode(name))).await;
        assert_eq!(status, StatusCode::OK);
        let hit = json
            .as_array()
            .unwrap()
            .iter()
            .find(|artist| artist["name"] == name)
            .unwrap_or_else(|| panic!("{name} not found in {json}"));
        hit["id"].clone()
    }

    /// The path between two artists, looked up by exact name: the API's
    /// answer, with status 200.
    pub async fn path(&self, from: &str, to: &str) -> Value {
        let from = self.artist_id(from).await;
        let to = self.artist_id(to).await;
        let (status, path) = self.get(&format!("/api/path?from={from}&to={to}")).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        path
    }
}

/// The names of the artists in a path, in order; empty for "no path".
pub fn names(path: &Value) -> Vec<String> {
    path["artists"]
        .as_array()
        .map(|artists| {
            artists
                .iter()
                .map(|artist| artist["name"].as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mini-discogs")
}

/// Writes the gzipped dumps plus their checksum file, as Discogs publishes them.
fn write_gzipped_dumps(fixtures: &Path, dumps: &Path) {
    std::fs::create_dir_all(dumps).unwrap();
    let mut checksums = String::new();
    for kind in DUMP_KINDS {
        let xml = std::fs::read(fixtures.join(format!("{kind}.xml"))).unwrap();
        let name = format!("discogs_20261201_{kind}.xml.gz");
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&xml).unwrap();
        let gzipped = gz.finish().unwrap();
        File::create(dumps.join(&name))
            .unwrap()
            .write_all(&gzipped)
            .unwrap();
        let sum: String = Sha256::digest(&gzipped)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        checksums.push_str(&format!("{sum} {name}\n"));
    }
    std::fs::write(dumps.join("discogs_20261201_CHECKSUM.txt"), checksums).unwrap();
}

/// Percent-encoding for a query value: everything except letters and digits.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}
