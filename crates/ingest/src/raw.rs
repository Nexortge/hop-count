//! The intermediate file between phase A and phase B.
//!
//! Phase A writes the raw data from the dumps into it, without applying any
//! rules: artists, masters and releases with all their credits and the raw
//! role names. Phase B reads it back and applies the rules. That way a
//! changed rule doesn't require reading the dumps again.
//!
//! Format: a header, then records one after another, each as a length (u32,
//! little endian) followed by the record in postcard encoding.

use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

/// File name of the intermediate file in the build directory.
pub const RAW_FILE: &str = "raw.bin";

const MAGIC: &[u8; 8] = b"HOPRAW\0\0";
const FORMAT_VERSION: u32 = 3;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum RawRecord {
    Artist(RawArtist),
    Master(RawMaster),
    Release(RawRelease),
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RawArtist {
    pub id: u32,
    pub name: String,
    pub real_name: Option<String>,
    /// Other spellings of the same name (Discogs: name variations).
    pub name_variations: Vec<String>,
    /// Ids of the artists Discogs lists as aliases of this one.
    pub aliases: Vec<u32>,
    /// For a group: ids of its members.
    pub members: Vec<u32>,
    /// For a person: ids of the groups they are in.
    pub groups: Vec<u32>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RawMaster {
    pub id: u32,
    pub main_release: Option<u32>,
    pub title: String,
    pub year: Option<u16>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RawRelease {
    pub id: u32,
    pub master: Option<u32>,
    pub title: String,
    pub year: Option<u16>,
    pub genres: Vec<String>,
    pub styles: Vec<String>,
    /// Format names, such as "Vinyl", "CD" or "File".
    pub format_names: Vec<String>,
    /// Format descriptions, such as "Album" or "Unofficial Release".
    pub format_descriptions: Vec<String>,
    /// Main artists of the release.
    pub artists: Vec<RawCredit>,
    /// Extra artists at release level (producers, writers, ...).
    pub extra_artists: Vec<RawCredit>,
    pub tracks: Vec<RawTrack>,
}

impl RawRelease {
    /// Every credit on the release: its main and extra artists, and those
    /// of its tracks.
    pub fn credits(&self) -> impl Iterator<Item = &RawCredit> {
        self.artists.iter().chain(&self.extra_artists).chain(
            self.tracks
                .iter()
                .flat_map(|track| track.artists.iter().chain(&track.extra_artists)),
        )
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RawTrack {
    pub position: String,
    pub title: String,
    /// Main artists of the track; empty means: those of the release.
    pub artists: Vec<RawCredit>,
    /// Extra artists on the track, such as guest artists ("Featuring").
    pub extra_artists: Vec<RawCredit>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RawCredit {
    pub artist: u32,
    pub name: String,
    /// The name variation as printed on the record (Discogs: ANV).
    pub anv: Option<String>,
    /// The raw role name, such as "Vocals [Featuring]"; empty for main artists.
    pub role: String,
    /// For main artists: the word joining them to the next artist, such as
    /// "&", "Feat." or "Vs.".
    pub join: Option<String>,
    /// For release-level credits: which tracks they apply to, such as "A1, B2".
    pub tracks: Option<String>,
}

/// Writes the intermediate file. It is written to a temporary file first;
/// only [`RawWriter::finish`] moves it into place, so an interrupted phase A
/// never leaves a half-written intermediate file behind.
pub struct RawWriter {
    out: BufWriter<File>,
    temp: PathBuf,
    path: PathBuf,
    scratch: Vec<u8>,
}

impl RawWriter {
    pub fn create(path: &Path) -> anyhow::Result<Self> {
        let temp = path.with_extension("tmp");
        let file =
            File::create(&temp).with_context(|| format!("cannot create {}", temp.display()))?;
        let mut out = BufWriter::with_capacity(1 << 20, file);
        out.write_all(MAGIC)?;
        out.write_all(&FORMAT_VERSION.to_le_bytes())?;
        Ok(RawWriter {
            out,
            temp,
            path: path.to_owned(),
            scratch: Vec::new(),
        })
    }

    pub fn write(&mut self, record: &RawRecord) -> anyhow::Result<()> {
        self.scratch.clear();
        self.scratch = postcard::to_extend(record, std::mem::take(&mut self.scratch))?;
        self.out
            .write_all(&(self.scratch.len() as u32).to_le_bytes())?;
        self.out.write_all(&self.scratch)?;
        Ok(())
    }

    pub fn finish(self) -> anyhow::Result<()> {
        self.out.into_inner()?.sync_all()?;
        std::fs::rename(&self.temp, &self.path)
            .with_context(|| format!("cannot create {}", self.path.display()))?;
        Ok(())
    }
}

/// Reads the intermediate file and calls `on_record` for each record, in the
/// order they were written.
pub fn read_raw(
    path: &Path,
    mut on_record: impl FnMut(RawRecord) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    read_until(path, |record| on_record(record).map(|()| true))
}

/// Reads only the artists from the intermediate file: phase A writes them
/// first, so this stops at the first record that is not an artist.
pub fn read_raw_artists(
    path: &Path,
    mut on_artist: impl FnMut(RawArtist) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    read_until(path, |record| match record {
        RawRecord::Artist(artist) => on_artist(artist).map(|()| true),
        _ => Ok(false),
    })
}

/// Reads records until the end of the file or until `on_record` returns false.
fn read_until(
    path: &Path,
    mut on_record: impl FnMut(RawRecord) -> anyhow::Result<bool>,
) -> anyhow::Result<()> {
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let mut input = BufReader::with_capacity(1 << 20, file);
    let mut header = [0u8; 12];
    input.read_exact(&mut header)?;
    if &header[..8] != MAGIC {
        bail!("{} is not a Hop Count intermediate file", path.display());
    }
    let version = u32::from_le_bytes(header[8..].try_into()?);
    if version != FORMAT_VERSION {
        bail!(
            "{} has format version {version}, expected {FORMAT_VERSION}: run phase A again",
            path.display()
        );
    }

    let mut buf = Vec::new();
    loop {
        // The file may only end right after a record.
        if input.fill_buf()?.is_empty() {
            break;
        }
        let mut len = [0u8; 4];
        input
            .read_exact(&mut len)
            .with_context(|| format!("{} is truncated", path.display()))?;
        buf.resize(u32::from_le_bytes(len) as usize, 0);
        input
            .read_exact(&mut buf)
            .with_context(|| format!("{} is truncated", path.display()))?;
        if !on_record(postcard::from_bytes(&buf)?)? {
            break;
        }
    }
    Ok(())
}
