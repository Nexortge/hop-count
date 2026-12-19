//! Phase B filters and counting: which releases make no connections, the
//! classical composer rule, and the weight of a connection.

mod common;

use common::Dumps;
use graph::Network;

const MASTERS: &str = "<masters></masters>";

const ROLE_TABLE: &str = "
[roles]
feature     featuring
production  producer
discard     composed by
performing  piano
performing  conductor
";

/// Runs phase A and B on the given artists and releases.
fn build(artists: &str, releases: &str) -> (ingest::BuildSummary, Network) {
    let dumps = Dumps::new(artists, MASTERS, releases);
    dumps.read().unwrap();
    let role_table = dumps.build_dir().join("test-role-table.txt");
    std::fs::write(&role_table, ROLE_TABLE).unwrap();
    let summary = ingest::build(&dumps.build_dir(), &role_table).unwrap();
    let network = Network::load(&dumps.build_dir().join(graph::NETWORK_FILE)).unwrap();
    (summary, network)
}

#[test]
fn a_various_artists_compilation_makes_no_connections() {
    // Discogs' Various Artists is artist 194. On a compilation the tracks
    // have their own artists, here a host with a guest.
    let artists = r#"<artists>
<artist><id>194</id><name>Various</name></artist>
<artist><id>1</id><name>Host</name></artist>
<artist><id>2</id><name>Guest</name></artist>
</artists>"#;
    let releases = r#"<releases>
<release id="100"><artists><artist><id>194</id><name>Various</name></artist></artists><title>Now That's What I Call Music</title>
<tracklist>
<track><position>1</position><title>Hit</title>
<artists><artist><id>1</id><name>Host</name></artist></artists>
<extraartists><artist><id>2</id><name>Guest</name><role>Featuring</role></artist></extraartists></track>
</tracklist></release>
</releases>"#;

    let (summary, network) = build(artists, releases);

    assert!(network.connection(1, 2).is_none());
    assert!(network.connection(194, 1).is_none());
    assert_eq!(summary.releases_left_out, 1);
}

#[test]
fn an_unofficial_release_makes_no_connections() {
    let artists = r#"<artists>
<artist><id>1</id><name>Host</name></artist>
<artist><id>2</id><name>Guest</name></artist>
</artists>"#;
    let releases = r#"<releases>
<release id="100"><artists><artist><id>1</id><name>Host</name><join>Feat.</join></artist><artist><id>2</id><name>Guest</name></artist></artists><title>The Perfect Leak Songs</title>
<formats><format name="CD" qty="1" text=""><descriptions><description>Album</description><description>Unofficial Release</description></descriptions></format></formats>
<tracklist><track><position>1</position><title>Leaked</title></track></tracklist></release>
</releases>"#;

    let (summary, network) = build(artists, releases);

    assert!(network.connection(1, 2).is_none());
    assert_eq!(summary.releases_left_out, 1);
}

#[test]
fn the_weight_counts_different_songs_and_pressings_of_one_song_once() {
    let artists = r#"<artists>
<artist><id>1</id><name>Host</name></artist>
<artist><id>2</id><name>Guest</name></artist>
</artists>"#;
    // Ten pressings of the single (master 500), one of them with the title
    // in other capitals, and a later album with another song by the two.
    let pressing = |id: u32, title: &str| {
        format!(
            r#"<release id="{id}"><artists><artist><id>1</id><name>Host</name></artist></artists><title>Hit</title>
<master_id is_main_release="false">500</master_id>
<tracklist><track><position>A</position><title>{title}</title>
<extraartists><artist><id>2</id><name>Guest</name><role>Featuring</role></artist></extraartists></track></tracklist></release>"#
        )
    };
    let mut releases = String::from("<releases>\n");
    for id in 100..109 {
        releases.push_str(&pressing(id, "Hit Song"));
    }
    releases.push_str(&pressing(109, "HIT  song"));
    releases.push_str(
        r#"<release id="200"><artists><artist><id>1</id><name>Host</name></artist></artists><title>Album</title>
<tracklist><track><position>1</position><title>Hit Song</title></track>
<track><position>2</position><title>Deep Cut</title>
<extraartists><artist><id>2</id><name>Guest</name><role>Featuring</role></artist></extraartists></track></tracklist></release>
</releases>"#,
    );

    let (_, network) = build(artists, &releases);

    assert_eq!(network.connection(1, 2).unwrap().weight, 2);
}

