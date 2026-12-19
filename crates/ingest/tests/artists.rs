//! Phase B and the artists dump: which aliases are merged, the names table
//! and the members of groups.

mod common;

use common::Dumps;
use graph::{Kind, Network};

const MASTERS: &str = "<masters></masters>";
const NO_RELEASES: &str = "<releases></releases>";

/// One release by each of `artists`, so they are in the network: an artist
/// without connections or releases is left out.
fn one_release_each(artists: &[u32]) -> String {
    let releases: String = artists
        .iter()
        .map(|id| {
            format!(
                r#"<release id="{id}"><artists><artist><id>{id}</id><name>Artist</name></artist></artists><title>Solo</title><tracklist><track><position>1</position><title>Solo</title></track></tracklist></release>"#
            )
        })
        .collect();
    format!("<releases>{releases}</releases>")
}

fn build(artists: &str, releases: &str) -> (ingest::BuildSummary, Network) {
    let (summary, network, _) = build_in(artists, releases);
    (summary, network)
}

/// Like `build`, and keeps the folder with the build directory.
fn build_in(artists: &str, releases: &str) -> (ingest::BuildSummary, Network, Dumps) {
    let dumps = Dumps::new(artists, MASTERS, releases);
    dumps.read().unwrap();
    let role_table = dumps.build_dir().join("test-role-table.txt");
    std::fs::write(&role_table, "[roles]\nfeature  featuring\n").unwrap();
    let summary = ingest::build(&dumps.build_dir(), &role_table).unwrap();
    let network = Network::load(&dumps.build_dir().join(graph::NETWORK_FILE)).unwrap();
    (summary, network, dumps)
}

fn merged(network: &Network, a: u32, b: u32) -> bool {
    network.artist(a).unwrap().id == network.artist(b).unwrap().id
}

#[test]
fn an_alias_is_merged_with_the_artist_named_after_its_real_name() {
    let artists = r#"<artists>
<artist><id>1</id><name>Seba</name><realname>Sebastian Ahrenberg</realname><aliases><name id="2">Sebastian Ahrenberg (2)</name></aliases></artist>
<artist><id>2</id><name>Sebastian Ahrenberg (2)</name><aliases><name id="1">Seba</name></aliases></artist>
</artists>"#;

    let (summary, network) = build(artists, &one_release_each(&[1, 2]));

    assert!(merged(&network, 1, 2));
    assert_eq!(network.artist_count(), 1);
    assert_eq!(summary.alias_clusters, 1);
    assert_eq!(summary.largest_alias_cluster, 2);
}

#[test]
fn aliases_with_different_real_names_stay_apart() {
    let artists = r#"<artists>
<artist><id>1</id><name>Andy C</name><realname>Andrew Clarke</realname><aliases><name id="2">Double Vision (2)</name></aliases></artist>
<artist><id>2</id><name>Double Vision (2)</name><realname>Andrew Clarke &amp; Ant Miles</realname><aliases><name id="1">Andy C</name></aliases></artist>
<artist><id>3</id><name>Shy FX</name><aliases><name id="4">Shy</name></aliases></artist>
<artist><id>4</id><name>Shy</name><aliases><name id="3">Shy FX</name></aliases></artist>
</artists>"#;

    let (summary, network) = build(artists, &one_release_each(&[1, 2, 3, 4]));

    assert!(!merged(&network, 1, 2));
    assert!(!merged(&network, 3, 4), "no real name on either side");
    assert_eq!(summary.alias_clusters, 0);
}

#[test]
fn a_group_with_a_member_list_is_never_merged_with_an_alias() {
    // µ-Ziq is Mike Paradinas, but as a group with members it stays a group,
    // so the member hop between them remains.
    let artists = r#"<artists>
<artist><id>1</id><name>Mike Paradinas</name><realname>Michael Paradinas</realname><aliases><name id="2">µ-Ziq</name></aliases><groups><name id="2">µ-Ziq</name></groups></artist>
<artist><id>2</id><name>µ-Ziq</name><realname>Michael Paradinas</realname><members><name id="1">Mike Paradinas</name></members><aliases><name id="1">Mike Paradinas</name></aliases></artist>
</artists>"#;

    let (_, network) = build(artists, NO_RELEASES);

    assert!(!merged(&network, 1, 2));
    assert_eq!(network.connection(1, 2).unwrap().kind, Kind::Member);
}

#[test]
fn a_chain_of_aliases_is_merged_only_along_links_that_qualify() {
    // 1 = 2 by real name, 2 = 3 by real name; 3 → 4 has another real name.
    let artists = r#"<artists>
<artist><id>1</id><name>A</name><realname>Same Person</realname><aliases><name id="2">B</name></aliases></artist>
<artist><id>2</id><name>B</name><realname>Same Person</realname><aliases><name id="1">A</name><name id="3">C</name></aliases></artist>
<artist><id>3</id><name>C</name><realname>Same  person</realname><aliases><name id="2">B</name><name id="4">D</name></aliases></artist>
<artist><id>4</id><name>D</name><realname>Someone Else</realname><aliases><name id="3">C</name></aliases></artist>
</artists>"#;

    let (summary, network) = build(artists, &one_release_each(&[1, 2, 3, 4]));

    assert!(
        merged(&network, 1, 3),
        "real names compare ignoring case and spaces"
    );
    assert!(!merged(&network, 3, 4));
    assert_eq!(summary.largest_alias_cluster, 3);
}

