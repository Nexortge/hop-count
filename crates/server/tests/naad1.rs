//! Naad 1: de backend als geheel. Mini-Discogs → ingest → API.

mod common;

use axum::http::StatusCode;
use common::Backend;
use serde_json::json;

#[tokio::test]
async fn drake_naar_kendrick_is_een_hop_via_een_feature() {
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
async fn artiesten_zoeken_op_exacte_naam_negeert_hoofdletters() {
    let backend = Backend::from_mini_discogs();

    let (status, hits) = backend.get("/api/artists?q=kendrick%20lamar").await;

    assert_eq!(status, StatusCode::OK);
    let hits = hits.as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["name"], "Kendrick Lamar");
}

#[tokio::test]
async fn een_onbekende_naam_geeft_een_lege_lijst() {
    let backend = Backend::from_mini_discogs();

    let (status, hits) = backend.get("/api/artists?q=Mozart").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(hits, json!([]));
}
