//! Phase B as a whole: the intermediate file and the role table in, the
//! network and the overviews out.

mod common;

use common::Dumps;
use graph::{Kind, Network};

const ARTISTS: &str = r#"<artists>
<artist><id>1</id><name>Host</name></artist>
<artist><id>2</id><name>Guest A</name></artist>
<artist><id>3</id><name>Guest B</name></artist>
<artist><id>4</id><name>Guest C</name></artist>
</artists>"#;

const MASTERS: &str = "<masters></masters>";

/// Track 1: Host with three guests (four artists). Track 2: Host with
/// Guest A only.
const RELEASES: &str = r#"<releases>
<release id="100"><artists><artist><id>1</id><name>Host</name></artist></artists><title>Album</title>
<released>2001</released>
<tracklist>
<track><position>1</position><title>Crowded</title><extraartists>
<artist><id>2</id><name>Guest A</name><role>Featuring</role></artist>
<artist><id>3</id><name>Guest B</name><role>Featuring</role></artist>
<artist><id>4</id><name>Guest C</name><role>Guest Vocals</role></artist>
</extraartists></track>
</tracklist></release>
</releases>"#;

const ROLE_TABLE: &str = "
[roles]
feature  featuring
";

fn build(dumps: &Dumps, role_table: &str) -> (ingest::BuildSummary, Network) {
    let path = dumps.build_dir().join("test-role-table.txt");
    std::fs::write(&path, role_table).unwrap();
    let summary = ingest::build(&dumps.build_dir(), &path).unwrap();
    let network = Network::load(&dumps.build_dir().join(graph::NETWORK_FILE)).unwrap();
    (summary, network)
}

#[test]
fn guests_on_a_track_with_more_than_three_artists_are_connected_with_a_flag() {
    let dumps = Dumps::new(ARTISTS, MASTERS, RELEASES);
    dumps.read().unwrap();
    let role_table = "
[roles]
feature  featuring
feature  guest vocals
";

    let (summary, network) = build(&dumps, role_table);

    let to_host = network.connection(1, 2).unwrap();
    assert!(!to_host.large_tracks_only);
    let between_guests = network.connection(2, 3).unwrap();
    assert_eq!(between_guests.kind, Kind::Feature);
    assert!(between_guests.large_tracks_only);
    let path = network.search(2, 3).unwrap().path.unwrap();
    assert_eq!(path.artists.len(), 3, "via Host");
    assert_eq!(summary.connections, 3, "Host with each guest");
    assert_eq!(
        summary.large_track_connections, 3,
        "the guests among each other"
    );
}

#[test]
fn after_editing_the_role_table_phase_b_builds_again_without_reading_the_dumps() {
    let dumps = Dumps::new(ARTISTS, MASTERS, RELEASES);
    dumps.read().unwrap();
    let (_, before) = build(&dumps, ROLE_TABLE);
    assert!(
        before.connection(1, 4).is_none(),
        "Guest Vocals is not in the table"
    );

    // The dumps are gone: only the intermediate file is left.
    std::fs::remove_dir_all(dumps.dumps_dir()).unwrap();
    let (summary, after) = build(&dumps, &format!("{ROLE_TABLE}feature  guest vocals\n"));

    assert_eq!(after.connection(1, 4).unwrap().kind, Kind::Feature);
    assert_eq!(summary.unclassified_roles, 0);
}

#[test]
fn a_producer_on_a_track_and_on_the_release_counts_once() {
    let releases = r#"<releases>
<release id="100"><artists><artist><id>1</id><name>Host</name></artist></artists><title>Album</title>
<extraartists><artist><id>2</id><name>Guest A</name><role>Producer</role></artist></extraartists>
<tracklist>
<track><position>1</position><title>Produced</title><extraartists>
<artist><id>2</id><name>Guest A</name><role>Producer</role></artist>
</extraartists></track>
</tracklist></release>
</releases>"#;
    let dumps = Dumps::new(ARTISTS, MASTERS, releases);
    dumps.read().unwrap();

    let (_, network) = build(&dumps, "[roles]\nproduction  producer\n");

    let connection = network.connection(1, 2).unwrap();
    assert_eq!(connection.kind, Kind::Production);
    assert_eq!(connection.weight, 1);
    assert_eq!(dumps.proof(1, 2).title, "Produced");
}

#[test]
fn the_role_table_in_the_repo_is_valid() {
    let dumps = Dumps::new(ARTISTS, MASTERS, RELEASES);
    dumps.read().unwrap();
    let role_table = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../role-table.txt");

    let summary = ingest::build(&dumps.build_dir(), &role_table).unwrap();

    assert_eq!(summary.connections, 3, "Host with each guest");
}

