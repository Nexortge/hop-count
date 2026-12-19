//! The proof track of each hop: which track is shown, with what. Mini-Discogs
//! → ingest → API.

mod common;

use common::{Backend, names};
use serde_json::json;

#[tokio::test]
async fn drake_to_kendrick_shows_poetic_justice_with_album_and_year() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Drake", "Kendrick Lamar").await;

    assert_eq!(
        path["links"][0],
        json!({
            "type": "feature",
            "title": "Poetic Justice",
            "credit": "Featuring",
            "album": "Good Kid, M.A.A.d City",
            "year": 2012,
            "others": 0,
            "cover": "/api/covers/masters/489469",
        })
    );
}

#[tokio::test]
async fn a_track_on_more_pressings_wins_from_an_album_track() {
    let backend = Backend::from_mini_discogs();

    // Releases 5020–5024: "Album Cut" on an album with one release comes
    // first in the dump; "Big Hit" is on three pressings of a single, the
    // earliest from 2011; "Deep Cut" is on a second album.
    let path = backend.path("Hitmaker", "Hook Singer").await;

    assert_eq!(names(&path), ["Hitmaker", "Hook Singer"]);
    assert_eq!(path["links"][0]["title"], "Big Hit");
    assert_eq!(path["links"][0]["album"], "Big Hit");
    assert_eq!(path["links"][0]["year"], 2011);
}

#[tokio::test]
async fn others_counts_the_other_tracks_made_together() {
    let backend = Backend::from_mini_discogs();

    // Big Hit (three pressings, counted once), Album Cut and Deep Cut.
    let path = backend.path("Hitmaker", "Hook Singer").await;

    assert_eq!(path["links"][0]["others"], 2);
}

#[tokio::test]
async fn between_equally_known_tracks_the_earliest_is_the_proof() {
    let backend = Backend::from_mini_discogs();

    // Releases 5025 (2005) and 5026 (1999), one release each.
    let path = backend.path("Old Timer", "Young Gun").await;

    assert_eq!(path["links"][0]["title"], "Earlier Track");
    assert_eq!(path["links"][0]["year"], 1999);
    assert_eq!(path["links"][0]["others"], 1);
}

#[tokio::test]
async fn a_member_without_a_track_together_has_the_group_as_proof() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Dave Grohl", "Foo Fighters").await;

    assert_eq!(
        path["links"][0],
        json!({ "type": "member", "title": "Foo Fighters", "credit": "Member", "others": 0 })
    );
}
