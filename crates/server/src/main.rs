//! `server`: start Hop Count lokaal.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;

#[derive(Parser)]
#[command(about = "Start de Hop Count-webserver op deze computer")]
struct Cli {
    /// Map met het netwerk dat de ingest gebouwd heeft.
    #[arg(long, default_value = "data/build")]
    build: PathBuf,
    /// Map met de gebouwde frontend.
    #[arg(long, default_value = "web/dist")]
    web: PathBuf,
    /// Poort op localhost.
    #[arg(long, default_value_t = 3000)]
    port: u16,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if !cli.web.join("index.html").exists() {
        eprintln!(
            "Let op: geen frontend gevonden in {}; bouw die met `npm run build` in web/",
            cli.web.display()
        );
    }

    let start = Instant::now();
    let app = server::router_from_build_dir(&cli.build, Some(&cli.web))?;
    println!("Netwerk geladen in {:.1?}", start.elapsed());

    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, cli.port));
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("Hop Count draait op http://{address}");
    axum::serve(listener, app).await?;
    Ok(())
}
