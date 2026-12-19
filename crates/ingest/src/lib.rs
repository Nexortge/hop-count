//! Ingest: van Discogs-dumps naar het netwerk.
//!
//! Twee fasen, zodat een aangepaste regel de dumps niet opnieuw hoeft te lezen:
//! - fase A ([`read`]) leest de gezipte dumps en schrijft het tussenbestand;
//! - fase B ([`build`]) leest het tussenbestand en bouwt het netwerk.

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

/// Fase A: leest de nieuwste dumps in `dumps_dir` en schrijft het
/// tussenbestand in `build_dir`.
pub fn read(dumps_dir: &Path, build_dir: &Path) -> anyhow::Result<ReadSummary> {
    let dumps = DumpSet::find_latest(dumps_dir)?;
    std::fs::create_dir_all(build_dir)
        .with_context(|| format!("kan {} niet maken", build_dir.display()))?;
    phase_a::read_dumps(&dumps, &build_dir.join(raw::RAW_FILE))
}

/// Fase B: bouwt het netwerk in `build_dir` uit het tussenbestand daar.
pub fn build(build_dir: &Path) -> anyhow::Result<BuildSummary> {
    phase_b::build_network(
        &build_dir.join(raw::RAW_FILE),
        &build_dir.join(graph::NETWORK_FILE),
    )
}

/// De hele ingest: fase A en daarna fase B.
pub fn run_all(dumps_dir: &Path, build_dir: &Path) -> anyhow::Result<(ReadSummary, BuildSummary)> {
    let read = read(dumps_dir, build_dir)?;
    let built = build(build_dir)?;
    Ok((read, built))
}
