//! Het tussenbestand tussen fase A en fase B.
//!
//! Fase A schrijft hier de ruwe gegevens uit de dumps in, zonder regels toe
//! te passen: artiesten, masters en releases met al hun credits en de ruwe
//! rolnamen. Fase B leest het terug en past de regels toe. Zo hoeft een
//! aangepaste regel de dumps niet opnieuw te lezen.
//!
//! Formaat: een kop, daarna records na elkaar, elk als lengte (u32, little
//! endian) gevolgd door het record in postcard-codering.

use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

/// Bestandsnaam van het tussenbestand in de build-map.
pub const RAW_FILE: &str = "raw.bin";

const MAGIC: &[u8; 8] = b"HOPRAW\0\0";
const FORMAT_VERSION: u32 = 1;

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
    /// Formaat-omschrijvingen, zoals "Album" of "Unofficial Release".
    pub format_descriptions: Vec<String>,
    /// Hoofdartiesten van de release.
    pub artists: Vec<RawCredit>,
    /// Extra artiesten op releaseniveau (producers, schrijvers, ...).
    pub extra_artists: Vec<RawCredit>,
    pub tracks: Vec<RawTrack>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RawTrack {
    pub position: String,
    pub title: String,
    /// Hoofdartiesten van de track; leeg betekent: die van de release.
    pub artists: Vec<RawCredit>,
    /// Extra artiesten op de track, zoals gastartiesten ("Featuring").
    pub extra_artists: Vec<RawCredit>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RawCredit {
    pub artist: u32,
    pub name: String,
    /// De naamvariant zoals op de plaat (Discogs: ANV).
    pub anv: Option<String>,
    /// De ruwe rolnaam, zoals "Vocals [Featuring]"; leeg bij hoofdartiesten.
    pub role: String,
    /// Bij credits op releaseniveau: voor welke tracks ze gelden, zoals "A1, B2".
    pub tracks: Option<String>,
}

/// Schrijft het tussenbestand. Er wordt eerst naar een tijdelijk bestand
/// geschreven; pas [`RawWriter::finish`] zet het op zijn plek, zodat een
/// afgebroken fase A nooit een half tussenbestand achterlaat.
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
            File::create(&temp).with_context(|| format!("kan {} niet maken", temp.display()))?;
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
            .with_context(|| format!("kan {} niet maken", self.path.display()))?;
        Ok(())
    }
}

/// Leest het tussenbestand en roept `on_record` aan voor elk record, in de
/// volgorde waarin ze geschreven zijn.
pub fn read_raw(
    path: &Path,
    mut on_record: impl FnMut(RawRecord) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let file = File::open(path).with_context(|| format!("kan {} niet openen", path.display()))?;
    let mut input = BufReader::with_capacity(1 << 20, file);
    let mut header = [0u8; 12];
    input.read_exact(&mut header)?;
    if &header[..8] != MAGIC {
        bail!("{} is geen Hop Count-tussenbestand", path.display());
    }
    let version = u32::from_le_bytes(header[8..].try_into()?);
    if version != FORMAT_VERSION {
        bail!(
            "{} heeft formaatversie {version}, verwacht {FORMAT_VERSION}: draai fase A opnieuw",
            path.display()
        );
    }

    let mut buf = Vec::new();
    loop {
        // Alleen precies na een record mag het bestand ophouden.
        if input.fill_buf()?.is_empty() {
            break;
        }
        let mut len = [0u8; 4];
        input
            .read_exact(&mut len)
            .with_context(|| format!("{} is afgekapt", path.display()))?;
        buf.resize(u32::from_le_bytes(len) as usize, 0);
        input
            .read_exact(&mut buf)
            .with_context(|| format!("{} is afgekapt", path.display()))?;
        on_record(postcard::from_bytes(&buf)?)?;
    }
    Ok(())
}
