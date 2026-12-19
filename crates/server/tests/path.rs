//! The strongest shortest path, and what the search looked at on the way.
//! Mini-Discogs → ingest → API.

mod common;

use common::{Backend, names};
use serde_json::{Value, json};

#[tokio::test]
async fn of_two_equally_short_paths_the_strongest_wins() {
    let backend = Backend::from_mini_discogs();

    // Via Weak Middle: one track on each side. Via Strong Middle: three tracks
    // with Path Start, one with Path End.
    let path = backend.path("Path Start", "Path End").await;

    assert_eq!(names(&path), ["Path Start", "Strong Middle", "Path End"]);
    assert_eq!(path["links"][0]["others"], 2);
}

#[tokio::test]
async fn the_answer_counts_the_other_equally_short_routes() {
    let backend = Backend::from_mini_discogs();

    // Via Weak Middle as well: one other route, however many tracks
    // Path Start made with Strong Middle.
    let two_ways = backend.path("Path Start", "Path End").await;
    // A line of eight artists: no other way.
    let one_way = backend.path("Relay 1", "Relay 8").await;

    assert_eq!(two_ways["otherRoutes"], 1, "{two_ways}");
    assert_eq!(one_way["otherRoutes"], 0, "{one_way}");
}

#[tokio::test]
async fn two_islands_have_no_path() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Island One A", "Island Two B").await;

    assert_eq!(path["noPath"], true, "{path}");
    assert!(path.get("artists").is_none(), "{path}");
    assert!(checked(&path) > 0, "{path}");
}

#[tokio::test]
async fn a_path_of_many_hops_is_found() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Relay 1", "Relay 8").await;

    let relay: Vec<_> = (1..=8).map(|n| format!("Relay {n}")).collect();
    assert_eq!(names(&path), relay);
    assert_eq!(path["links"].as_array().unwrap().len(), 7);
    assert_eq!(path["links"][6]["title"], "Link 7");
}

#[tokio::test]
async fn the_answer_names_artists_looked_at_and_counts_the_connections() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Relay 1", "Relay 8").await;

    let visited = visited(&path);
    assert!(!visited.is_empty(), "{path}");
    assert!(visited.len() <= graph::VISITED_NAMES, "{path}");
    assert!(
        visited.iter().all(|name| name.starts_with("Relay ")),
        "{path}"
    );
    assert!(!visited.contains(&"Relay 1".to_owned()), "{path}");
    assert!(!visited.contains(&"Relay 8".to_owned()), "{path}");
    // At least every connection of the path.
    assert!(checked(&path) >= 7, "{path}");
}

#[tokio::test]
async fn an_artist_to_themselves_is_a_path_without_hops() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Drake", "Drake").await;

    assert_eq!(names(&path), ["Drake"]);
    assert_eq!(path["links"], json!([]));
}

/// The number of connections the search looked at.
fn checked(path: &Value) -> u64 {
    path["checked"]
        .as_u64()
        .unwrap_or_else(|| panic!("no checked: {path}"))
}

/// The names of the artists the search looked at.
fn visited(path: &Value) -> Vec<String> {
    path["visited"]
        .as_array()
        .unwrap_or_else(|| panic!("no visited: {path}"))
        .iter()
        .map(|name| name.as_str().unwrap().to_owned())
        .collect()
}
