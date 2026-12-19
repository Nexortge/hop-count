//! The proof track of every connection, in a SQLite file on disk.
//!
//! The ingest writes it next to the network; the server looks up only the
//! few hops of a path that was found, so it doesn't need to hold millions of
//! titles in memory. The owner can also open the file with any SQLite tool:
//! one row per pair of artists, by Discogs id.

use std::path::Path as FsPath;

use anyhow::{Context, bail};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::{CreditLine, DiscogsId, Kind};

/// File name of the proof tracks in the build directory.
pub const PROOFS_FILE: &str = "proofs.sqlite";

/// Version of the table layout, kept in SQLite's `user_version`.
const FORMAT_VERSION: i64 = 2;

/// The proof track of the connection between two artists.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Proof {
    /// The two artists, by the Discogs id the network shows them under.
    pub from: DiscogsId,
    pub to: DiscogsId,
    pub kind: Kind,
    /// The track; or the release, for a producer of a whole album; or the
    /// group, for a member who made no track with it.
    pub title: String,
    /// The credits under the title, a line per role, such as
    /// "Featuring: Drake"; none for a group as proof.
    pub credits: Vec<CreditLine>,
    /// The album the track is on; `None` if the proof is not a track.
    pub album: Option<String>,
    pub year: Option<u16>,
    /// Number of other tracks the two made together.
    pub others: u32,
    /// The alias `from` was credited under, if not the name shown, such as
    /// "Viktor Vaughn" for MF DOOM.
    pub from_as: Option<String>,
    /// The same for `to`.
    pub to_as: Option<String>,
    /// The Discogs master and release, for the cover.
    pub master: Option<u32>,
    pub release: Option<u32>,
}

impl Proof {
    /// The same proof, seen from the other artist.
    fn reversed(self) -> Self {
        Proof {
            from: self.to,
            to: self.from,
            from_as: self.to_as,
            to_as: self.from_as,
            ..self
        }
    }
}

/// The proof tracks, opened for reading.
pub struct Proofs {
    db: Connection,
}

impl Proofs {
    /// Writes all proofs to a new file at `path`. It is written to a
    /// temporary file first, so an interrupted run never leaves a
    /// half-written file behind.
    pub fn write(path: &FsPath, proofs: impl IntoIterator<Item = Proof>) -> anyhow::Result<()> {
        let temp = path.with_extension("tmp");
        if temp.exists() {
            std::fs::remove_file(&temp)
                .with_context(|| format!("cannot remove {}", temp.display()))?;
        }
        let mut db =
            Connection::open(&temp).with_context(|| format!("cannot create {}", temp.display()))?;
        // One bulk load: no journal needed, the temporary file is the safety.
        db.execute_batch(&format!(
            "PRAGMA journal_mode = OFF;
             PRAGMA synchronous = OFF;
             PRAGMA user_version = {FORMAT_VERSION};
             CREATE TABLE proof (
                 a INTEGER NOT NULL,
                 b INTEGER NOT NULL,
                 kind TEXT NOT NULL,
                 title TEXT NOT NULL,
                 credits TEXT NOT NULL,
                 album TEXT,
                 year INTEGER,
                 others INTEGER NOT NULL,
                 a_as TEXT,
                 b_as TEXT,
                 master INTEGER,
                 release INTEGER,
                 PRIMARY KEY (a, b)
             ) WITHOUT ROWID;"
        ))?;
        let transaction = db.transaction()?;
        {
            let mut insert = transaction.prepare(
                "INSERT INTO proof
                 (a, b, kind, title, credits, album, year, others, a_as, b_as, master, release)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;
            for proof in proofs {
                // Stored once per pair, with the lower id as `a`.
                let proof = if proof.from > proof.to {
                    proof.reversed()
                } else {
                    proof
                };
                insert.execute(params![
                    proof.from,
                    proof.to,
                    proof.kind.name(),
                    proof.title,
                    serde_json::to_string(&proof.credits)?,
                    proof.album,
                    proof.year,
                    proof.others,
                    proof.from_as,
                    proof.to_as,
                    proof.master,
                    proof.release,
                ])?;
            }
        }
        transaction.commit()?;
        db.close().map_err(|(_, error)| error)?;
        std::fs::rename(&temp, path)
            .with_context(|| format!("cannot create {}", path.display()))?;
        Ok(())
    }

    /// Opens the file written by [`Proofs::write`], read-only.
    pub fn open(path: &FsPath) -> anyhow::Result<Self> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .with_context(|| format!("cannot open {}", path.display()))?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version != FORMAT_VERSION {
            bail!(
                "{} has format version {version}, expected {FORMAT_VERSION}: run the ingest again",
                path.display()
            );
        }
        Ok(Proofs { db })
    }

    /// The proof track of the connection between `from` and `to`, by the
    /// Discogs id the network shows them under, if they are connected.
    pub fn proof(&self, from: DiscogsId, to: DiscogsId) -> anyhow::Result<Option<Proof>> {
        let (a, b) = (from.min(to), from.max(to));
        let proof = self
            .db
            .prepare_cached(
                "SELECT kind, title, credits, album, year, others, a_as, b_as, master, release
                 FROM proof WHERE a = ?1 AND b = ?2",
            )?
            .query_row(params![a, b], |row| {
                Ok(Proof {
                    from: a,
                    to: b,
                    kind: kind_from_name(row.get(0)?)?,
                    title: row.get(1)?,
                    credits: credits_from_json(&row.get::<_, String>(2)?)?,
                    album: row.get(3)?,
                    year: row.get(4)?,
                    others: row.get(5)?,
                    from_as: row.get(6)?,
                    to_as: row.get(7)?,
                    master: row.get(8)?,
                    release: row.get(9)?,
                })
            })
            .optional()?;
        Ok(proof.map(|proof| if from == a { proof } else { proof.reversed() }))
    }
}

/// The credits column: JSON, such as
/// `[{"names":["Kendrick Lamar"]},{"role":"Featuring","names":["Drake"]}]`,
/// so that it stays readable in any SQLite tool.
fn credits_from_json(json: &str) -> rusqlite::Result<Vec<CreditLine>> {
    serde_json::from_str(json).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(error))
    })
}

fn kind_from_name(name: String) -> rusqlite::Result<Kind> {
    Kind::from_name(&name).ok_or(rusqlite::Error::InvalidColumnType(
        0,
        name,
        rusqlite::types::Type::Text,
    ))
}
