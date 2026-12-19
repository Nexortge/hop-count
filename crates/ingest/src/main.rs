//! `ingest`: reads the Discogs dumps and builds the network.

use std::path::PathBuf;
use std::time::Instant;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(about = "Reads the Discogs dumps and builds the Hop Count network")]
struct Cli {
    /// Directory with the dumps (discogs_<date>_artists/masters/releases.xml.gz).
    #[arg(long, default_value = "data", global = true)]
    dumps: PathBuf,
    /// Directory for the intermediate file and the network.
    #[arg(long, default_value = "data/build", global = true)]
    build: PathBuf,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Phase A and phase B in sequence (default).
    All,
    /// Only phase A: read the dumps into the intermediate file.
    Read,
    /// Only phase B: build the network from the intermediate file.
    Build,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let command = cli.command.unwrap_or(Command::All);
    if matches!(command, Command::All | Command::Read) {
        let start = Instant::now();
        let read = ingest::read(&cli.dumps, &cli.build)?;
        println!(
            "Phase A done in {:.1?}: read {} artists, {} masters, {} releases",
            start.elapsed(),
            read.artists,
            read.masters,
            read.releases
        );
    }
    if matches!(command, Command::All | Command::Build) {
        let start = Instant::now();
        let built = ingest::build(&cli.build)?;
        println!(
            "Phase B done in {:.1?}: {} artists, {} connections",
            start.elapsed(),
            built.artists,
            built.connections
        );
    }
    Ok(())
}
