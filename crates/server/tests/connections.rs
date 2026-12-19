//! Which credits connect two artists: the role table and the rules for
//! features and production. Mini-Discogs → ingest → API.

mod common;

use common::{Backend, names};
use serde_json::json;

#[tokio::test]
async fn a_feat_join_between_the_main_artists_is_a_feature() {
    let backend = Backend::from_mini_discogs();

    // Release 5001: "Shazz Feat. Derek Bays", no Featuring credit.
    let path = backend.path("Shazz", "Derek Bays").await;

    assert_eq!(names(&path), ["Shazz", "Derek Bays"]);
    assert_eq!(path["links"][0]["type"], "feature");
    assert_eq!(path["links"][0]["title"], "Fallin' In Love (Vocal Mix)");
    assert_eq!(
        path["links"][0]["credits"],
        json!([{ "names": ["Shazz"] }, { "role": "Featuring", "names": ["Derek Bays"] }])
    );
}

#[tokio::test]
async fn an_addition_in_brackets_overrules_the_base_role() {
    let backend = Backend::from_mini_discogs();

    // Release 5008: "Vocals [Featuring]" is a feature, plain "Vocals" is a
    // session musician.
    let featured = backend.path("Singer Songwriter", "Featured Singer").await;
    let session = backend.path("Singer Songwriter", "Session Singer").await;

    assert_eq!(names(&featured), ["Singer Songwriter", "Featured Singer"]);
    assert_eq!(featured["links"][0]["type"], "feature");
    assert_eq!(
        featured["links"][0]["credits"][1],
        json!({ "role": "Featuring", "names": ["Featured Singer"] })
    );
    assert_eq!(session["noPath"], true, "{session}");
}

#[tokio::test]
async fn an_artist_with_only_an_unknown_role_is_left_out_and_the_role_is_in_the_overview() {
    let backend = Backend::from_mini_discogs();

    // Without a connection or any music made, the theremin player is left
    // out of the network altogether.
    assert!(!backend.finds("Theremin Player").await);
    let overview =
        std::fs::read_to_string(backend.build_dir().join(ingest::UNCLASSIFIED_ROLES_FILE)).unwrap();
    let mut lines = overview.lines();
    assert_eq!(lines.next(), Some("count\trole"));
    assert!(
        lines.any(|line| line == "1\ttheremin wrangler"),
        "{overview}"
    );
    assert!(!overview.contains("featuring"), "{overview}");
}

#[tokio::test]
async fn an_artist_after_a_remixed_by_join_is_not_a_main_artist() {
    let backend = Backend::from_mini_discogs();

    // Release 5003: "Kerri Chandler Remixed By Dennis Ferrer".
    let path = backend.path("Kerri Chandler", "Dennis Ferrer").await;

    assert_eq!(path["noPath"], true, "{path}");
}

#[tokio::test]
async fn an_unknown_join_makes_a_main_artist_and_is_in_the_overview() {
    let backend = Backend::from_mini_discogs();

    // Release 5009: "Hans Zusammen Mit Grete"; the join is not in the table.
    let path = backend.path("Hans", "Grete").await;

    assert_eq!(names(&path), ["Hans", "Grete"]);
    assert_eq!(path["links"][0]["type"], "feature");
    let overview =
        std::fs::read_to_string(backend.build_dir().join(ingest::UNCLASSIFIED_JOINS_FILE)).unwrap();
    let mut lines = overview.lines();
    assert_eq!(lines.next(), Some("count\tjoin"));
    assert_eq!(lines.collect::<Vec<_>>(), ["1\tzusammen mit"]);
}

#[tokio::test]
async fn get_lucky_connects_pharrell_and_nile_rodgers() {
    let backend = Backend::from_mini_discogs();

    // Release 5004: Get Lucky is Daft Punk with two guests, three artists.
    let path = backend.path("Pharrell Williams", "Nile Rodgers").await;

    assert_eq!(names(&path), ["Pharrell Williams", "Nile Rodgers"]);
    assert_eq!(path["links"][0]["type"], "feature");
    assert_eq!(path["links"][0]["title"], "Get Lucky");
}

