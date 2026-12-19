//! The local web server: loads the network, serves the API and the built
//! frontend.
//!
//! API (the shapes follow the API contract in the spec):
//! - `GET /api/artists?q=<name>` → `[{ id, name, detail }]`, the best match
//!   first; `detail` is `{ releases, from?, to?, partner? }`
//! - `GET /api/path?from=<id>&to=<id>` → `{ artists, links, otherRoutes,
//!   visited, checked }` or `{ noPath: true, visited, checked }`; with the
//!   proof track of each hop from [`graph::Proofs`]. The artists of a path
//!   have an `image` and the links a `cover`: the URL of one of the routes
//!   below. `otherRoutes` counts the other equally short routes, up to a
//!   million
//! - `GET /api/routes?from=<id>&to=<id>` → `{ routes: [{ artists, types,
//!   strength }] }`: the strongest equally short routes, the path first,
//!   with no proof tracks; `artists` are `{ id, name }`, `types` the kind of
//!   each hop. No routes if there is no path
//! - `GET /api/route?artists=<id>,<id>,...` → `{ artists, links }`: a route
//!   of that list, by its artists, with the proof track of each hop, in the
//!   shape of a path. 422 if two artists next to each other are not connected
//! - `GET /api/artists/<id>/photo`, `GET /api/covers/masters/<id>` and
//!   `GET /api/covers/releases/<id>` → the picture, or 404 if there is none
//!   (503 if Discogs can't be asked right now); see [`images`]

pub mod images;

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Context;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use graph::{CreditLine, DiscogsId, Network, Proof, Proofs};
use images::{Images, Lookup, Subject};
use serde::{Deserialize, Serialize};
use tower_http::services::{ServeDir, ServeFile};

/// Loads the network and opens the proof tracks from the ingest's build
/// directory, and creates the router. With `web_dist`, the server also
/// serves the built frontend.
pub fn router_from_build_dir(
    build_dir: &Path,
    images: Images,
    web_dist: Option<&Path>,
) -> anyhow::Result<Router> {
    let cannot_load = |path: &Path| format!("cannot load {}; run the ingest first", path.display());
    let network_path = build_dir.join(graph::NETWORK_FILE);
    let network = Network::load(&network_path).with_context(|| cannot_load(&network_path))?;
    let proofs_path = build_dir.join(graph::PROOFS_FILE);
    let proofs = Proofs::open(&proofs_path).with_context(|| cannot_load(&proofs_path))?;
    Ok(router(network, proofs, images, web_dist))
}

