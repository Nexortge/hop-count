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
            "credits": [
                { "names": ["Kendrick Lamar"] },
                { "role": "Featuring", "names": ["Drake"] },
                { "role": "Produced by", "names": ["Scoop DeVille"] },
            ],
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
        json!({ "type": "member", "title": "Foo Fighters", "credits": [], "others": 0 })
    );
}

#[tokio::test]
async fn the_credits_are_the_same_from_either_side() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Kendrick Lamar", "Drake").await;

    assert_eq!(
        path["links"][0]["credits"],
        json!([
            { "names": ["Kendrick Lamar"] },
            { "role": "Featuring", "names": ["Drake"] },
            { "role": "Produced by", "names": ["Scoop DeVille"] },
        ])
    );
}

#[tokio::test]
async fn two_guests_have_the_artist_of_the_track_on_the_first_line() {
    let backend = Backend::from_mini_discogs();

    // Release 5004: Get Lucky is Daft Punk featuring the two.
    let path = backend.path("Pharrell Williams", "Nile Rodgers").await;

    assert_eq!(
        path["links"][0]["credits"],
        json!([
            { "names": ["Daft Punk"] },
            { "role": "Featuring", "names": ["Pharrell Williams", "Nile Rodgers"] },
        ])
    );
}

#[tokio::test]
async fn a_producer_of_an_album_has_the_credits_of_the_album() {
    let backend = Backend::from_mini_discogs();

    // Release 5006: two producers at release level; the executive producer
    // is not shown.
    let path = backend.path("Album Producer", "Album Artist").await;

    assert_eq!(path["links"][0]["title"], "The Album");
    assert_eq!(
        path["links"][0]["credits"],
        json!([
            { "names": ["Album Artist"] },
            { "role": "Produced by", "names": ["Album Producer", "Both Producer"] },
        ])
    );
}

#[tokio::test]
async fn a_co_producer_is_on_a_line_of_their_own() {
    let backend = Backend::from_mini_discogs();

    // Release 5006, track "One": "Co-producer".
    let path = backend.path("Album Artist", "Track Producer").await;

    assert_eq!(
        path["links"][0]["credits"],
        json!([
            { "names": ["Album Artist"] },
            { "role": "Co-produced by", "names": ["Track Producer"] },
        ])
    );
}

#[tokio::test]
async fn a_main_artist_under_an_alias_is_named_as_on_the_record() {
    let backend = Backend::from_mini_discogs();

    // Release 5013: "Raedawn" by Viktor Vaughn, an alias of MF DOOM.
    let path = backend.path("MF DOOM", "Apani B. Fly Emcee").await;

    assert_eq!(
        path["links"][0]["credits"][0],
        json!({ "names": ["Viktor Vaughn"] })
    );
}

#[tokio::test]
async fn a_mash_up_has_no_loose_slash_and_no_mixing_or_mastering() {
    let backend = Backend::from_mini_discogs();

    // Release 5106: "Mash Band / Mash Rapper (2)", the band printed as
    // "The Mash Band", with a mix and a mastering credit.
    let path = backend.path("Mash Band", "Mash Rapper").await;

    assert_eq!(names(&path), ["Mash Band", "Mash Rapper"]);
    assert_eq!(
        path["links"][0]["credits"],
        json!([{ "names": ["The Mash Band", "Mash Rapper"] }])
    );
}