#[test]
fn a_mistake_in_the_role_table_names_the_line() {
    let dumps = Dumps::new(ARTISTS, MASTERS, RELEASES);
    dumps.read().unwrap();
    let path = dumps.build_dir().join("test-role-table.txt");

    for (table, expected) in [
        (
            "[roles]\nfeature  featuring\nfeatuer  guest\n",
            "line 3: unknown kind \"featuer\"",
        ),
        (
            "[joins]\nguest  feat\nmain  Feat.\n",
            "line 3: this name is already on line 2",
        ),
        (
            "feature  featuring\n",
            "line 1: \"feature  featuring\" comes before [roles] or [joins]",
        ),
    ] {
        std::fs::write(&path, table).unwrap();

        let error = ingest::build(&dumps.build_dir(), &path).unwrap_err();

        let message = format!("{error:#}");
        assert!(message.contains(expected), "{message}");
        assert!(message.contains("test-role-table.txt"), "{message}");
    }
}

#[test]
fn the_proof_track_is_stored_with_master_and_release_for_the_cover() {
    let releases = r#"<releases>
<release id="100"><artists><artist><id>1</id><name>Host</name></artist></artists><title>Single</title>
<released>2001-06-01</released><master_id is_main_release="true">500</master_id>
<tracklist><track><position>A</position><title>Hit</title><extraartists>
<artist><id>2</id><name>Guest A</name><role>Featuring</role></artist>
</extraartists></track></tracklist></release>
</releases>"#;
    let dumps = Dumps::new(ARTISTS, MASTERS, releases);
    dumps.read().unwrap();

    build(&dumps, ROLE_TABLE);

    // Asked the other way round, the proof is the same.
    assert_eq!(
        dumps.proof(2, 1),
        graph::Proof {
            from: 2,
            to: 1,
            kind: Kind::Feature,
            title: "Hit".to_owned(),
            credits: vec![
                graph::CreditLine {
                    role: None,
                    names: vec!["Host".to_owned()],
                },
                graph::CreditLine {
                    role: Some("Featuring".to_owned()),
                    names: vec!["Guest A".to_owned()],
                },
            ],
            album: Some("Single".to_owned()),
            year: Some(2001),
            others: 0,
            from_as: None,
            to_as: None,
            master: Some(500),
            release: Some(100),
        }
    );
}

#[test]
fn a_track_is_better_proof_than_a_whole_album() {
    // Guest A produced the whole of a well-known album (two releases of
    // master 600) and one track of a lesser-known one.
    let album_producer = |id: u32| {
        format!(
            r#"<release id="{id}"><artists><artist><id>1</id><name>Host</name></artist></artists><title>Famous Album</title>
<extraartists><artist><id>2</id><name>Guest A</name><role>Producer</role></artist></extraartists>
<master_id is_main_release="false">600</master_id>
<tracklist><track><position>1</position><title>Opener</title></track></tracklist></release>"#
        )
    };
    let releases = format!(
        r#"<releases>{}{}
<release id="300"><artists><artist><id>1</id><name>Host</name></artist></artists><title>Obscure Album</title>
<tracklist><track><position>1</position><title>Produced Track</title><extraartists>
<artist><id>2</id><name>Guest A</name><role>Producer</role></artist>
</extraartists></track></tracklist></release>
</releases>"#,
        album_producer(200),
        album_producer(201),
    );
    let dumps = Dumps::new(ARTISTS, MASTERS, &releases);
    dumps.read().unwrap();

    build(&dumps, "[roles]\nproduction  producer\n");

    let proof = dumps.proof(1, 2);
    assert_eq!(proof.title, "Produced Track");
    assert_eq!(proof.others, 1, "the album counts as one track");
}

#[test]
fn the_summary_counts_the_connections_per_kind_and_the_memory_they_take() {
    let artists = r#"<artists>
<artist><id>1</id><name>Host</name><members><name id="5">Member</name></members></artist>
<artist><id>2</id><name>Guest A</name></artist>
<artist><id>3</id><name>Guest B</name></artist>
<artist><id>4</id><name>Producer</name></artist>
<artist><id>5</id><name>Member</name><groups><name id="1">Host</name></groups></artist>
</artists>"#;
    let releases = r#"<releases>
<release id="100"><artists><artist><id>1</id><name>Host</name></artist></artists><title>Album</title>
<tracklist>
<track><position>1</position><title>One</title><extraartists>
<artist><id>2</id><name>Guest A</name><role>Featuring</role></artist>
<artist><id>4</id><name>Producer</name><role>Producer</role></artist>
</extraartists></track>
<track><position>2</position><title>Two</title><extraartists>
<artist><id>3</id><name>Guest B</name><role>Featuring</role></artist>
</extraartists></track>
</tracklist></release>
</releases>"#;
    let dumps = Dumps::new(artists, MASTERS, releases);
    dumps.read().unwrap();

    let (summary, network) = build(
        &dumps,
        "[roles]\nfeature  featuring\nproduction  producer\n",
    );

    assert_eq!(summary.feature_connections, 2);
    assert_eq!(summary.production_connections, 1);
    assert_eq!(summary.member_connections, 1);
    assert_eq!(summary.memory, network.memory());
    assert!(summary.memory.connections > 0 && summary.memory.artists > 0);
}
