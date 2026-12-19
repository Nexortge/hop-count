//! The local web server: loads the network, serves the API and the built
//! frontend.
//!
//! API (the shapes follow the API contract in the spec):
//! - `GET /api/artists?q=<name>` → `[{ id, name, detail }]`, the best match
//!   first; `detail` is `{ releases, from?, to?, partner? }`
//! - `GET /api/path?from=<id>&to=<id>` → `{ artists, links, visited, checked }` or
//!   `{ noPath: true, visited, checked }`; with the proof track of each hop
//!   from [`graph::Proofs`]

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Context;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use graph::{DiscogsId, Network, Proof, Proofs};
use serde::{Deserialize, Serialize};
use tower_http::services::{ServeDir, ServeFile};

/// Loads the network and opens the proof tracks from the ingest's build
/// directory, and creates the router. With `web_dist`, the server also
/// serves the built frontend.
pub fn router_from_build_dir(build_dir: &Path, web_dist: Option<&Path>) -> anyhow::Result<Router> {
    let cannot_load = |path: &Path| format!("cannot load {}; run the ingest first", path.display());
    let network_path = build_dir.join(graph::NETWORK_FILE);
    let network = Network::load(&network_path).with_context(|| cannot_load(&network_path))?;
    let proofs_path = build_dir.join(graph::PROOFS_FILE);
    let proofs = Proofs::open(&proofs_path).with_context(|| cannot_load(&proofs_path))?;
    Ok(router(network, proofs, web_dist))
}

/// The router around a loaded network and its proof tracks.
pub fn router(network: Network, proofs: Proofs, web_dist: Option<&Path>) -> Router {
    let api = Router::new()
        .route("/api/artists", get(find_artists))
        .route("/api/path", get(find_path))
        .with_state(Arc::new(Loaded {
            network,
            proofs: Mutex::new(proofs),
        }));
    match web_dist {
        Some(dist) => api.fallback_service(
            ServeDir::new(dist).fallback(ServeFile::new(dist.join("index.html"))),
        ),
        None => api,
    }
}

/// The loaded build: what the API answers from.
struct Loaded {
    network: Network,
    /// A SQLite connection is used by one request at a time.
    proofs: Mutex<Proofs>,
}

type Shared = State<Arc<Loaded>>;

#[derive(Serialize)]
struct ArtistJson {
    id: DiscogsId,
    name: String,
    detail: DetailJson,
}

/// What tells namesakes apart; the web page makes a line of it, such as
/// "actief 2006–2024 · 340 releases · o.a. met Rihanna".
#[derive(Serialize)]
struct DetailJson {
    /// Number of releases the artist is credited on.
    releases: u32,
    /// The first and last year of those releases.
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<u16>,
    /// The name of the artist they made the most tracks with.
    #[serde(skip_serializing_if = "Option::is_none")]
    partner: Option<String>,
}

impl ArtistJson {
    fn new(network: &Network, artist: graph::Artist<'_>) -> Self {
        let detail = network
            .detail(artist.id)
            .expect("an artist from the network");
        ArtistJson {
            id: artist.id,
            name: artist.name.to_owned(),
            detail: DetailJson {
                releases: detail.releases,
                from: detail.years.map(|(from, _)| from),
                to: detail.years.map(|(_, to)| to),
                partner: detail.partner.map(|partner| partner.name.to_owned()),
            },
        }
    }
}

/// A hop with its proof track: the `Link` of the API contract.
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
    /// Number of other tracks the two made together.
    others: u32,
    /// The alias one of the two was credited under, such as "Viktor Vaughn";
    /// the second artist's alias if both were.
    #[serde(rename = "as", skip_serializing_if = "Option::is_none")]
    credited_as: Option<String>,
}

impl From<Proof> for LinkJson {
    fn from(proof: Proof) -> Self {
        LinkJson {
            kind: proof.kind.name(),
            title: proof.title,
            credit: proof.credit,
            album: proof.album,
            year: proof.year,
            others: proof.others,
            credited_as: proof.to_as.or(proof.from_as),
        }
    }
}

/// The answer to a path search.
#[derive(Serialize)]
struct PathJson {
    #[serde(flatten)]
    outcome: PathOutcome,
    /// The names of a handful of artists the search looked at, for the
    /// search animation.
    visited: Vec<String>,
    /// Number of connections the search looked at.
    checked: u64,
}

/// A path, or the answer that there is none.
#[derive(Serialize)]
#[serde(untagged)]
enum PathOutcome {
    Found {
        artists: Vec<ArtistJson>,
        links: Vec<LinkJson>,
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
    State(loaded): Shared,
    Query(query): Query<SearchQuery>,
) -> Json<Vec<ArtistJson>> {
    Json(
        loaded
            .network
            .find_artists(&query.q)
            .into_iter()
            .map(|artist| ArtistJson::new(&loaded.network, artist))
            .collect(),
    )
}

#[derive(Deserialize)]
struct PathQuery {
    from: DiscogsId,
    to: DiscogsId,
}

async fn find_path(State(loaded): Shared, Query(query): Query<PathQuery>) -> Response {
    let network = &loaded.network;
    for id in [query.from, query.to] {
        if network.artist(id).is_none() {
            return error(StatusCode::NOT_FOUND, format!("artist {id} does not exist"));
        }
    }
    let search = network
        .search(query.from, query.to)
        .expect("both artists exist");
    let outcome = match search.path {
        None => PathOutcome::NoPath { no_path: true },
        Some(path) => match links(&loaded, &path) {
            Ok(links) => PathOutcome::Found {
                artists: path
                    .artists
                    .into_iter()
                    .map(|artist| ArtistJson::new(network, artist))
                    .collect(),
                links,
            },
            Err(err) => return error(StatusCode::INTERNAL_SERVER_ERROR, format!("{err:#}")),
        },
    };
    Json(PathJson {
        outcome,
        visited: search
            .visited
            .iter()
            .map(|artist| artist.name.to_owned())
            .collect(),
        checked: search.checked,
    })
    .into_response()
}

/// The proof track of every hop of `path`.
fn links(loaded: &Loaded, path: &graph::Path<'_>) -> anyhow::Result<Vec<LinkJson>> {
    // A request that panicked can't have left a read-only connection in a
    // bad state.
    let proofs = loaded.proofs.lock().unwrap_or_else(PoisonError::into_inner);
    path.artists
        .windows(2)
        .map(|pair| {
            let (from, to) = (pair[0].id, pair[1].id);
            let proof = proofs.proof(from, to)?.with_context(|| {
                format!("no proof track for {from} and {to}; run the ingest again")
            })?;
            Ok(LinkJson::from(proof))
        })
        .collect()
}

fn error(status: StatusCode, message: String) -> Response {
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}
