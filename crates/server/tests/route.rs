//! Opening one of the strongest routes: the route with the proof track of
//! each hop, asked for only when it is opened. Mini-Discogs → ingest → API.

mod common;

use axum::http::StatusCode;
use common::{Backend, names};
use serde_json::Value;

#[tokio::test]
async fn the_second_route_has_the_proof_track_of_each_hop() {
    let backend = Backend::from_mini_discogs();
    let routes = backend.routes("Fan Start", "Fan End").await;
    assert_eq!(names(&routes[1]), ["Fan Start", "Fan Three", "Fan End"]);

    let (status, route) = backend.get(&uri(&routes[1])).await;

    assert_eq!(status, StatusCode::OK, "{route}");
    assert_eq!(names(&route), ["Fan Start", "Fan Three", "Fan End"]);
    let links = route["links"].as_array().unwrap();
    assert_eq!(links.len(), 2, "{route}");
    // Fan Start and Fan Three made two tracks, Fan Three and Fan End one.
    assert_eq!(links[0]["type"], "feature");
    assert!(
        ["Fan Song G", "Fan Song H"].contains(&links[0]["title"].as_str().unwrap()),
        "{route}"
    );
    assert_eq!(links[0]["others"], 1);
    assert_eq!(links[1]["title"], "Fan Song I");
    assert_eq!(links[1]["others"], 0);
}

#[tokio::test]
async fn a_route_has_the_shape_of_the_path_answer() {
    let backend = Backend::from_mini_discogs();
    let path = backend.path("Path Start", "Path End").await;
    let routes = backend.routes("Path Start", "Path End").await;

    let (status, route) = backend.get(&uri(&routes[0])).await;

    assert_eq!(status, StatusCode::OK, "{route}");
    // The artists with their detail and photo, the links with cover and all.
    assert_eq!(route["artists"], path["artists"]);
    assert_eq!(route["links"], path["links"]);
    let keys: Vec<_> = route.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["artists", "links"], "{route}");
}

#[tokio::test]
async fn two_artists_that_are_not_connected_give_an_error() {
    let backend = Backend::from_mini_discogs();

    let (status, answer) = backend.route(&["Fan Start", "Fan One", "Fan Two"]).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"], "Fan One and Fan Two are not connected");
}

#[tokio::test]
async fn an_unknown_artist_is_not_found() {
    let backend = Backend::from_mini_discogs();
    let drake = backend.artist_id("Drake").await;

    let (status, answer) = backend
        .get(&format!("/api/route?artists={drake},999999999"))
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
}

#[tokio::test]
async fn a_list_that_is_not_one_of_artist_ids_is_refused() {
    let backend = Backend::from_mini_discogs();

    // A route has two artists or more.
    for artists in ["", "1091,,1095", "1091,Fan", "-1", "1091"] {
        let (status, answer) = backend.get(&format!("/api/route?artists={artists}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{artists}: {answer}");
    }
}

/// The request for a route of the strongest-routes list.
fn uri(route: &Value) -> String {
    common::route_uri(
        route["artists"]
            .as_array()
            .unwrap()
            .iter()
            .map(|artist| &artist["id"]),
    )
}
