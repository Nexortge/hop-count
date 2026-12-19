//! Finding artists by name, and the detail line that tells namesakes apart.
//! Networks built with the public builder, searched with the public
//! interface.

use common::evidence;
use graph::{ArtistNames, Kind, Network, NetworkBuilder};

mod common;

/// An artist for [`network`]: Discogs id, name, name variations and number
/// of releases.
struct Named {
    id: u32,
    name: &'static str,
    variations: &'static [&'static str],
    releases: u32,
}

fn named(id: u32, name: &'static str, releases: u32) -> Named {
    Named {
        id,
        name,
        variations: &[],
        releases,
    }
}

fn network(artists: &[Named]) -> Network {
    let mut builder = NetworkBuilder::new();
    for artist in artists {
        builder.name_artist(
            artist.id,
            ArtistNames {
                id: artist.id,
                name: artist.name.to_owned(),
                variations: artist.variations.iter().map(|v| v.to_string()).collect(),
                ..ArtistNames::default()
            },
        );
        for _ in 0..artist.releases {
            builder.add_release(artist.id, None);
        }
    }
    builder.build().0
}

/// The names found for `query`, best first.
fn found(network: &Network, query: &str) -> Vec<String> {
    network
        .find_artists(query)
        .iter()
        .map(|artist| artist.name.to_owned())
        .collect()
}

#[test]
fn case_and_accents_dont_matter() {
    let network = network(&[named(1, "Beyoncé", 1), named(2, "Sigur Rós", 1)]);

    assert_eq!(found(&network, "beyonce"), ["Beyoncé"]);
    assert_eq!(found(&network, "BEYONCÉ"), ["Beyoncé"]);
    assert_eq!(found(&network, "sigur ros"), ["Sigur Rós"]);
}

#[test]
fn punctuation_and_spaces_dont_matter() {
    let network = network(&[named(1, "Jay-Z", 1), named(2, "Mr. James Barth & A.D.", 1)]);

    assert_eq!(found(&network, "jay z"), ["Jay-Z"]);
    assert_eq!(
        found(&network, "  Mr James  Barth A D "),
        ["Mr. James Barth & A.D."]
    );
}

#[test]
fn a_typo_still_finds_the_artist() {
    let network = network(&[named(1, "Kendrick Lamar", 1), named(2, "Drake", 1)]);

    assert_eq!(found(&network, "Kendrik Lamar"), ["Kendrick Lamar"]);
    assert_eq!(found(&network, "Kendirck Lamar"), ["Kendrick Lamar"]);
    assert_eq!(found(&network, "Drkae"), ["Drake"]);
}

#[test]
fn a_short_query_allows_fewer_typos() {
    let network = network(&[named(1, "Abba", 1), named(2, "Ab", 1)]);

    // One typo in four letters; none in two.
    assert_eq!(found(&network, "Abbe"), ["Abba"]);
    assert!(found(&network, "Ac").is_empty());
}

#[test]
fn the_start_of_a_name_finds_it_while_typing() {
    let network = network(&[named(1, "Kendrick Lamar", 1)]);

    assert_eq!(found(&network, "Kendr"), ["Kendrick Lamar"]);
}

#[test]
fn an_exact_name_counts_ten_times_its_releases_against_the_start_of_a_name() {
    let network = network(&[
        named(1, "The", 86),
        named(2, "The Beatles", 27000),
        named(3, "Air", 1000),
        named(4, "Air Supply", 2000),
    ]);

    // While typing "the", The Beatles; typed in full, Air.
    assert_eq!(found(&network, "the"), ["The Beatles", "The"]);
    assert_eq!(found(&network, "air"), ["Air", "Air Supply"]);
}

#[test]
fn a_typo_goes_after_every_exact_name_and_start_of_a_name() {
    // Better known, but a worse match.
    let network = network(&[
        named(1, "Brake", 5000),
        named(2, "Drakeo", 100),
        named(3, "Drake", 1),
    ]);

    assert_eq!(found(&network, "Drake"), ["Drakeo", "Drake", "Brake"]);
}

#[test]
fn of_equal_matches_the_artist_with_the_most_releases_goes_first() {
    let network = network(&[
        named(1, "Nirvana", 2),
        named(2, "Nirvana", 300),
        named(3, "Nirvana", 40),
    ]);

    let ids: Vec<u32> = network
        .find_artists("nirvana")
        .iter()
        .map(|artist| artist.id)
        .collect();
    assert_eq!(ids, [2, 3, 1]);
}

#[test]
fn a_name_variation_counts_a_tenth_of_the_releases() {
    // Pete Drake and Wolfgang Amadeus Mozart are credited "Drake" and
    // "Mozart" on some records.
    let network = network(&[
        Named {
            id: 1,
            name: "Pete Drake",
            variations: &["Drake"],
            releases: 3700,
        },
        named(2, "Drake", 2500),
        named(3, "Drake", 300),
        Named {
            id: 4,
            name: "Wolfgang Amadeus Mozart",
            variations: &["Mozart"],
            releases: 56000,
        },
        named(5, "Mozart", 74),
    ]);

    assert_eq!(found(&network, "Drake"), ["Drake", "Pete Drake", "Drake"]);
    assert_eq!(
        found(&network, "Mozart"),
        ["Wolfgang Amadeus Mozart", "Mozart"]
    );
}

