//! The strongest of all equally short routes, for the list behind "+N other
//! routes". Mini-Discogs → ingest → API.

mod common;

use axum::http::StatusCode;
use common::{Backend, names};
use serde_json::{Value, json};

#[tokio::test]
async fn three_equally_short_routes_come_back_strongest_first() {
    let backend = Backend::from_mini_discogs();

    // Through Fan One (1 + 1 tracks), Fan Two (3 + 1) or Fan Three (2 + 1).
    let routes = backend.routes("Fan Start", "Fan End").await;

    let summary: Vec<_> = routes
        .iter()
        .map(|route| (names(route)[1].clone(), route["strength"].clone()))
        .collect();
    assert_eq!(
        summary,
        [
            ("Fan Two".to_owned(), json!(4)),
            ("Fan Three".to_owned(), json!(3)),
            ("Fan One".to_owned(), json!(2)),
        ]
    );
}

#[tokio::test]
async fn a_route_has_its_artists_the_kind_of_each_hop_and_no_proof_tracks() {
    let backend = Backend::from_mini_discogs();

    let routes = backend.routes("Fan Start", "Fan End").await;

    let route = &routes[0];
    assert_eq!(names(route), ["Fan Start", "Fan Two", "Fan End"]);
    assert_eq!(
        route["artists"][1]["id"],
        backend.artist_id("Fan Two").await
    );
    assert_eq!(route["types"], json!(["feature", "feature"]));
    let keys: Vec<_> = route.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["artists", "strength", "types"], "{route}");
}

#[tokio::test]
async fn the_first_route_is_the_path() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Path Start", "Path End").await;
    let routes = backend.routes("Path Start", "Path End").await;

    assert_eq!(routes.len(), 2);
    assert_eq!(names(&routes[0]), names(&path));
}

#[tokio::test]
async fn no_path_gives_no_routes() {
    let backend = Backend::from_mini_discogs();

    let routes = backend.routes("Island One A", "Island Two B").await;

    assert_eq!(routes, Vec::<Value>::new());
}

#[tokio::test]
async fn an_unknown_artist_is_not_found() {
    let backend = Backend::from_mini_discogs();
    let drake = backend.artist_id("Drake").await;

    let (status, _) = backend
        .get(&format!("/api/routes?from={drake}&to=999999999"))
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}