/// The router around a loaded network, its proof tracks and the pictures.
pub fn router(network: Network, proofs: Proofs, images: Images, web_dist: Option<&Path>) -> Router {
    let api = Router::new()
        .route("/api/artists", get(find_artists))
        .route("/api/path", get(find_path))
        .route("/api/routes", get(strongest_routes))
        .route("/api/route", get(open_route))
        .route("/api/artists/{id}/photo", get(artist_photo))
        .route("/api/covers/masters/{id}", get(master_cover))
        .route("/api/covers/releases/{id}", get(release_cover))
        .with_state(Arc::new(Loaded {
            network,
            proofs: Mutex::new(proofs),
            images,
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
    images: Images,
}

type Shared = State<Arc<Loaded>>;

#[derive(Serialize)]
struct ArtistJson {
    id: DiscogsId,
    name: String,
    detail: DetailJson,
    /// The URL of their photo; only for the artists of a path, as the
    /// suggestions while typing would ask Discogs for too many.
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<String>,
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
            image: None,
        }
    }

    /// The same artist, with the URL of their photo.
    fn with_photo(self) -> Self {
        ArtistJson {
            image: Some(Subject::Artist(self.id).url()),
            ..self
        }
    }
}

/// A hop with its proof track: the `Link` of the API contract.
#[derive(Serialize)]
struct LinkJson {
    #[serde(rename = "type")]
    kind: &'static str,
    title: String,
    /// The credits under the title, a line per role, such as
    /// `{ "role": "Featuring", "names": ["Drake"] }`; none for a group.
    credits: Vec<CreditLine>,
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
    /// The URL of the cover: of the master if the proof track has one, else
    /// of the release.
    #[serde(skip_serializing_if = "Option::is_none")]
    cover: Option<String>,
}

impl From<Proof> for LinkJson {
    fn from(proof: Proof) -> Self {
        LinkJson {
            kind: proof.kind.name(),
            title: proof.title,
            credits: proof.credits,
            album: proof.album,
            year: proof.year,
            others: proof.others,
            credited_as: proof.to_as.or(proof.from_as),
            cover: match (proof.master, proof.release) {
                (Some(master), _) => Some(Subject::Master(master).url()),
                (None, Some(release)) => Some(Subject::Release(release).url()),
                (None, None) => None,
            },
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
    #[serde(rename_all = "camelCase")]
    Found {
        artists: Vec<ArtistJson>,
        links: Vec<LinkJson>,
        /// See [`graph::Search::other_routes`]: [`graph::ROUTE_LIMIT`]
        /// stands for a million or more.
        other_routes: u64,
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

/// The answer for an artist of the query that is not in the network, if any.
fn unknown_artist(network: &Network, query: &PathQuery) -> Option<Response> {
    [query.from, query.to]
        .into_iter()
        .find(|&id| network.artist(id).is_none())
        .map(no_such_artist)
}

fn no_such_artist(id: DiscogsId) -> Response {
    error(StatusCode::NOT_FOUND, format!("artist {id} does not exist"))
}

async fn find_path(State(loaded): Shared, Query(query): Query<PathQuery>) -> Response {
    let network = &loaded.network;
    if let Some(unknown) = unknown_artist(network, &query) {
        return unknown;
    }
    let search = network
        .search(query.from, query.to)
        .expect("both artists exist");
    let outcome = match search.path {
        None => PathOutcome::NoPath { no_path: true },
        Some(path) => match links(&loaded, &path.artists) {
            Ok(links) => PathOutcome::Found {
                artists: with_photos(network, &path.artists),
                links,
                other_routes: search.other_routes,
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

/// One of the strongest routes, without proof tracks.
#[derive(Serialize)]
struct RouteJson {
    artists: Vec<RouteArtistJson>,
    /// The kind of each hop: `types[i]` lies between `artists[i]` and
    /// `artists[i + 1]`.
    types: Vec<&'static str>,
    /// The number of tracks made together along the route; see
    /// [`graph::Path::strength`].
    strength: u64,
}

#[derive(Serialize)]
struct RouteArtistJson {
    id: DiscogsId,
    name: String,
}

#[derive(Serialize)]
struct RoutesJson {
    routes: Vec<RouteJson>,
}

async fn strongest_routes(State(loaded): Shared, Query(query): Query<PathQuery>) -> Response {
    if let Some(unknown) = unknown_artist(&loaded.network, &query) {
        return unknown;
    }
    let routes = loaded
        .network
        .strongest_routes(query.from, query.to)
        .expect("both artists exist");
    let routes = routes
        .iter()
        .map(|route| RouteJson {
            artists: route
                .artists
                .iter()
                .map(|artist| RouteArtistJson {
                    id: artist.id,
                    name: artist.name.to_owned(),
                })
                .collect(),
            types: route.hops.iter().map(|hop| hop.kind.name()).collect(),
            strength: route.strength(),
        })
        .collect();
    Json(RoutesJson { routes }).into_response()
}

#[derive(Deserialize)]
struct RouteQuery {
    #[serde(default)]
    artists: String,
}

/// A route with the proof track of each hop: the `artists` and `links` of a
/// path.
#[derive(Serialize)]
struct ProvenRouteJson {
    artists: Vec<ArtistJson>,
    links: Vec<LinkJson>,
}

async fn open_route(State(loaded): Shared, Query(query): Query<RouteQuery>) -> Response {
    let network = &loaded.network;
    let ids: Result<Vec<DiscogsId>, _> = query.artists.split(',').map(str::parse).collect();
    let Some(ids) = ids.ok().filter(|ids| ids.len() >= 2) else {
        return error(
            StatusCode::BAD_REQUEST,
            "artists must be two or more artist ids separated by commas, such as 1,2,3".into(),
        );
    };
    let mut artists = Vec::with_capacity(ids.len());
    for id in ids {
        match network.artist(id) {
            Some(artist) => artists.push(artist),
            None => return no_such_artist(id),
        }
    }
    if let Some(pair) = artists
        .windows(2)
        .find(|pair| network.connection(pair[0].id, pair[1].id).is_none())
    {
        let (a, b) = (pair[0].name, pair[1].name);
        return error(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("{a} and {b} are not connected"),
        );
    }
    match links(&loaded, &artists) {
        Ok(links) => Json(ProvenRouteJson {
            artists: with_photos(network, &artists),
            links,
        })
        .into_response(),
        Err(err) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("{err:#}")),
    }
}

/// The artists of a path or route, with their detail and photo.
fn with_photos(network: &Network, artists: &[graph::Artist<'_>]) -> Vec<ArtistJson> {
    artists
        .iter()
        .map(|&artist| ArtistJson::new(network, artist).with_photo())
        .collect()
}

/// The proof track of every hop of a path or route: artists that are
/// connected one to the next.
fn links(loaded: &Loaded, artists: &[graph::Artist<'_>]) -> anyhow::Result<Vec<LinkJson>> {
    // A request that panicked can't have left a read-only connection in a
    // bad state.
    let proofs = loaded.proofs.lock().unwrap_or_else(PoisonError::into_inner);
    artists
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

async fn artist_photo(State(loaded): Shared, UrlPath(id): UrlPath<DiscogsId>) -> Response {
    picture(&loaded, Subject::Artist(id)).await
}

async fn master_cover(State(loaded): Shared, UrlPath(id): UrlPath<u32>) -> Response {
    picture(&loaded, Subject::Master(id)).await
}

async fn release_cover(State(loaded): Shared, UrlPath(id): UrlPath<u32>) -> Response {
    picture(&loaded, Subject::Release(id)).await
}

/// A picture as an HTTP answer.
async fn picture(loaded: &Loaded, subject: Subject) -> Response {
    match loaded.images.get(subject).await {
        Lookup::Found(image) => (
            [
                (header::CONTENT_TYPE, image.content_type),
                // The server keeps it; the browser may too, for a week.
                (header::CACHE_CONTROL, "public, max-age=604800"),
            ],
            image.bytes,
        )
            .into_response(),
        Lookup::NotFound => error(StatusCode::NOT_FOUND, "no picture".into()),
        Lookup::Unavailable => error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Discogs can't be asked right now; try again later".into(),
        ),
    }
}

fn error(status: StatusCode, message: String) -> Response {
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}
