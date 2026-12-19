//! `server`: runs Hop Count locally.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;
use server::images::{Discogs, Images};

#[derive(Parser)]
#[command(about = "Starts the Hop Count web server on this computer")]
struct Cli {
    /// Directory with the network built by the ingest.
    #[arg(long, default_value = "data/build")]
    build: PathBuf,
    /// Directory where artist photos and album covers are kept.
    #[arg(long, default_value = "data/images")]
    images: PathBuf,
    /// Directory with the built frontend.
    #[arg(long, default_value = "web/dist")]
    web: PathBuf,
    /// Port on localhost.
    #[arg(long, default_value_t = 3000)]
    port: u16,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    // The Discogs token, from a local .env file; it never leaves the server.
    // A missing .env is fine: then there are no pictures.
    let _ = dotenvy::dotenv();
    let discogs = Discogs::from_env();
    if discogs.is_none() {
        eprintln!(
            "Note: no DISCOGS_TOKEN in .env; artists and albums show without pictures (see the README)"
        );
    }
    if !cli.web.join("index.html").exists() {
        eprintln!(
            "Note: no frontend found in {}; build it with `npm run build` in web/",
            cli.web.display()
        );
    }

    let start = Instant::now();
    let images = Images::new(cli.images, discogs);
    let app = server::router_from_build_dir(&cli.build, images, Some(&cli.web))?;
    println!("Network loaded in {:.1?}", start.elapsed());

    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, cli.port));
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("Hop Count is running at http://{address}");
    axum::serve(listener, app).await?;
    Ok(())
}