#[tokio::test]
async fn a_posse_cut_connects_every_guest_to_the_main_artist_but_not_to_each_other() {
    let backend = Backend::from_mini_discogs();

    // Release 5005: "DJ Host Feat. Rapper 1, Rapper 2, …, Rapper 9 & Rapper 10".
    let to_host = backend.path("DJ Host", "Rapper 10").await;
    let between_guests = backend.path("Rapper 1", "Rapper 2").await;

    assert_eq!(names(&to_host), ["DJ Host", "Rapper 10"]);
    assert_eq!(to_host["links"][0]["type"], "feature");
    assert_eq!(to_host["links"][0]["title"], "Posse Cut");
    assert_eq!(names(&between_guests), ["Rapper 1", "DJ Host", "Rapper 2"]);
}

#[tokio::test]
async fn an_album_producer_is_connected_with_the_album_as_proof() {
    let backend = Backend::from_mini_discogs();

    // Release 5006: "Producer" at release level, for no track in particular.
    let path = backend.path("Album Artist", "Album Producer").await;

    assert_eq!(names(&path), ["Album Artist", "Album Producer"]);
    assert_eq!(path["links"][0]["type"], "production");
    assert_eq!(path["links"][0]["title"], "The Album");
    assert_eq!(path["links"][0]["album"], json!(null));
}

#[tokio::test]
async fn an_executive_producer_is_not_connected() {
    let backend = Backend::from_mini_discogs();

    // Without a connection or any music made, Label Boss is left out of
    // the network altogether.
    assert!(!backend.finds("Label Boss").await);
}

#[tokio::test]
async fn a_co_producer_of_a_track_is_connected_with_the_track_as_proof() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Album Artist", "Track Producer").await;

    assert_eq!(path["links"][0]["type"], "production");
    assert_eq!(path["links"][0]["title"], "One");
    assert_eq!(path["links"][0]["album"], "The Album");
}

#[tokio::test]
async fn a_track_credit_goes_before_the_same_credit_on_the_release() {
    let backend = Backend::from_mini_discogs();

    // Release 5006: "Both Producer" is credited on the release and on track "Two".
    let path = backend.path("Album Artist", "Both Producer").await;

    assert_eq!(path["links"][0]["type"], "production");
    assert_eq!(path["links"][0]["title"], "Two");
}

#[tokio::test]
async fn a_featuring_credit_only_at_release_level_counts_with_the_release_as_proof() {
    let backend = Backend::from_mini_discogs();

    // Release 5002: "Featuring" at release level, for no track in particular.
    let path = backend.path("Wink", "Lil Louis").await;

    assert_eq!(names(&path), ["Wink", "Lil Louis"]);
    assert_eq!(path["links"][0]["type"], "feature");
    assert_eq!(path["links"][0]["title"], "Another Day");
    assert_eq!(path["links"][0]["album"], json!(null));
}

#[tokio::test]
async fn a_featuring_credit_at_release_level_for_some_tracks_counts_for_those_tracks() {
    let backend = Backend::from_mini_discogs();

    // Release 5002: "Featuring" at release level with tracks "B1 to B2".
    let path = backend.path("Wink", "B-Side Singer").await;

    assert_eq!(path["links"][0]["type"], "feature");
    assert_eq!(path["links"][0]["title"], "Another Night");
    assert_eq!(path["links"][0]["album"], "Another Day");
}

#[tokio::test]
async fn a_feat_join_between_the_main_artists_of_the_release_counts() {
    let backend = Backend::from_mini_discogs();

    // Release 5010: "Critical Point (Feat.) Vikter Duplaix" on the release,
    // but the tracks only name Critical Point.
    let path = backend.path("Critical Point", "Vikter Duplaix").await;

    assert_eq!(names(&path), ["Critical Point", "Vikter Duplaix"]);
    assert_eq!(path["links"][0]["type"], "feature");
    assert_eq!(path["links"][0]["title"], "Sleepless");
    assert_eq!(
        path["links"][0]["credits"][1],
        json!({ "role": "Featuring", "names": ["Vikter Duplaix"] })
    );
}
