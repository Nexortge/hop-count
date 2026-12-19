//! `ingest`: reads the Discogs dumps and builds the network.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use ingest::{Progress, Stage};

#[derive(Parser)]
#[command(about = "Reads the Discogs dumps and builds the Hop Count network")]
struct Cli {
    /// Directory with the dumps (discogs_<date>_artists/masters/releases.xml.gz)
    /// and their checksum file (discogs_<date>_CHECKSUM.txt).
    #[arg(long, default_value = "data", global = true)]
    dumps: PathBuf,
    /// Directory for the intermediate file, the role count and the network.
    #[arg(long, default_value = "data/build", global = true)]
    build: PathBuf,
    /// The role table: which credits count as a connection (phase B).
    #[arg(long, default_value = ingest::ROLE_TABLE_FILE, global = true)]
    roles: PathBuf,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Phase A and phase B in sequence (default).
    All,
    /// Only phase A: check and read the dumps into the intermediate file.
    Read,
    /// Only phase B: build the network from the intermediate file.
    Build,
    /// Write a report on the intermediate file (features, composers,
    /// unofficial releases, aliases, roles) to survey.md.
    Survey,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let command = cli.command.unwrap_or(Command::All);
    if matches!(command, Command::All | Command::Read) {
        let start = Instant::now();
        let mut printer = ProgressPrinter::new();
        let read = ingest::read(&cli.dumps, &cli.build, |progress| printer.show(progress))?;
        printer.finish();
        println!(
            "Phase A done in {}: read {} artists, {} masters, {} releases; \
             intermediate file {}",
            duration(start.elapsed()),
            read.artists,
            read.masters,
            read.releases,
            size(read.raw_bytes),
        );
        println!(
            "Role count: {} and {}",
            cli.build.join(ingest::TRACK_ROLES_FILE).display(),
            cli.build.join(ingest::RELEASE_ROLES_FILE).display(),
        );
    }
    if matches!(command, Command::Survey) {
        let start = Instant::now();
        let path = ingest::survey(&cli.build)?;
        println!(
            "Survey done in {}: {}",
            duration(start.elapsed()),
            path.display()
        );
    }
    if matches!(command, Command::All | Command::Build) {
        let start = Instant::now();
        let built = ingest::build(&cli.build, &cli.roles)?;
        println!(
            "Phase B done in {}: {} artists, {} connections \
             ({} feature, {} production, {} member), \
             plus {} only on tracks with more than three artists (not used for paths)",
            duration(start.elapsed()),
            built.artists,
            built.connections,
            built.feature_connections,
            built.production_connections,
            built.member_connections,
            built.large_track_connections,
        );
        println!(
            "In the server's memory: {} ({} connections, {} artists and their names)",
            size(built.memory.total() as u64),
            size(built.memory.connections as u64),
            size(built.memory.artists as u64),
        );
        for file in [graph::NETWORK_FILE, graph::PROOFS_FILE] {
            let path = cli.build.join(file);
            println!(
                "{}: {}",
                path.display(),
                size(std::fs::metadata(&path)?.len())
            );
        }
        println!(
            "Not in the role table {}: {} roles in {}, {} joins in {}",
            cli.roles.display(),
            built.unclassified_roles,
            cli.build.join(ingest::UNCLASSIFIED_ROLES_FILE).display(),
            built.unclassified_joins,
            cli.build.join(ingest::UNCLASSIFIED_JOINS_FILE).display(),
        );
        println!(
            "Aliases: {} clusters merged into one artist each, the largest with {} aliases",
            built.alias_clusters, built.largest_alias_cluster,
        );
        println!(
            "Left out: {} releases (Various Artists compilations, unofficial releases), \
             {} composers on classical releases they only composed",
            built.releases_left_out, built.composers_left_out,
        );
        println!(
            "Composers: {} artists count as a composer on every classical release, see {}",
            built.classical_composers,
            cli.build.join(ingest::CLASSICAL_COMPOSERS_FILE).display(),
        );
    }
    Ok(())
}

/// Shows progress on stderr: one line that updates in place on a terminal,
/// a new line every half minute otherwise (for a log file).
struct ProgressPrinter {
    terminal: bool,
    stage: Option<Stage>,
    stage_start: Instant,
    last_shown: Option<Instant>,
}

impl ProgressPrinter {
    fn new() -> Self {
        ProgressPrinter {
            terminal: std::io::stderr().is_terminal(),
            stage: None,
            stage_start: Instant::now(),
            last_shown: None,
        }
    }

    fn show(&mut self, progress: Progress) {
        let now = Instant::now();
        let new_stage = self.stage != Some(progress.stage);
        if new_stage {
            self.finish();
            self.stage = Some(progress.stage);
            self.stage_start = now;
        }
        let every = if self.terminal {
            Duration::from_millis(500)
        } else {
            Duration::from_secs(30)
        };
        let done = progress.done_bytes >= progress.total_bytes;
        let due = self.last_shown.is_none_or(|last| now - last >= every);
        if !(new_stage || done || due) {
            return;
        }
        self.last_shown = Some(now);

        let elapsed = now - self.stage_start;
        let fraction = progress.done_bytes as f64 / progress.total_bytes.max(1) as f64;
        let speed = progress.done_bytes as f64 / elapsed.as_secs_f64().max(0.001);
        let mut line = format!(
            "{:<9} {:>5.1}%  {} of {}  {}/s",
            stage_name(progress.stage),
            fraction * 100.0,
            size(progress.done_bytes),
            size(progress.total_bytes),
            size(speed as u64),
        );
        if progress.stage != Stage::Checksum {
            line.push_str(&format!("  {} records", progress.records));
        }
        if fraction > 0.0 && !done && elapsed >= Duration::from_secs(2) {
            let left = elapsed.as_secs_f64() * (1.0 - fraction) / fraction;
            line.push_str(&format!(
                "  ~{} left",
                duration(Duration::from_secs_f64(left))
            ));
        } else if done {
            line.push_str(&format!("  in {}", duration(elapsed)));
        }

        let mut err = std::io::stderr();
        if self.terminal {
            let _ = write!(err, "\r\x1b[2K{line}");
        } else {
            let _ = writeln!(err, "{line}");
        }
        let _ = err.flush();
    }

    /// Ends the line of the current stage.
    fn finish(&mut self) {
        if self.terminal && self.stage.is_some() {
            eprintln!();
        }
        self.stage = None;
        self.last_shown = None;
    }
}

fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Checksum => "checksum",
        Stage::Artists => "artists",
        Stage::Masters => "masters",
        Stage::Releases => "releases",
    }
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn duration(duration: Duration) -> String {
    let secs = duration.as_secs();
    match secs {
        0..60 => format!("{:.1}s", duration.as_secs_f64()),
        60..3600 => format!("{}m{:02}s", secs / 60, secs % 60),
        _ => format!("{}h{:02}m", secs / 3600, secs / 60 % 60),
    }
}
