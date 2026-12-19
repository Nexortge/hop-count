//! Fase B, bouwen: het tussenbestand lezen, de regels toepassen en het
//! netwerk schrijven.
//!
//! Voorlopig is er één regel: een gastartiest op een track ("Featuring") is
//! verbonden met elke hoofdartiest van die track. De rollentabel, productie,
//! bandleden en de filters volgen later.

use std::path::Path;

use graph::{Evidence, Kind, NetworkBuilder};

use crate::raw::{RawRecord, RawRelease, read_raw};

/// Wat fase B gebouwd heeft.
#[derive(Debug, Default, Clone, Copy)]
pub struct BuildSummary {
    pub artists: usize,
    pub connections: usize,
}

/// Bouwt het netwerk uit het tussenbestand `raw_path` en bewaart het in `network_path`.
pub fn build_network(raw_path: &Path, network_path: &Path) -> anyhow::Result<BuildSummary> {
    let mut builder = NetworkBuilder::new();
    read_raw(raw_path, |record| {
        match record {
            RawRecord::Artist(artist) => builder.add_artist(artist.id, &artist.name),
            RawRecord::Master(_) => {}
            RawRecord::Release(release) => connect_features(&mut builder, &release),
        }
        Ok(())
    })?;

    let network = builder.build();
    network.save(network_path)?;
    Ok(BuildSummary {
        artists: network.artist_count(),
        connections: network.connection_count(),
    })
}

fn connect_features(builder: &mut NetworkBuilder, release: &RawRelease) {
    for track in &release.tracks {
        let main_artists = if track.artists.is_empty() {
            &release.artists
        } else {
            &track.artists
        };
        let guests = track
            .extra_artists
            .iter()
            .filter(|credit| credit.role.trim().eq_ignore_ascii_case("featuring"));
        for guest in guests {
            for main in main_artists {
                builder.connect(
                    (main.artist, &main.name),
                    (guest.artist, &guest.name),
                    Kind::Feature,
                    Evidence {
                        title: track.title.clone(),
                        credit: guest.role.trim().to_owned(),
                        album: Some(release.title.clone()),
                        year: release.year,
                    },
                );
            }
        }
    }
}
