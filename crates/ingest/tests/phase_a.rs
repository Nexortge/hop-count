//! Phase A as a whole: gzipped dumps with their checksum file in, the
//! intermediate file, the role count and progress out.

mod common;

use common::Dumps;
use ingest::{Progress, Stage};

const ARTISTS: &str = r#"<artists>
<artist><id>1</id><name>Main Artist</name></artist>
<artist><id>2</id><name>Guest</name></artist>
<artist><id>3</id><name>Producer</name></artist>
</artists>"#;

const MASTERS: &str = r#"<masters>
<master id="10"><main_release>100</main_release><title>Album</title><year>2001</year></master>
</masters>"#;

/// One release with a role list at release level ("Written-By, Producer")
/// and on the tracks, including a role with an addition in brackets.
const RELEASES: &str = r#"<releases>
<release id="100"><artists><artist><id>1</id><name>Main Artist</name></artist></artists><title>Album</title>
<extraartists>
<artist><id>3</id><name>Producer</name><role>Written-By, Producer</role></artist>
<artist><id>3</id><name>Producer</name><role>Producer</role><tracks>A1</tracks></artist>
</extraartists>
<formats><format name="CD" qty="1" text=""><descriptions><description>Album</description></descriptions></format></formats>
<genres><genre>Hip Hop</genre></genres><released>2001-05-00</released><master_id is_main_release="true">10</master_id>
<tracklist>
<track><position>A1</position><title>One</title><extraartists>
<artist><id>2</id><name>Guest</name><role>Vocals [Featuring, Uncredited]</role></artist>
<artist><id>2</id><name>Guest</name><role>Featuring</role></artist>
</extraartists></track>
<track><position>A2</position><title>Two</title><extraartists>
<artist><id>2</id><name>Guest</name><role>Featuring</role></artist>
</extraartists></track>
</tracklist></release>
</releases>"#;

#[test]
fn reads_all_three_dumps_into_the_intermediate_file() {
    let dumps = Dumps::new(ARTISTS, MASTERS, RELEASES);

    let summary = dumps.read().unwrap();

    assert_eq!(
        (summary.artists, summary.masters, summary.releases),
        (3, 1, 1)
    );
    let raw = dumps.build_dir().join("raw.bin");
    assert_eq!(summary.raw_bytes, std::fs::metadata(raw).unwrap().len());
}

#[test]
fn a_wrong_checksum_stops_phase_a_before_reading() {
    let dumps = Dumps::without_checksums(ARTISTS, MASTERS, RELEASES);
    dumps.write_checksums(|kind| (kind == "releases").then(|| "ab".repeat(32)));

    let error = dumps.read().unwrap_err();

    let message = format!("{error:#}");
    assert!(message.contains("checksum"), "{message}");
    assert!(
        message.contains("discogs_20261201_releases.xml.gz"),
        "{message}"
    );
    assert!(!dumps.build_dir().join("raw.bin").exists());
}

#[test]
fn a_missing_checksum_file_stops_phase_a() {
    let dumps = Dumps::without_checksums(ARTISTS, MASTERS, RELEASES);

    let error = dumps.read().unwrap_err();

    let message = format!("{error:#}");
    assert!(
        message.contains("discogs_20261201_CHECKSUM.txt"),
        "{message}"
    );
}

#[test]
fn counts_each_role_separately_for_track_and_release_level() {
    let dumps = Dumps::new(ARTISTS, MASTERS, RELEASES);

    dumps.read().unwrap();

    assert_eq!(
        roles(&dumps, "roles-release.tsv"),
        rows(&[("Producer", 2), ("Written-By", 1)])
    );
    assert_eq!(
        roles(&dumps, "roles-track.tsv"),
        rows(&[("Featuring", 2), ("Vocals [Featuring, Uncredited]", 1)])
    );
}

fn rows(rows: &[(&str, u64)]) -> Vec<(String, u64)> {
    rows.iter()
        .map(|&(role, count)| (role.to_owned(), count))
        .collect()
}

/// The rows of a role count file, after the header: (role, count).
fn roles(dumps: &Dumps, file: &str) -> Vec<(String, u64)> {
    let text = std::fs::read_to_string(dumps.build_dir().join(file)).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("count\trole"));
    lines
        .map(|line| {
            let (count, role) = line.split_once('\t').unwrap();
            (role.to_owned(), count.parse().unwrap())
        })
        .collect()
}

#[test]
fn reports_progress_through_checksums_and_all_three_dumps() {
    let dumps = Dumps::new(ARTISTS, MASTERS, RELEASES);
    let mut seen: Vec<Progress> = Vec::new();

    ingest::read(&dumps.dumps_dir(), &dumps.build_dir(), |progress| {
        seen.push(progress)
    })
    .unwrap();

    for stage in [
        Stage::Checksum,
        Stage::Artists,
        Stage::Masters,
        Stage::Releases,
    ] {
        let last = seen
            .iter()
            .rfind(|progress| progress.stage == stage)
            .unwrap_or_else(|| panic!("no progress for {stage:?}"));
        assert!(last.total_bytes > 0, "{stage:?}");
        assert_eq!(last.done_bytes, last.total_bytes, "{stage:?} not finished");
    }
    let releases = seen
        .iter()
        .rfind(|progress| progress.stage == Stage::Releases)
        .unwrap();
    assert_eq!(releases.records, 1);
}
