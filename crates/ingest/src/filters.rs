//! Which releases and credits prove no collaboration and make no
//! connections.

use std::collections::HashSet;

use crate::raw::{RawCredit, RawRelease};
use crate::role_table::{RoleKind, RoleTable};
use crate::roles::{base_role, split_roles};

/// Discogs' artist id for Various Artists, the main artist of compilations.
pub const VARIOUS: u32 = 194;

/// The format description Discogs gives unofficial releases.
pub const UNOFFICIAL: &str = "Unofficial Release";

/// The genre in which a composer who is a main artist may have only composed.
const CLASSICAL: &str = "Classical";

/// The base role of a composer credit.
pub const COMPOSED_BY: &str = "composed by";

/// Whether a release makes connections at all. Left out: compilations of
/// Various Artists, and unofficial releases (such as bootlegs and leaks).
pub fn makes_connections(release: &RawRelease) -> bool {
    !release
        .artists
        .iter()
        .any(|credit| credit.artist == VARIOUS)
        && !release
            .format_descriptions
            .iter()
            .any(|description| description.eq_ignore_ascii_case(UNOFFICIAL))
}

/// The main artists who get no connections on this release: on a release
/// with the genre Classical, those credited "Composed By" on it without a
/// performing role (playing, singing, conducting, or as a guest). Discogs
/// puts Mozart next to the orchestra that plays him; Steve Reich playing
/// with his ensemble stays. In other genres a composer who is a main artist
/// is an artist writing their own music, so this is empty there.
pub fn composers_left_out(release: &RawRelease, table: &RoleTable) -> HashSet<u32> {
    if !release
        .genres
        .iter()
        .any(|genre| genre.eq_ignore_ascii_case(CLASSICAL))
    {
        return HashSet::new();
    }
    let mut composers = HashSet::new();
    let mut performers = HashSet::new();
    for credit in extra_artists(release) {
        for role in split_roles(&credit.role) {
            if base_role(role) == COMPOSED_BY {
                composers.insert(credit.artist);
            }
            if matches!(
                table.role(role),
                Some(RoleKind::Performing | RoleKind::Feature)
            ) {
                performers.insert(credit.artist);
            }
        }
    }
    main_artists(release)
        .map(|credit| credit.artist)
        .filter(|artist| composers.contains(artist) && !performers.contains(artist))
        .collect()
}

/// Main artists of the release and of its tracks.
pub fn main_artists(release: &RawRelease) -> impl Iterator<Item = &RawCredit> {
    release
        .artists
        .iter()
        .chain(release.tracks.iter().flat_map(|track| &track.artists))
}

/// Extra artists of the release and of its tracks.
pub fn extra_artists(release: &RawRelease) -> impl Iterator<Item = &RawCredit> {
    release
        .extra_artists
        .iter()
        .chain(release.tracks.iter().flat_map(|track| &track.extra_artists))
}
