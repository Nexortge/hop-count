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
    assert_eq!(network.path(2, 3).unwrap().artists.len(), 3, "via Host");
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
    assert_eq!(connection.evidence.title, "Produced");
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
