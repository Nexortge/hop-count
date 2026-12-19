//! `ingest`: leest de Discogs-dumps en bouwt het netwerk.

use std::path::PathBuf;
use std::time::Instant;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(about = "Leest de Discogs-dumps en bouwt het Hop Count-netwerk")]
struct Cli {
    /// Map met de dumps (discogs_<datum>_artists/masters/releases.xml.gz).
    #[arg(long, default_value = "data", global = true)]
    dumps: PathBuf,
    /// Map voor het tussenbestand en het netwerk.
    #[arg(long, default_value = "data/build", global = true)]
    build: PathBuf,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Fase A en fase B achter elkaar (standaard).
    All,
    /// Alleen fase A: de dumps lezen naar het tussenbestand.
    Read,
    /// Alleen fase B: het netwerk bouwen uit het tussenbestand.
    Build,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let command = cli.command.unwrap_or(Command::All);
    if matches!(command, Command::All | Command::Read) {
        let start = Instant::now();
        let read = ingest::read(&cli.dumps, &cli.build)?;
        println!(
            "Fase A klaar in {:.1?}: {} artiesten, {} masters, {} releases gelezen",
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
            "Fase B klaar in {:.1?}: {} artiesten, {} verbindingen",
            start.elapsed(),
            built.artists,
            built.connections
        );
    }
    Ok(())
}
