//! Artists from the artists dump: members of groups, aliases and names.
//! Mini-Discogs → ingest → API.

mod common;

use axum::http::StatusCode;
use common::{Backend, names};
use serde_json::{Value, json};

/// Discogs ids from the mini-Discogs.
const DAVE_GROHL: u32 = 1040;
const NIRVANA_US: u32 = 1041;
const NIRVANA_UK: u32 = 1043;
const VIKTOR_VAUGHN: u32 = 1045;
const MF_DOOM: u32 = 1046;

async fn search(backend: &Backend, query: &str) -> Vec<Value> {
    let (status, hits) = backend
        .get(&format!("/api/artists?q={}", query.replace(' ', "%20")))
        .await;
    assert_eq!(status, StatusCode::OK);
    hits.as_array().unwrap().clone()
}

async fn path_by_id(backend: &Backend, from: u32, to: u32) -> Value {
    let (status, path) = backend.get(&format!("/api/path?from={from}&to={to}")).await;
    assert_eq!(status, StatusCode::OK, "{path}");
    path
}

#[tokio::test]
async fn dave_grohl_to_nirvana_is_one_hop_as_a_member() {
    let backend = Backend::from_mini_discogs();

    let path = path_by_id(&backend, DAVE_GROHL, NIRVANA_US).await;

    assert_eq!(names(&path), ["Dave Grohl", "Nirvana"]);
    assert_eq!(path["links"][0]["type"], "member");
}

#[tokio::test]
async fn a_group_can_be_in_the_middle_of_a_path() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Kurt Cobain", "Foo Fighters").await;

    assert_eq!(
        names(&path),
        ["Kurt Cobain", "Nirvana", "Dave Grohl", "Foo Fighters"]
    );
}

#[tokio::test]
async fn mf_doom_and_viktor_vaughn_are_the_same_artist() {
    let backend = Backend::from_mini_discogs();

    let by_alias = search(&backend, "Viktor Vaughn").await;
    let by_name = search(&backend, "MF DOOM").await;

    // MF DOOM has the most releases, so that is the name shown.
    assert_eq!(by_alias.len(), 1, "{by_alias:?}");
    assert_eq!(by_alias[0]["id"], MF_DOOM);
    assert_eq!(by_alias[0]["name"], "MF DOOM");
    assert_eq!(by_name, by_alias);
}

#[tokio::test]
async fn a_name_variation_finds_the_artist() {
    let backend = Backend::from_mini_discogs();

    // "Victor Vaughn" is how Viktor Vaughn is spelled on some records.
    let hits = search(&backend, "Victor Vaughn").await;

    assert_eq!(names(&json!({ "artists": hits })), ["MF DOOM"]);
}

#[tokio::test]
async fn a_credit_under_an_alias_says_as_which_alias() {
    let backend = Backend::from_mini_discogs();

    // Release 5013: "Raedawn" by Viktor Vaughn featuring Apani B. Fly Emcee.
    let path = backend.path("MF DOOM", "Apani B. Fly Emcee").await;

    assert_eq!(names(&path), ["MF DOOM", "Apani B. Fly Emcee"]);
    assert_eq!(path["links"][0]["title"], "Raedawn");
    assert_eq!(path["links"][0]["as"], "Viktor Vaughn");
}

#[tokio::test]
async fn a_credit_under_the_shown_name_has_no_as() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Drake", "Kendrick Lamar").await;

    assert!(path["links"][0].get("as").is_none(), "{path}");
}

#[tokio::test]
async fn the_id_of_an_alias_leads_to_the_merged_artist() {
    let backend = Backend::from_mini_discogs();
    let apani = backend.artist_id("Apani B. Fly Emcee").await;

    let path = path_by_id(&backend, VIKTOR_VAUGHN, apani.as_u64().unwrap() as u32).await;

    assert_eq!(names(&path), ["MF DOOM", "Apani B. Fly Emcee"]);
    assert_eq!(path["artists"][0]["id"], MF_DOOM);
}

#[tokio::test]
async fn a_duo_with_an_alias_to_another_duo_with_a_shared_half_stays_two_artists() {
    let backend = Backend::from_mini_discogs();

    let path = backend
        .path("Mr. James Barth & A.D.", "Alexi Delano & Cari Lekebusch")
        .await;

    assert_eq!(
        names(&path),
        [
            "Mr. James Barth & A.D.",
            "Alexi Delano",
            "Alexi Delano & Cari Lekebusch"
        ]
    );
}

#[tokio::test]
async fn the_two_nirvanas_stay_two_artists_without_the_discogs_suffix() {
    let backend = Backend::from_mini_discogs();

    let hits = search(&backend, "Nirvana").await;

    let mut ids: Vec<_> = hits.iter().map(|hit| hit["id"].clone()).collect();
    ids.sort_by_key(|id| id.as_u64());
    assert_eq!(ids, [json!(NIRVANA_US), json!(NIRVANA_UK)]);
    assert!(hits.iter().all(|hit| hit["name"] == "Nirvana"), "{hits:?}");
    let path = path_by_id(&backend, NIRVANA_US, NIRVANA_UK).await;
    assert_eq!(path["noPath"], true, "{path}");
}
