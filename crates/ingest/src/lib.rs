//! Ingest: from Discogs dumps to the network.
//!
//! Two phases, so that a changed rule doesn't require reading the dumps again:
//! - phase A ([`read`]) checks and reads the gzipped dumps and writes the
//!   intermediate file and the role count;
//! - phase B ([`build`]) reads the intermediate file and builds the network.

mod artists;
mod composers;
mod dumps;
mod filters;
mod phase_a;
mod phase_b;
mod progress;
mod raw;
mod role_table;
mod roles;
mod survey;
mod xml;

use std::path::Path;

use anyhow::Context;

pub use composers::CLASSICAL_COMPOSERS_FILE;
pub use dumps::DumpSet;
pub use phase_a::ReadSummary;
pub use phase_b::{BuildSummary, UNCLASSIFIED_JOINS_FILE, UNCLASSIFIED_ROLES_FILE};
pub use progress::{Progress, Stage};
pub use role_table::ROLE_TABLE_FILE;
pub use roles::{RELEASE_ROLES_FILE, TRACK_ROLES_FILE};
pub use survey::SURVEY_FILE;

/// Phase A: checks the latest dumps in `dumps_dir` against their checksum
/// file, reads them and writes the intermediate file and the role count
/// ([`TRACK_ROLES_FILE`], [`RELEASE_ROLES_FILE`]) to `build_dir`.
/// `on_progress` hears regularly how far along it is.
pub fn read(
    dumps_dir: &Path,
    build_dir: &Path,
    on_progress: impl FnMut(Progress),
) -> anyhow::Result<ReadSummary> {
    let dumps = DumpSet::find_latest(dumps_dir)?;
    std::fs::create_dir_all(build_dir)
        .with_context(|| format!("cannot create {}", build_dir.display()))?;
    phase_a::read_dumps(&dumps, build_dir, on_progress)
}

/// Phase B: builds the network in `build_dir` from the intermediate file
/// there, with the rules of the role table at `role_table` (see
/// [`ROLE_TABLE_FILE`]).
pub fn build(build_dir: &Path, role_table: &Path) -> anyhow::Result<BuildSummary> {
    let role_table = role_table::RoleTable::load(role_table)?;
    phase_b::build_network(build_dir, &role_table)
}

/// The survey: reads the intermediate file in `build_dir` and writes a
/// report ([`SURVEY_FILE`]) on how Discogs credits features, composers,
/// unofficial releases and aliases. Returns the path of the report.
pub fn survey(build_dir: &Path) -> anyhow::Result<std::path::PathBuf> {
    survey::write_survey(build_dir)
}

/// The whole ingest: phase A, then phase B.
pub fn run_all(
    dumps_dir: &Path,
    build_dir: &Path,
    role_table: &Path,
    on_progress: impl FnMut(Progress),
) -> anyhow::Result<(ReadSummary, BuildSummary)> {
    let read = read(dumps_dir, build_dir, on_progress)?;
    let built = build(build_dir, role_table)?;
    Ok((read, built))
}