/// Mozart, an orchestra and its conductor as main artists, like Discogs
/// credits classical releases, with Mozart also credited "Composed By".
fn mozart_release(genre: &str) -> String {
    format!(
        r#"<releases>
<release id="100"><artists>
<artist><id>1</id><name>Wolfgang Amadeus Mozart</name><join>,</join></artist>
<artist><id>2</id><name>Wiener Philharmoniker</name><join>,</join></artist>
<artist><id>3</id><name>Karl Böhm</name></artist></artists>
<title>Symphonie Nr. 41</title>
<extraartists>
<artist><id>1</id><name>Wolfgang Amadeus Mozart</name><role>Composed By</role></artist>
<artist><id>3</id><name>Karl Böhm</name><role>Conductor</role></artist>
</extraartists>
<genres><genre>{genre}</genre></genres>
<tracklist><track><position>1</position><title>Allegro Vivace</title></track></tracklist></release>
</releases>"#
    )
}

const MOZART_ARTISTS: &str = r#"<artists>
<artist><id>1</id><name>Wolfgang Amadeus Mozart</name></artist>
<artist><id>2</id><name>Wiener Philharmoniker</name></artist>
<artist><id>3</id><name>Karl Böhm</name></artist>
</artists>"#;

#[test]
fn a_composer_who_only_composed_a_classical_release_is_not_connected() {
    let (summary, network) = build(MOZART_ARTISTS, &mozart_release("Classical"));

    assert!(
        network.connection(1, 2).is_none(),
        "Mozart and the orchestra"
    );
    assert!(
        network.connection(1, 3).is_none(),
        "Mozart and the conductor"
    );
    assert!(
        network.connection(2, 3).is_some(),
        "the orchestra and the conductor"
    );
    assert_eq!(summary.composers_left_out, 1);
}

#[test]
fn a_composer_who_performs_on_a_classical_release_stays_connected() {
    // Steve Reich – Steve Reich And Musicians – Drumming: Reich composed
    // it and plays in the ensemble.
    let artists = r#"<artists>
<artist><id>1</id><name>Steve Reich</name></artist>
<artist><id>2</id><name>Steve Reich And Musicians</name></artist>
</artists>"#;
    let releases = r#"<releases>
<release id="100"><artists>
<artist><id>1</id><name>Steve Reich</name><join>,</join></artist>
<artist><id>2</id><name>Steve Reich And Musicians</name></artist></artists>
<title>Drumming</title>
<extraartists><artist><id>1</id><name>Steve Reich</name><role>Composed By, Piano</role></artist></extraartists>
<genres><genre>Classical</genre></genres>
<tracklist><track><position>1</position><title>Part I</title></track></tracklist></release>
</releases>"#;

    let (_, network) = build(artists, releases);

    assert!(network.connection(1, 2).is_some());
}

#[test]
fn outside_classical_a_composer_who_is_a_main_artist_keeps_their_connections() {
    // A rock album: the singer wrote the songs, credited "Composed By", and
    // has no other role; a guest sings on one track.
    let artists = r#"<artists>
<artist><id>1</id><name>Singer</name></artist>
<artist><id>2</id><name>Guest</name></artist>
</artists>"#;
    let releases = r#"<releases>
<release id="100"><artists><artist><id>1</id><name>Singer</name></artist></artists>
<title>Rock Album</title>
<extraartists><artist><id>1</id><name>Singer</name><role>Composed By</role></artist></extraartists>
<genres><genre>Rock</genre></genres>
<tracklist><track><position>1</position><title>Anthem</title>
<extraartists><artist><id>2</id><name>Guest</name><role>Featuring</role></artist></extraartists></track></tracklist></release>
</releases>"#;

    let (summary, network) = build(artists, releases);

    assert!(network.connection(1, 2).is_some());
    assert_eq!(summary.composers_left_out, 0);
}

#[test]
fn releases_that_are_left_out_do_not_count_for_the_name_shown() {
    // Two aliases of one person: Seba on one official release, the other
    // name on two bootlegs. The name shown is the one with the most
    // releases that count.
    let artists = r#"<artists>
<artist><id>1</id><name>Seba</name><realname>Sebastian Ahrenberg</realname><aliases><name id="2">Sebastian Ahrenberg (2)</name></aliases></artist>
<artist><id>2</id><name>Sebastian Ahrenberg (2)</name><aliases><name id="1">Seba</name></aliases></artist>
</artists>"#;
    let release = |id: u32, artist: u32, description: &str| {
        format!(
            r#"<release id="{id}"><artists><artist><id>{artist}</id><name>x</name></artist></artists><title>Release {id}</title>
<formats><format name="CD" qty="1" text=""><descriptions><description>{description}</description></descriptions></format></formats>
<tracklist><track><position>1</position><title>Track</title></track></tracklist></release>"#
        )
    };
    let releases = format!(
        "<releases>\n{}{}{}</releases>",
        release(100, 1, "Album"),
        release(101, 2, "Unofficial Release"),
        release(102, 2, "Unofficial Release"),
    );

    let (_, network) = build(artists, &releases);

    assert_eq!(network.artist(2).unwrap().name, "Seba");
}