#[test]
fn an_artist_is_found_once() {
    let network = network(&[Named {
        id: 1,
        name: "MF DOOM",
        variations: &["MF Doom", "M.F. DOOM", "DOOM"],
        releases: 1,
    }]);

    assert_eq!(found(&network, "MF DOOM"), ["MF DOOM"]);
}

#[test]
fn at_most_ten_artists_are_found() {
    let names: Vec<Named> = (1..=30).map(|id| named(id, "Namesake", id)).collect();
    let network = network(&names);

    let hits = network.find_artists("namesake");

    assert_eq!(hits.len(), graph::FOUND_ARTISTS);
    assert_eq!(hits[0].id, 30, "the most releases first");
}

#[test]
fn nothing_is_found_for_an_empty_or_unknown_name() {
    let network = network(&[named(1, "Drake", 1)]);

    assert!(found(&network, "").is_empty());
    assert!(found(&network, "  ").is_empty());
    assert!(found(&network, "Metallica").is_empty());
}

#[test]
fn a_name_of_only_signs_is_found_too() {
    let network = network(&[named(1, "!!!", 1), named(2, "Drake", 1)]);

    assert_eq!(found(&network, "!!!"), ["!!!"]);
}

#[test]
fn the_detail_counts_releases_and_the_years_active() {
    let mut builder = NetworkBuilder::new();
    builder.add_artist(1, "Rihanna");
    for year in [Some(2007), Some(2005), None, Some(2016)] {
        builder.add_release(1, year);
    }
    // Only connected: no releases, so no years either.
    builder.connect(
        (2, "Unreleased"),
        (1, "Rihanna"),
        Kind::Feature,
        evidence(),
        1,
    );
    let (network, _) = builder.build();

    let detail = network.detail(1).unwrap();
    assert_eq!(detail.releases, 4);
    assert_eq!(detail.years, Some((2005, 2016)));
    let detail = network.detail(2).unwrap();
    assert_eq!((detail.releases, detail.years), (0, None));
}

#[test]
fn the_detail_names_the_partner_with_the_most_tracks_together() {
    let mut builder = NetworkBuilder::new();
    let connect = |builder: &mut NetworkBuilder, other: (u32, &str), tracks: u64| {
        for track in 0..tracks {
            builder.connect(
                (1, "Rihanna"),
                other,
                Kind::Feature,
                evidence(),
                other.0 as u64 * 100 + track,
            );
        }
    };
    connect(&mut builder, (2, "Drake"), 3);
    connect(&mut builder, (3, "Calvin Harris"), 5);
    connect(&mut builder, (4, "Jay-Z"), 1);
    // Only on posse cuts, which a path doesn't use either.
    for track in 0..9 {
        builder.connect_on_large_track(
            (1, "Rihanna"),
            (5, "Posse"),
            Kind::Feature,
            evidence(),
            900 + track,
        );
    }
    let (network, _) = builder.build();

    let partner = network.detail(1).unwrap().partner.unwrap();
    assert_eq!(partner.name, "Calvin Harris");
    assert_eq!(network.detail(4).unwrap().partner.unwrap().name, "Rihanna");
}

#[test]
fn of_equally_strong_partners_the_best_known_is_named() {
    let mut builder = NetworkBuilder::new();
    for (id, name, releases) in [(2, "Obscure", 1), (3, "Famous", 80), (4, "Middling", 10)] {
        builder.connect(
            (1, "Artist"),
            (id, name),
            Kind::Feature,
            evidence(),
            u64::from(id),
        );
        for _ in 0..releases {
            builder.add_release(id, None);
        }
    }
    let (network, _) = builder.build();

    assert_eq!(network.detail(1).unwrap().partner.unwrap().name, "Famous");
}

#[test]
fn an_artist_without_connections_has_no_partner() {
    let mut builder = NetworkBuilder::new();
    builder.add_artist(1, "Loner");
    builder.add_release(1, None);
    let (network, _) = builder.build();

    assert!(network.detail(1).unwrap().partner.is_none());
    assert!(network.detail(99).is_none());
}

#[test]
fn an_artist_without_connections_or_releases_is_left_out() {
    // A namesake only credited as a writer: no music, no connections.
    let network = network(&[named(1, "Drake", 0), named(2, "Drake", 5)]);

    assert_eq!(found(&network, "drake"), ["Drake"]);
    assert!(network.artist(1).is_none());
    assert!(network.artist(2).is_some());
    assert_eq!(network.artist_count(), 1);
}

#[test]
fn under_three_letters_only_the_exact_name_is_found() {
    let network = network(&[named(1, "U2", 10), named(2, "U2 Tribute", 900)]);

    assert_eq!(found(&network, "U2"), ["U2"]);
    assert!(found(&network, "U").is_empty());
    assert_eq!(found(&network, "U2 "), ["U2"]);
}

#[test]
fn under_four_letters_name_variations_dont_count() {
    // Discogs has the London Symphony Orchestra credited as just "The".
    let network = network(&[
        Named {
            id: 1,
            name: "London Symphony Orchestra",
            variations: &["The", "LSO"],
            releases: 90000,
        },
        named(2, "The Beatles", 27000),
        named(3, "LSO", 3),
    ]);

    assert_eq!(found(&network, "the"), ["The Beatles"]);
    assert_eq!(found(&network, "lso"), ["LSO"]);
    assert_eq!(
        found(&network, "London Symphony"),
        ["London Symphony Orchestra"]
    );
}
