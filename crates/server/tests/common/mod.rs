//! Hulpmiddelen voor naad 1: de mini-Discogs door de echte ingest halen en
//! daarna de API van de server bevragen, zonder netwerkpoort.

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
use tempfile::TempDir;
use tower::ServiceExt;

/// De dumpsoorten die Discogs elke maand publiceert.
const DUMP_KINDS: [&str; 3] = ["artists", "masters", "releases"];

/// Een mini-Discogs die door de volledige ingest (fase A en B) is gegaan,
/// met de server-API erbovenop.
pub struct Backend {
    _dir: TempDir,
    app: Router,
}

impl Backend {
    /// Zipt de mini-Discogs-fixtures zoals de echte dumps, draait de hele
    /// ingest en laadt het resultaat in de server.
    pub fn from_mini_discogs() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let dumps = dir.path().join("dumps");
        let build = dir.path().join("build");
        write_gzipped_dumps(&fixtures_dir(), &dumps);

        ingest::run_all(&dumps, &build).unwrap();
        let app = server::router_from_build_dir(&build, None).unwrap();

        Backend { _dir: dir, app }
    }

    /// Doet een GET-verzoek op de API en geeft status en JSON terug.
    pub async fn get(&self, uri: &str) -> (StatusCode, Value) {
        let request = Request::get(uri).body(Body::empty()).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| panic!("geen JSON van {uri}: {bytes:?}"));
        (status, json)
    }

    /// Zoekt een artiest op exacte naam en geeft zijn id terug.
    pub async fn artist_id(&self, name: &str) -> Value {
        let (status, json) = self.get(&format!("/api/artists?q={}", encode(name))).await;
        assert_eq!(status, StatusCode::OK);
        let hit = json
            .as_array()
            .unwrap()
            .iter()
            .find(|artist| artist["name"] == name)
            .unwrap_or_else(|| panic!("{name} niet gevonden in {json}"));
        hit["id"].clone()
    }
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mini-discogs")
}

fn write_gzipped_dumps(fixtures: &Path, dumps: &Path) {
    std::fs::create_dir_all(dumps).unwrap();
    for kind in DUMP_KINDS {
        let xml = std::fs::read(fixtures.join(format!("{kind}.xml"))).unwrap();
        let out = File::create(dumps.join(format!("discogs_20261201_{kind}.xml.gz"))).unwrap();
        let mut gz = GzEncoder::new(out, Compression::default());
        gz.write_all(&xml).unwrap();
        gz.finish().unwrap();
    }
}

/// Procent-codering voor een querywaarde: alles behalve letters en cijfers.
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
