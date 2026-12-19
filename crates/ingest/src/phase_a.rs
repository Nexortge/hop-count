//! Phase A, reading: check the dumps, stream them and write the raw data to
//! the intermediate file, plus the role count. No rules are applied here.

use std::cell::Cell;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::rc::Rc;

use anyhow::Context;
use flate2::read::MultiGzDecoder;

use crate::dumps::DumpSet;
use crate::progress::{CountingReader, Progress, Stage};
use crate::raw::{
    RAW_FILE, RawArtist, RawCredit, RawMaster, RawRecord, RawRelease, RawTrack, RawWriter,
};
use crate::roles::{RELEASE_ROLES_FILE, RoleCount, TRACK_ROLES_FILE};
use crate::xml::{Element, for_each_record};

/// Parts of a record we never need; skipping them saves time.
const SKIP: &[&str] = &[
    "images",
    "videos",
    "notes",
    "profile",
    "urls",
    "identifiers",
    "companies",
    "labels",
    "series",
    "data_quality",
];

/// Report progress at least every this many gzipped bytes.
const REPORT_EVERY: u64 = 8 << 20;

/// What phase A has read and written.
#[derive(Debug, Default, Clone, Copy)]
pub struct ReadSummary {
    pub artists: u64,
    pub masters: u64,
    pub releases: u64,
    /// Size of the intermediate file.
    pub raw_bytes: u64,
}

/// Checks the dumps, reads them and writes the intermediate file and the
/// role count to `build_dir`.
pub fn read_dumps(
    dumps: &DumpSet,
    build_dir: &Path,
    mut on_progress: impl FnMut(Progress),
) -> anyhow::Result<ReadSummary> {
    dumps.verify(&mut on_progress)?;

    let raw_path = build_dir.join(RAW_FILE);
    let mut out = RawWriter::create(&raw_path)?;
    let mut summary = ReadSummary::default();
    let mut track_roles = RoleCount::default();
    let mut release_roles = RoleCount::default();

    summary.artists = read_dump(
        &dumps.artists,
        Stage::Artists,
        "artist",
        &mut on_progress,
        |artist| {
            let Some(artist) = raw_artist(artist) else {
                return Ok(false);
            };
            out.write(&RawRecord::Artist(artist))?;
            Ok(true)
        },
    )?;

    summary.masters = read_dump(
        &dumps.masters,
        Stage::Masters,
        "master",
        &mut on_progress,
        |master| {
            let Some(master) = raw_master(master) else {
                return Ok(false);
            };
            out.write(&RawRecord::Master(master))?;
            Ok(true)
        },
    )?;

    summary.releases = read_dump(
        &dumps.releases,
        Stage::Releases,
        "release",
        &mut on_progress,
        |release| {
            let Some(release) = raw_release(release) else {
                return Ok(false);
            };
            for credit in &release.extra_artists {
                release_roles.add(&credit.role);
            }
            for track in &release.tracks {
                for credit in &track.extra_artists {
                    track_roles.add(&credit.role);
                }
            }
            out.write(&RawRecord::Release(release))?;
            Ok(true)
        },
    )?;

    out.finish()?;
    track_roles.write(&build_dir.join(TRACK_ROLES_FILE))?;
    release_roles.write(&build_dir.join(RELEASE_ROLES_FILE))?;
    summary.raw_bytes = std::fs::metadata(&raw_path)
        .with_context(|| format!("cannot read {}", raw_path.display()))?
        .len();
    Ok(summary)
}

/// Streams one gzipped dump and calls `on_record` for each `record` element;
/// `on_record` says whether it kept the record. Returns the number kept.
fn read_dump(
    path: &Path,
    stage: Stage,
    record: &str,
    on_progress: &mut impl FnMut(Progress),
    mut on_record: impl FnMut(&Element) -> anyhow::Result<bool>,
) -> anyhow::Result<u64> {
    let (input, done) = open_gz(path)?;
    let total_bytes = std::fs::metadata(path)?.len();
    let report = |done: &Rc<Cell<u64>>, records| Progress {
        stage,
        done_bytes: done.get(),
        total_bytes,
        records,
    };

    let mut records = 0;
    let mut reported_at = 0;
    on_progress(report(&done, 0));
    for_each_record(input, record, SKIP, |element| {
        if on_record(&element)? {
            records += 1;
        }
        if done.get() >= reported_at + REPORT_EVERY {
            reported_at = done.get();
            on_progress(report(&done, records));
        }
        Ok(())
    })
    .with_context(|| format!("while reading {}", path.display()))?;
    on_progress(report(&done, records));
    Ok(records)
}

