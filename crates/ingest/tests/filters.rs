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
    let (summary, dumps) = build_in(artists, releases);
    let network = Network::load(&dumps.build_dir().join(graph::NETWORK_FILE)).unwrap();
    (summary, network)
}

/// Runs phase A and B, and keeps the folder with the build directory.
fn build_in(artists: &str, releases: &str) -> (ingest::BuildSummary, Dumps) {
    let dumps = Dumps::new(artists, MASTERS, releases);
    dumps.read().unwrap();
    let role_table = dumps.build_dir().join("test-role-table.txt");
    std::fs::write(&role_table, ROLE_TABLE).unwrap();
    let summary = ingest::build(&dumps.build_dir(), &role_table).unwrap();
    (summary, dumps)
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
fn a_placeholder_artist_is_connected_with_nobody() {
    // Discogs credits Unknown Artist (355), No Artist (118760) and
    // Traditional (151641) like artists. The real artists next to them are
    // still connected with each other.
    let artists = r#"<artists>
<artist><id>151641</id><name>Traditional</name></artist>
<artist><id>1</id><name>Singer</name></artist>
<artist><id>2</id><name>Guest</name></artist>
<artist><id>3</id><name>Producer</name></artist>
</artists>"#;
    let releases = r#"<releases>
<release id="100"><artists><artist><id>355</id><name>Unknown Artist</name></artist></artists><title>White Label</title>
<tracklist><track><position>1</position><title>Untitled</title>
<extraartists><artist><id>2</id><name>Guest</name><role>Featuring</role></artist></extraartists></track>
</tracklist></release>
<release id="101"><artists><artist><id>151641</id><name>Traditional</name><join>,</join></artist><artist><id>1</id><name>Singer</name></artist></artists><title>Folk Songs</title>
<extraartists><artist><id>3</id><name>Producer</name><role>Producer</role></artist>
<artist><id>118760</id><name>No Artist</name><role>Featuring</role></artist></extraartists>
<tracklist><track><position>1</position><title>Scarborough Fair</title></track></tracklist></release>
</releases>"#;

    let (_, network) = build(artists, releases);

    assert!(network.connection(355, 2).is_none());
    assert!(network.connection(151641, 1).is_none());
    assert!(network.connection(151641, 3).is_none());
    assert!(network.connection(118760, 1).is_none());
    assert!(network.connection(1, 3).is_some(), "the real artists");
}

#[test]
fn various_and_guests_on_a_track_are_placeholders_too() {
    // On a release by a real artist, Discogs sometimes credits Various (194)
    // as the artist of a track, or Guests (604461) for unnamed guests. Both
    // would become hubs that connect everyone.
    let artists = r#"<artists>
<artist><id>194</id><name>Various</name></artist>
<artist><id>604461</id><name>Guests</name></artist>
<artist><id>1</id><name>Singer</name></artist>
<artist><id>2</id><name>Rapper</name></artist>
</artists>"#;
    let releases = r#"<releases>
<release id="100"><artists><artist><id>1</id><name>Singer</name></artist></artists><title>Live</title>
<tracklist>
<track><position>1</position><title>Medley</title><artists><artist><id>194</id><name>Various</name></artist></artists></track>
<track><position>2</position><title>Jam</title><extraartists><artist><id>604461</id><name>Guests</name><role>Featuring</role></artist></extraartists></track>
</tracklist></release>
<release id="101"><artists><artist><id>2</id><name>Rapper</name></artist></artists><title>Mixtape</title>
<tracklist><track><position>1</position><title>Medley</title><artists><artist><id>194</id><name>Various</name></artist></artists></track>
<track><position>2</position><title>Cypher</title><extraartists><artist><id>604461</id><name>Guests</name><role>Featuring</role></artist></extraartists></track>
</tracklist></release>
</releases>"#;

    let (_, network) = build(artists, releases);

    assert!(network.artist(194).is_none());
    assert!(network.artist(604461).is_none());
    assert!(network.search(1, 2).unwrap().path.is_none());
}

#[test]
fn a_placeholder_artist_cannot_be_found() {
    // Nobody worked with Traditional, so finding them leads nowhere.
    let artists = r#"<artists>
<artist><id>151641</id><name>Traditional</name><namevariations><name>Trad.</name></namevariations></artist>
<artist><id>1</id><name>Singer</name></artist>
</artists>"#;
    let releases = r#"<releases>
<release id="101"><artists><artist><id>151641</id><name>Traditional</name><join>,</join></artist><artist><id>1</id><name>Singer</name></artist></artists><title>Folk Songs</title>
<tracklist><track><position>1</position><title>Scarborough Fair</title></track></tracklist></release>
</releases>"#;

    let (_, network) = build(artists, releases);

    assert!(network.find_artists("Traditional").is_empty());
    assert!(network.artist(151641).is_none());
    assert_eq!(network.find_artists("Singer").len(), 1);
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

/// A classical release of Mozart's music played by an orchestra and
/// conducted by Karl Böhm, all three main artists, with `extra` as extra
/// artists of the release.
fn classical_release(id: u32, genre: &str, extra: &str) -> String {
    format!(
        r#"<release id="{id}"><artists>
<artist><id>1</id><name>Wolfgang Amadeus Mozart</name><join>,</join></artist>
<artist><id>2</id><name>Wiener Philharmoniker</name><join>,</join></artist>
<artist><id>3</id><name>Karl Böhm</name></artist></artists>
<title>Release {id}</title>
<extraartists>{extra}</extraartists>
<genres><genre>{genre}</genre></genres>
<tracklist><track><position>1</position><title>Allegro</title></track></tracklist></release>
"#
    )
}

/// Many classical releases on which Mozart is credited "Composed By" and
/// plays nothing, a lone release by a pianist on which the conductor
/// composed a cadenza, and then `last`.
fn after_many_classical_releases(last: &str) -> String {
    let mut releases = String::from("<releases>\n");
    let mozart = r#"<artist><id>1</id><name>Wolfgang Amadeus Mozart</name><role>Composed By</role></artist>"#;
    for id in 100..130 {
        // On other releases than the one under test: only the composer as
        // main artist, so these make no connections themselves.
        releases.push_str(&format!(
            r#"<release id="{id}"><artists><artist><id>1</id><name>Wolfgang Amadeus Mozart</name></artist></artists>
<title>Release {id}</title><extraartists>{mozart}</extraartists>
<genres><genre>Classical</genre></genres>
<tracklist><track><position>1</position><title>Andante</title></track></tracklist></release>
"#
        ));
    }
    releases.push_str(
        r#"<release id="200"><artists><artist><id>4</id><name>Pianist</name></artist></artists>
<title>Concerto</title>
<extraartists><artist><id>3</id><name>Karl Böhm</name><role>Composed By [Cadenza]</role></artist></extraartists>
<genres><genre>Classical</genre></genres>
<tracklist><track><position>1</position><title>Cadenza</title></track></tracklist></release>
"#,
    );
    releases.push_str(last);
    releases.push_str("</releases>");
    releases
}

const CLASSICAL_ARTISTS: &str = r#"<artists>
<artist><id>1</id><name>Wolfgang Amadeus Mozart</name></artist>
<artist><id>2</id><name>Wiener Philharmoniker</name></artist>
<artist><id>3</id><name>Karl Böhm</name></artist>
<artist><id>4</id><name>Pianist</name></artist>
</artists>"#;

#[test]
fn a_composer_is_left_out_of_a_classical_release_without_a_composed_by_credit_there() {
    // Like r2830250: Mozart next to the orchestra, with no "Composed By" on
    // this release, but on many other classical releases.
    let last = classical_release(300, "Classical", "");

    let (summary, network) = build(CLASSICAL_ARTISTS, &after_many_classical_releases(&last));

    assert!(
        network.connection(1, 2).is_none(),
        "Mozart and the orchestra"
    );
    assert!(
        network.connection(1, 3).is_none(),
        "Mozart and the conductor"
    );
    assert_eq!(summary.classical_composers, 1, "Mozart, not Böhm");
}

#[test]
fn a_conductor_who_composed_one_cadenza_stays_connected() {
    // Karl Böhm is credited "Composed By" once; on this release he is a
    // main artist with no role, like the orchestra.
    let last = classical_release(300, "Classical", "");

    let (_, network) = build(CLASSICAL_ARTISTS, &after_many_classical_releases(&last));

    assert!(network.connection(2, 3).is_some());
}

#[test]
fn a_composer_who_conducts_a_classical_release_stays_connected() {
    let last = classical_release(
        300,
        "Classical",
        r#"<artist><id>1</id><name>Wolfgang Amadeus Mozart</name><role>Conductor</role></artist>"#,
    );

    let (_, network) = build(CLASSICAL_ARTISTS, &after_many_classical_releases(&last));

    assert!(network.connection(1, 2).is_some());
}

#[test]
fn outside_classical_a_known_composer_keeps_their_connections() {
    let last = classical_release(300, "Jazz", "");

    let (_, network) = build(CLASSICAL_ARTISTS, &after_many_classical_releases(&last));

    assert!(network.connection(1, 2).is_some());
}

#[test]
fn the_overview_of_classical_composers_counts_their_releases() {
    let last = classical_release(300, "Classical", "");
    let (_, dumps) = build_in(CLASSICAL_ARTISTS, &after_many_classical_releases(&last));

    let overview =
        std::fs::read_to_string(dumps.build_dir().join(ingest::CLASSICAL_COMPOSERS_FILE)).unwrap();

    let lines: Vec<_> = overview.lines().collect();
    assert_eq!(
        lines,
        [
            "composed\tperformed\tid\tname",
            "30\t0\t1\tWolfgang Amadeus Mozart",
            "1\t0\t3\tKarl Böhm"
        ]
    );
}

#[test]
fn a_conductor_who_composed_often_but_conducted_more_stays_connected() {
    // Like Leonard Bernstein: "Composed By" on many classical releases, but
    // "Conductor" on more. Only the last release has him with the
    // orchestra, as a main artist with no role.
    let alone = |id: u32, role: &str| {
        format!(
            r#"<release id="{id}"><artists><artist><id>3</id><name>Karl Böhm</name></artist></artists>
<title>Release {id}</title>
<extraartists><artist><id>3</id><name>Karl Böhm</name><role>{role}</role></artist></extraartists>
<genres><genre>Classical</genre></genres>
<tracklist><track><position>1</position><title>Track</title></track></tracklist></release>
"#
        )
    };
    let mut releases = String::from("<releases>\n");
    for id in 100..130 {
        releases.push_str(&alone(id, "Composed By"));
    }
    for id in 200..240 {
        releases.push_str(&alone(id, "Conductor"));
    }
    releases.push_str(&classical_release(300, "Classical", ""));
    releases.push_str("</releases>");

    let (summary, network) = build(CLASSICAL_ARTISTS, &releases);

    assert_eq!(summary.classical_composers, 0);
    assert!(network.connection(2, 3).is_some());
}

#[test]
fn releases_without_a_master_are_not_versions_of_one_track() {
    // Discogs gives a release without a master the master id 0. Two such
    // singles with a track of the same title are two different tracks.
    let artists = r#"<artists>
<artist><id>1</id><name>Host</name></artist>
<artist><id>2</id><name>Guest</name></artist>
</artists>"#;
    let single = |id: u32| {
        format!(
            r#"<release id="{id}"><artists><artist><id>1</id><name>Host</name></artist></artists><title>Single {id}</title>
<master_id is_main_release="false">0</master_id>
<tracklist><track><position>A</position><title>Intro</title>
<extraartists><artist><id>2</id><name>Guest</name><role>Featuring</role></artist></extraartists></track></tracklist></release>"#
        )
    };
    let releases = format!("<releases>{}{}</releases>", single(100), single(101));

    let (_, network) = build(artists, &releases);

    assert_eq!(network.connection(1, 2).unwrap().weight, 2);
}
