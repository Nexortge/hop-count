//! Ingest: from Discogs dumps to the network.
//!
//! Two phases, so that a changed rule doesn't require reading the dumps again:
//! - phase A ([`read`]) reads the gzipped dumps and writes the intermediate file;
//! - phase B ([`build`]) reads the intermediate file and builds the network.

mod dumps;
mod phase_a;
mod phase_b;
mod raw;
mod xml;

use std::path::Path;

use anyhow::Context;

pub use dumps::DumpSet;
pub use phase_a::ReadSummary;
pub use phase_b::BuildSummary;

/// Phase A: reads the latest dumps in `dumps_dir` and writes the
/// intermediate file to `build_dir`.
pub fn read(dumps_dir: &Path, build_dir: &Path) -> anyhow::Result<ReadSummary> {
    let dumps = DumpSet::find_latest(dumps_dir)?;
    std::fs::create_dir_all(build_dir)
        .with_context(|| format!("cannot create {}", build_dir.display()))?;
    phase_a::read_dumps(&dumps, &build_dir.join(raw::RAW_FILE))
}

/// Phase B: builds the network in `build_dir` from the intermediate file there.
pub fn build(build_dir: &Path) -> anyhow::Result<BuildSummary> {
    phase_b::build_network(
        &build_dir.join(raw::RAW_FILE),
        &build_dir.join(graph::NETWORK_FILE),
    )
}

/// The whole ingest: phase A, then phase B.
pub fn run_all(dumps_dir: &Path, build_dir: &Path) -> anyhow::Result<(ReadSummary, BuildSummary)> {
    let read = read(dumps_dir, build_dir)?;
    let built = build(build_dir)?;
    Ok((read, built))
}
