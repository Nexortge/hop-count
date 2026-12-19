//! Finding artists by name, with typos and aliases, the best known first,
//! and a detail line to tell namesakes apart. Mini-Discogs → ingest → API.

mod common;

use axum::http::StatusCode;
use common::Backend;
use serde_json::{Value, json};

/// Discogs ids from the mini-Discogs.
const NIRVANA_US: u32 = 1041;
const NIRVANA_UK: u32 = 1043;

async fn search(backend: &Backend, query: &str) -> Vec<Value> {
    let (status, hits) = backend
        .get(&format!("/api/artists?q={}", query.replace(' ', "%20")))
        .await;
    assert_eq!(status, StatusCode::OK);
    hits.as_array().unwrap().clone()
}

fn names(hits: &[Value]) -> Vec<&str> {
    hits.iter()
        .map(|hit| hit["name"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn a_typo_finds_kendrick_lamar() {
    let backend = Backend::from_mini_discogs();

    let hits = search(&backend, "Kendrik Lamar").await;

    assert_eq!(names(&hits), ["Kendrick Lamar"]);
}

#[tokio::test]
async fn namesakes_are_told_apart_by_their_detail_the_best_known_first() {
    let backend = Backend::from_mini_discogs();

    let hits = search(&backend, "nirvana").await;

    // Nirvana (US): Bleach, Nevermind and In Utero; Kurt Cobain plays on
    // Nevermind, so of the two members he is the better known. Nirvana
    // (UK): one album from 1968, reissued in 2003; the reissue counts as
    // the year of the original.
    assert_eq!(
        hits,
        [
            json!({
                "id": NIRVANA_US,
                "name": "Nirvana",
                "detail": { "releases": 3, "from": 1989, "to": 1993, "partner": "Kurt Cobain" },
            }),
            json!({
                "id": NIRVANA_UK,
                "name": "Nirvana",
                "detail": { "releases": 2, "from": 1968, "to": 1968, "partner": "Patrick Campbell-Lyons" },
            }),
        ]
    );
}

#[tokio::test]
async fn a_writer_made_no_release_and_is_left_out() {
    let backend = Backend::from_mini_discogs();

    // Lone Wolf only wrote a song on Bleach. Discogs often links a writer
    // to the wrong artist of the same name, which would make, say, Drake
    // active since 1945. So writing is no release, and an artist without
    // releases or connections is not in the network.
    let hits = search(&backend, "Lone Wolf").await;

    assert!(hits.is_empty(), "{hits:?}");
}

#[tokio::test]
async fn the_artists_of_a_path_have_a_detail_too() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Kurt Cobain", "Dave Grohl").await;

    assert_eq!(path["artists"][1]["name"], "Nirvana");
    assert_eq!(path["artists"][1]["detail"]["releases"], 3);
}
