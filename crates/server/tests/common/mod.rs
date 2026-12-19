//! Helpers for the backend tests: run the mini-Discogs through the real
//! ingest, then query the server's API without a network port.

#![allow(dead_code)]

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use flate2::Compression;
use flate2::write::GzEncoder;
use http_body_util::BodyExt;
use serde_json::Value;
use server::images::{Discogs, Images};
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
    /// ingest and loads the result into the server, without a Discogs API
    /// for images.
    pub fn from_mini_discogs() -> Self {
        Self::from_mini_discogs_with(None)
    }

    /// The same, with `discogs` as the API the images come from.
    pub fn from_mini_discogs_with(discogs: Option<Discogs>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let dumps = dir.path().join("dumps");
        let build = dir.path().join("build");
        write_gzipped_dumps(&fixtures_dir(), &dumps);

        let role_table = fixtures_dir().join("role-table.txt");
        ingest::run_all(&dumps, &build, &role_table, |_| {}).unwrap();
        let app = Self::start(dir.path(), discogs);

        Backend { dir, app }
    }

    /// Starts the server again on the same build and image cache, with
    /// `discogs` as the API the images come from.
    pub fn restart(&mut self, discogs: Option<Discogs>) {
        self.app = Self::start(self.dir.path(), discogs);
    }

    fn start(dir: &Path, discogs: Option<Discogs>) -> Router {
        let images = Images::new(dir.join("images"), discogs);
        server::router_from_build_dir(&dir.join("build"), images, None).unwrap()
    }

    /// The ingest's build directory, with the network and the overviews.
    pub fn build_dir(&self) -> PathBuf {
        self.dir.path().join("build")
    }

    /// Sends a GET request and returns the status, headers and body as is.
    pub async fn get_raw(&self, uri: &str) -> (StatusCode, HeaderMap, Bytes) {
        let request = Request::get(uri).body(Body::empty()).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, headers, bytes)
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

    /// Whether an artist with exactly this name is found.
    pub async fn finds(&self, name: &str) -> bool {
        let (status, json) = self.get(&format!("/api/artists?q={}", encode(name))).await;
        assert_eq!(status, StatusCode::OK);
        json.as_array()
            .unwrap()
            .iter()
            .any(|artist| artist["name"] == name)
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

    /// The strongest routes between two artists, looked up by exact name:
    /// the API's list, with status 200.
    pub async fn routes(&self, from: &str, to: &str) -> Vec<Value> {
        let from = self.artist_id(from).await;
        let to = self.artist_id(to).await;
        let (status, answer) = self.get(&format!("/api/routes?from={from}&to={to}")).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["routes"]
            .as_array()
            .unwrap_or_else(|| panic!("no routes: {answer}"))
            .clone()
    }

    /// A route through these artists, looked up by exact name, with the
    /// proof track of each hop: the status and the API's answer.
    pub async fn route(&self, names: &[&str]) -> (StatusCode, Value) {
        let mut ids = Vec::new();
        for name in names {
            ids.push(self.artist_id(name).await);
        }
        self.get(&route_uri(&ids)).await
    }
}

/// The request for the route through the artists with these ids.
pub fn route_uri<'a>(ids: impl IntoIterator<Item = &'a Value>) -> String {
    let ids: Vec<_> = ids.into_iter().map(Value::to_string).collect();
    format!("/api/route?artists={}", ids.join(","))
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
