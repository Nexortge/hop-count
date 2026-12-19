//! The survey: phase A, then a report on the intermediate file.

mod common;

use common::Dumps;

const ARTISTS: &str = r#"<artists>
<artist><id>1</id><name>Wolfgang Amadeus Mozart</name></artist>
<artist><id>2</id><name>Some Orchestra</name><members><name id="3">Conductor</name></members></artist>
<artist><id>3</id><name>Conductor</name><groups><name id="2">Some Orchestra</name></groups><aliases><name id="2">Some Orchestra</name></aliases></artist>
<artist><id>4</id><name>Rapper</name></artist>
<artist><id>5</id><name>Singer</name></artist>
</artists>"#;

const MASTERS: &str = "<masters></masters>";

const RELEASES: &str = r#"<releases>
<release id="1"><artists><artist><id>1</id><name>Wolfgang Amadeus Mozart</name><join>,</join></artist><artist><id>2</id><name>Some Orchestra</name></artist></artists>
<title>Symphonies</title>
<extraartists><artist><id>1</id><name>Wolfgang Amadeus Mozart</name><role>Composed By</role></artist></extraartists>
<genres><genre>Classical</genre></genres>
<tracklist><track><position>1</position><title>Symphony No. 40</title></track></tracklist></release>
<release id="2"><artists><artist><id>4</id><name>Rapper</name></artist></artists>
<title>Leaked Demos</title>
<extraartists><artist><id>5</id><name>Singer</name><role>Featuring</role></artist></extraartists>
<formats><format name="File" qty="1" text=""><descriptions><description>Unofficial Release</description></descriptions></format></formats>
<genres><genre>Hip Hop</genre></genres>
<tracklist><track><position>1</position><title>Intro</title></track></tracklist></release>
<release id="3"><artists><artist><id>4</id><name>Rapper</name><join>Feat.</join></artist><artist><id>5</id><name>Singer</name></artist></artists>
<title>Single</title><genres><genre>Hip Hop</genre></genres>
<tracklist><track><position>1</position><title>Hit</title><artists><artist><id>4</id><name>Rapper</name><join>Feat.</join></artist><artist><id>5</id><name>Singer</name></artist></artists></track></tracklist></release>
</releases>"#;

#[test]
fn answers_the_questions_on_features_composers_leaks_and_aliases() {
    let dumps = Dumps::new(ARTISTS, MASTERS, RELEASES);
    dumps.read().unwrap();

    let path = ingest::survey(&dumps.build_dir()).unwrap();

    let survey = std::fs::read_to_string(path).unwrap();
    for expected in [
        "5 artists, 0 masters, 3 releases",
        "| A composer is a main artist and only composed | 1 |",
        "| … of which only at release level | 1 |",
        "| Featured artists only as a track main artist after a feat join | 1 |",
        "Releases with \"leak\" in the title: 1, of which 1 marked Unofficial Release.",
        "| Alias links between a group and one of its members | 1 |",
    ] {
        assert!(
            survey.contains(expected),
            "missing {expected:?} in:\n{survey}"
        );
    }
}

#[test]
fn counts_every_base_role_in_lower_case() {
    let dumps = Dumps::new(ARTISTS, MASTERS, RELEASES);
    dumps.read().unwrap();

    ingest::survey(&dumps.build_dir()).unwrap();

    let base = std::fs::read_to_string(dumps.build_dir().join("roles-release-base.tsv")).unwrap();
    assert_eq!(base, "count\tbase role\n1\tcomposed by\n1\tfeaturing\n");
}
