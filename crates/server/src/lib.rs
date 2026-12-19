//! The local web server: loads the network, serves the API and the built
//! frontend.
//!
//! API (the shapes follow the API contract in the spec):
//! - `GET /api/artists?q=<name>` → `[{ id, name, detail }]`
//! - `GET /api/path?from=<id>&to=<id>` → `{ artists, links, visited }` or `{ noPath: true }`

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

/// Loads the network from the ingest's build directory and creates the router.
/// With `web_dist`, the server also serves the built frontend.
pub fn router_from_build_dir(build_dir: &Path, web_dist: Option<&Path>) -> anyhow::Result<Router> {
    let network_path = build_dir.join(graph::NETWORK_FILE);
    let network = Network::load(&network_path).with_context(|| {
        format!(
            "cannot load the network from {}; run the ingest first",
            network_path.display()
        )
    })?;
    Ok(router(network, web_dist))
}

/// The router around a loaded network.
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
    /// Line to tell namesakes apart; comes later.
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
    /// Number of other tracks the two made together. Always 0 for now:
    /// counting unique tracks comes in a later ticket (05/06).
    others: u32,
    /// The alias one of the two was credited under, such as "Viktor Vaughn";
    /// the second artist's alias if both were.
    #[serde(rename = "as", skip_serializing_if = "Option::is_none")]
    credited_as: Option<String>,
}

impl From<graph::Hop<'_>> for LinkJson {
    fn from(hop: graph::Hop<'_>) -> Self {
        LinkJson {
            kind: match hop.kind {
                Kind::Feature => "feature",
                Kind::Production => "production",
                Kind::Member => "member",
            },
            title: hop.evidence.title.clone(),
            credit: hop.evidence.credit.clone(),
            album: hop.evidence.album.clone(),
            year: hop.evidence.year,
            others: 0,
            credited_as: hop.to_as.or(hop.from_as).map(str::to_owned),
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum PathJson {
    Found {
        artists: Vec<ArtistJson>,
        links: Vec<LinkJson>,
        /// Artists visited during the search; comes later.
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
            return error(StatusCode::NOT_FOUND, format!("artist {id} does not exist"));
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