#[test]
fn an_artist_is_found_by_the_name_with_the_most_releases_the_aliases_and_the_variations() {
    let artists = r#"<artists>
<artist><id>1</id><name>Jakatta</name><realname>Dave Lee</realname><namevariations><name>Jakata</name></namevariations><aliases><name id="2">Joey Negro</name><name id="3">Akabu</name></aliases></artist>
<artist><id>2</id><name>Joey Negro</name><realname>Dave Lee</realname><namevariations><name>Joey Negro</name><name>J. Negro</name><name>Jakata</name></namevariations><aliases><name id="1">Jakatta</name><name id="3">Akabu</name></aliases></artist>
<artist><id>3</id><name>Akabu (3)</name><realname>Dave Lee</realname><aliases><name id="1">Jakatta</name><name id="2">Joey Negro</name></aliases></artist>
<artist><id>4</id><name>Hans (2)</name><namevariations><name>Hansi</name></namevariations></artist>
</artists>"#;
    let releases = r#"<releases>
<release id="10"><artists><artist><id>2</id><name>Joey Negro</name></artist></artists><title>Make A Move On Me</title><tracklist><track><position>1</position><title>Make A Move On Me</title></track></tracklist></release>
<release id="11"><artists><artist><id>2</id><name>Joey Negro</name></artist></artists><title>Must Be The Music</title><tracklist><track><position>1</position><title>Must Be The Music</title></track></tracklist></release>
<release id="12"><artists><artist><id>1</id><name>Jakatta</name></artist></artists><title>American Dream</title><tracklist><track><position>1</position><title>American Dream</title></track></tracklist></release>
<release id="13"><artists><artist><id>4</id><name>Hans (2)</name></artist></artists><title>Lied</title><tracklist><track><position>1</position><title>Lied</title></track></tracklist></release>
</releases>"#;

    let (_, network) = build(artists, releases);

    let artist = network.artist(1).unwrap();
    assert_eq!((artist.id, artist.name), (2, "Joey Negro"));
    for name in ["Joey Negro", "Jakatta", "Akabu", "J. Negro", "Jakata"] {
        let found: Vec<_> = network
            .find_artists(name)
            .iter()
            .map(|artist| (artist.id, artist.name))
            .collect();
        assert_eq!(found, [(2, "Joey Negro")], "{name}");
    }
    let found = network.find_artists("Hansi");
    assert_eq!((found[0].id, found[0].name), (4, "Hans"));
}

#[test]
fn a_member_listed_on_both_sides_is_connected_once() {
    let artists = r#"<artists>
<artist><id>1</id><name>Krist Novoselic</name><groups><name id="2">Nirvana</name></groups></artist>
<artist><id>2</id><name>Nirvana</name><members><name id="1">Krist Novoselic</name><name id="3">Not In The Dump</name></members></artist>
</artists>"#;

    let (summary, network, dumps) = build_in(artists, NO_RELEASES);

    let member = network.connection(1, 2).unwrap();
    assert_eq!(member.kind, Kind::Member);
    assert_eq!(member.weight, 1);
    assert_eq!(dumps.proof(1, 2).title, "Nirvana");
    assert!(network.artist(3).is_none(), "missing from the artists dump");
    assert_eq!(summary.connections, 1);
}

#[test]
fn a_member_listed_only_on_their_own_side_has_the_group_as_proof() {
    // Discogs sometimes lists the group only with the person.
    let artists = r#"<artists>
<artist><id>1</id><name>Dave Grohl</name><groups><name id="2">Scream (3)</name></groups></artist>
<artist><id>2</id><name>Scream (3)</name></artist>
</artists>"#;

    let (_, network, dumps) = build_in(artists, NO_RELEASES);

    let member = network.connection(1, 2).unwrap();
    assert_eq!(member.kind, Kind::Member);
    assert_eq!(dumps.proof(1, 2).title, "Scream");
}

#[test]
fn a_member_who_made_a_track_with_their_group_has_that_track_as_proof() {
    let artists = r#"<artists>
<artist><id>1</id><name>Dave Grohl</name><groups><name id="2">Foo Fighters</name></groups></artist>
<artist><id>2</id><name>Foo Fighters</name><members><name id="1">Dave Grohl</name></members></artist>
</artists>"#;
    let releases = r#"<releases>
<release id="100"><artists><artist><id>2</id><name>Foo Fighters</name></artist></artists><title>Live</title>
<tracklist><track><position>1</position><title>Everlong</title><extraartists>
<artist><id>1</id><name>Dave Grohl</name><role>Featuring</role></artist>
</extraartists></track></tracklist></release>
</releases>"#;

    let (_, network, dumps) = build_in(artists, releases);

    let member = network.connection(1, 2).unwrap();
    assert_eq!(member.kind, Kind::Member, "still a member");
    assert_eq!(member.weight, 2, "being in the group and the track");
    let proof = dumps.proof(1, 2);
    assert_eq!(proof.kind, Kind::Member);
    assert_eq!(proof.title, "Everlong");
    assert_eq!(proof.others, 0);
}
