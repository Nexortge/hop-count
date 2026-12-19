//! De lokale webserver: laadt het netwerk, biedt de API aan en serveert de
//! gebouwde frontend.
//!
//! API (de vormen volgen het API-contract in de spec):
//! - `GET /api/artists?q=<naam>` → `[{ id, name, detail }]`
//! - `GET /api/path?from=<id>&to=<id>` → `{ artists, links, visited }` of `{ noPath: true }`

use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use graph::{DiscogsId, Kind, Network};
use serde::{Deserialize, Serialize};
use tower_http::services::{ServeDir, ServeFile};

/// Laadt het netwerk uit de build-map van de ingest en maakt de router.
/// Met `web_dist` serveert de server ook de gebouwde frontend.
pub fn router_from_build_dir(build_dir: &Path, web_dist: Option<&Path>) -> anyhow::Result<Router> {
    let network_path = build_dir.join(graph::NETWORK_FILE);
    let network = Network::load(&network_path).with_context(|| {
        format!(
            "kan het netwerk niet laden uit {}; draai eerst de ingest",
            network_path.display()
        )
    })?;
    Ok(router(network, web_dist))
}

/// De router rond een geladen netwerk.
pub fn router(network: Network, web_dist: Option<&Path>) -> Router {
    let api = Router::new()
        .route("/api/artists", get(find_artists))
        .route("/api/path", get(find_path))
        .with_state(Arc::new(network));
    match web_dist {
        Some(dist) => api.fallback_service(
            ServeDir::new(dist).fallback(ServeFile::new(dist.join("index.html"))),
        ),
        None => api,
    }
}

type Shared = State<Arc<Network>>;

#[derive(Serialize)]
struct ArtistJson {
    id: DiscogsId,
    name: String,
    /// Regel om naamgenoten uit elkaar te houden; volgt later.
    detail: String,
}

impl From<graph::Artist<'_>> for ArtistJson {
    fn from(artist: graph::Artist<'_>) -> Self {
        ArtistJson {
            id: artist.id,
            name: artist.name.to_owned(),
            detail: String::new(),
        }
    }
}

#[derive(Serialize)]
struct LinkJson {
    #[serde(rename = "type")]
    kind: &'static str,
    title: String,
    credit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    year: Option<u16>,
    /// Aantal andere nummers die de twee samen maakten. Nog altijd 0: het
    /// tellen van unieke nummers komt in een later ticket (05/06).
    others: u32,
}

impl From<graph::Hop<'_>> for LinkJson {
    fn from(hop: graph::Hop<'_>) -> Self {
        LinkJson {
            kind: match hop.kind {
                Kind::Feature => "feature",
                Kind::Productie => "productie",
                Kind::Bandlid => "bandlid",
            },
            title: hop.evidence.title.clone(),
            credit: hop.evidence.credit.clone(),
            album: hop.evidence.album.clone(),
            year: hop.evidence.year,
            others: 0,
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum PathJson {
    Found {
        artists: Vec<ArtistJson>,
        links: Vec<LinkJson>,
        /// Artiesten die tijdens het zoeken bekeken zijn; volgt later.
        visited: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    NoPath { no_path: bool },
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
}

async fn find_artists(
    State(network): Shared,
    Query(query): Query<SearchQuery>,
) -> Json<Vec<ArtistJson>> {
    Json(
        network
            .find_artists(&query.q)
            .into_iter()
            .map(ArtistJson::from)
            .collect(),
    )
}

#[derive(Deserialize)]
struct PathQuery {
    from: DiscogsId,
    to: DiscogsId,
}

async fn find_path(State(network): Shared, Query(query): Query<PathQuery>) -> Response {
    for id in [query.from, query.to] {
        if network.artist(id).is_none() {
            return error(StatusCode::NOT_FOUND, format!("artiest {id} bestaat niet"));
        }
    }
    let body = match network.path(query.from, query.to) {
        Some(path) => PathJson::Found {
            artists: path.artists.into_iter().map(ArtistJson::from).collect(),
            links: path.hops.into_iter().map(LinkJson::from).collect(),
            visited: Vec::new(),
        },
        None => PathJson::NoPath { no_path: true },
    };
    Json(body).into_response()
}

fn error(status: StatusCode, message: String) -> Response {
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}