/// Opens a gzipped dump as a stream of XML, plus a handle to the number of
/// gzipped bytes read so far.
fn open_gz(path: &Path) -> anyhow::Result<(impl BufRead, Rc<Cell<u64>>)> {
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let (file, done) = CountingReader::new(file);
    let input = BufReader::with_capacity(
        1 << 20,
        MultiGzDecoder::new(BufReader::with_capacity(1 << 20, file)),
    );
    Ok((input, done))
}

fn raw_artist(artist: &Element) -> Option<RawArtist> {
    Some(RawArtist {
        id: artist.child_text("id")?.parse().ok()?,
        name: artist.child_text("name")?.to_owned(),
        real_name: artist.child_text("realname").map(str::to_owned),
        name_variations: artist
            .list("namevariations", "name")
            .map(|name| name.text.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect(),
        aliases: ids(artist, "aliases"),
        members: ids(artist, "members"),
        groups: ids(artist, "groups"),
    })
}

/// The ids in a list such as `<aliases><name id="2470">…</name></aliases>`.
fn ids(artist: &Element, list: &str) -> Vec<u32> {
    artist
        .list(list, "name")
        .filter_map(|name| name.attr("id")?.parse().ok())
        .collect()
}

fn raw_master(master: &Element) -> Option<RawMaster> {
    Some(RawMaster {
        id: master.attr("id")?.parse().ok()?,
        main_release: master
            .child_text("main_release")
            .and_then(|id| id.parse().ok()),
        title: master.child_text("title").unwrap_or_default().to_owned(),
        year: master.child_text("year").and_then(parse_year),
    })
}

fn raw_release(release: &Element) -> Option<RawRelease> {
    Some(RawRelease {
        id: release.attr("id")?.parse().ok()?,
        // A release without a master has master id 0.
        master: release
            .child_text("master_id")
            .and_then(|id| id.parse().ok())
            .filter(|&master| master != 0),
        title: release.child_text("title").unwrap_or_default().to_owned(),
        year: release.child_text("released").and_then(parse_year),
        genres: texts(release, "genres", "genre"),
        styles: texts(release, "styles", "style"),
        format_names: release
            .list("formats", "format")
            .filter_map(|format| format.attr("name"))
            .map(str::to_owned)
            .collect(),
        format_descriptions: release
            .list("formats", "format")
            .flat_map(|format| format.list("descriptions", "description"))
            .map(|description| description.text.trim().to_owned())
            .collect(),
        artists: credits(release, "artists"),
        extra_artists: credits(release, "extraartists"),
        tracks: release
            .list("tracklist", "track")
            .map(|track| RawTrack {
                position: track.child_text("position").unwrap_or_default().to_owned(),
                title: track.child_text("title").unwrap_or_default().to_owned(),
                artists: credits(track, "artists"),
                extra_artists: credits(track, "extraartists"),
            })
            .collect(),
    })
}

/// The trimmed texts of a list such as `<genres><genre>…</genre></genres>`.
fn texts(parent: &Element, list: &str, item: &str) -> Vec<String> {
    parent
        .list(list, item)
        .map(|element| element.text.trim().to_owned())
        .collect()
}

/// The `<artist>` credits in the list `list` (`artists` or `extraartists`).
fn credits(parent: &Element, list: &str) -> Vec<RawCredit> {
    parent
        .list(list, "artist")
        .filter_map(|artist| {
            Some(RawCredit {
                artist: artist.child_text("id")?.parse().ok()?,
                name: artist.child_text("name").unwrap_or_default().to_owned(),
                anv: artist.child_text("anv").map(str::to_owned),
                role: artist.child_text("role").unwrap_or_default().to_owned(),
                join: artist.child_text("join").map(str::to_owned),
                tracks: artist.child_text("tracks").map(str::to_owned),
            })
        })
        .collect()
}

/// "2012-10-22", "1999-03-00" or "2012" → 2012.
fn parse_year(date: &str) -> Option<u16> {
    date.get(..4)?.parse().ok().filter(|&year| year > 0)
}
