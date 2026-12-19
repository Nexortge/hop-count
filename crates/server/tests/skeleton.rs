//! Skeleton: the backend as a whole. Mini-Discogs → ingest → API.

mod common;

use axum::http::StatusCode;
use common::Backend;
use serde_json::json;

#[tokio::test]
async fn drake_to_kendrick_is_one_hop_via_a_feature() {
    let backend = Backend::from_mini_discogs();
    let drake = backend.artist_id("Drake").await;
    let kendrick = backend.artist_id("Kendrick Lamar").await;

    let (status, path) = backend
        .get(&format!("/api/path?from={drake}&to={kendrick}"))
        .await;

    assert_eq!(status, StatusCode::OK);
    let names: Vec<_> = path["artists"]
        .as_array()
        .unwrap()
        .iter()
        .map(|artist| artist["name"].clone())
        .collect();
    assert_eq!(names, [json!("Drake"), json!("Kendrick Lamar")]);
    let links = path["links"].as_array().unwrap();
    assert_eq!(links.len(), 1, "1 hop");
    assert_eq!(links[0]["type"], "feature");
    assert_eq!(links[0]["title"], "Poetic Justice");
}

#[tokio::test]
async fn artist_search_by_exact_name_ignores_case() {
    let backend = Backend::from_mini_discogs();

    let (status, hits) = backend.get("/api/artists?q=kendrick%20lamar").await;

    assert_eq!(status, StatusCode::OK);
    let hits = hits.as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["name"], "Kendrick Lamar");
}

#[tokio::test]
async fn an_unknown_name_gives_an_empty_list() {
    let backend = Backend::from_mini_discogs();

    let (status, hits) = backend.get("/api/artists?q=Mozart").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(hits, json!([]));
}
