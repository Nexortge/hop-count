//! Fase A, lezen: de gezipte dumps als stroom lezen en de ruwe gegevens naar
//! het tussenbestand schrijven. Er worden hier geen regels toegepast.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use anyhow::Context;
use flate2::read::MultiGzDecoder;

use crate::dumps::DumpSet;
use crate::raw::{RawArtist, RawCredit, RawMaster, RawRecord, RawRelease, RawTrack, RawWriter};
use crate::xml::{Element, for_each_record};

/// Delen van een record die we nooit nodig hebben; overslaan scheelt tijd.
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

/// Wat fase A gelezen heeft.
#[derive(Debug, Default, Clone, Copy)]
pub struct ReadSummary {
    pub artists: u64,
    pub masters: u64,
    pub releases: u64,
}

/// Leest de drie dumps en schrijft het tussenbestand naar `raw_path`.
pub fn read_dumps(dumps: &DumpSet, raw_path: &Path) -> anyhow::Result<ReadSummary> {
    let mut out = RawWriter::create(raw_path)?;
    let mut summary = ReadSummary::default();

    for_each_record(open_gz(&dumps.artists)?, "artist", SKIP, |artist| {
        if let Some(artist) = raw_artist(&artist) {
            out.write(&RawRecord::Artist(artist))?;
            summary.artists += 1;
        }
        Ok(())
    })
    .with_context(|| format!("bij het lezen van {}", dumps.artists.display()))?;

    for_each_record(open_gz(&dumps.masters)?, "master", SKIP, |master| {
        if let Some(master) = raw_master(&master) {
            out.write(&RawRecord::Master(master))?;
            summary.masters += 1;
        }
        Ok(())
    })
    .with_context(|| format!("bij het lezen van {}", dumps.masters.display()))?;

    for_each_record(open_gz(&dumps.releases)?, "release", SKIP, |release| {
        if let Some(release) = raw_release(&release) {
            out.write(&RawRecord::Release(release))?;
            summary.releases += 1;
        }
        Ok(())
    })
    .with_context(|| format!("bij het lezen van {}", dumps.releases.display()))?;

    out.finish()?;
    Ok(summary)
}

fn open_gz(path: &Path) -> anyhow::Result<BufReader<MultiGzDecoder<BufReader<File>>>> {
    let file = File::open(path).with_context(|| format!("kan {} niet openen", path.display()))?;
    Ok(BufReader::with_capacity(
        1 << 20,
        MultiGzDecoder::new(BufReader::with_capacity(1 << 20, file)),
    ))
}

fn raw_artist(artist: &Element) -> Option<RawArtist> {
    Some(RawArtist {
        id: artist.child_text("id")?.parse().ok()?,
        name: artist.child_text("name")?.to_owned(),
    })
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
        master: release
            .child_text("master_id")
            .and_then(|id| id.parse().ok()),
        title: release.child_text("title").unwrap_or_default().to_owned(),
        year: release.child_text("released").and_then(parse_year),
        genres: release
            .list("genres", "genre")
            .map(|genre| genre.text.trim().to_owned())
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

/// De `<artist>`-credits in de lijst `list` (`artists` of `extraartists`).
fn credits(parent: &Element, list: &str) -> Vec<RawCredit> {
    parent
        .list(list, "artist")
        .filter_map(|artist| {
            Some(RawCredit {
                artist: artist.child_text("id")?.parse().ok()?,
                name: artist.child_text("name").unwrap_or_default().to_owned(),
                anv: artist.child_text("anv").map(str::to_owned),
                role: artist.child_text("role").unwrap_or_default().to_owned(),
                tracks: artist.child_text("tracks").map(str::to_owned),
            })
        })
        .collect()
}

/// "2012-10-22", "1999-03-00" of "2012" → 2012.
fn parse_year(date: &str) -> Option<u16> {
    date.get(..4)?.parse().ok().filter(|&year| year > 0)
}
