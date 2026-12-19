//! Which releases and credits prove no collaboration and make no
//! connections.

use std::collections::HashSet;

use crate::composers::Composers;
use crate::raw::{RawCredit, RawRelease};
use crate::role_table::{RoleKind, RoleTable};
use crate::roles::{base_role, split_roles};

/// Discogs' artist id for Various Artists, the main artist of compilations.
pub const VARIOUS: u32 = 194;

/// Discogs' artist id for Guests: unnamed guest artists.
pub const GUESTS: u32 = 604461;

/// Discogs' artists that stand in for an unknown or absent artist, or for
/// no one in particular: Unknown Artist, No Artist, No Artist (2), Unknown,
/// Traditional, Anonymous, and Various and Guests where they are credited
/// on a track. They are credited like artists, but nobody worked with them.
pub const PLACEHOLDERS: [u32; 8] = [355, 118760, 487572, 20327, 151641, 967691, VARIOUS, GUESTS];

/// Whether this artist is one of the [`PLACEHOLDERS`], who get no
/// connections.
pub fn is_placeholder(artist: u32) -> bool {
    PLACEHOLDERS.contains(&artist)
}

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
/// with the genre Classical, the composers without a performing role
/// (playing, singing, conducting, or as a guest). A composer is credited
/// "Composed By" on this release, or is one of the known `composers`.
/// Discogs puts Mozart next to the orchestra that plays him, often without
/// that credit; Steve Reich playing with his ensemble stays. In other
/// genres a composer who is a main artist is an artist writing their own
/// music, so this is empty there.
pub fn composers_left_out(
    release: &RawRelease,
    table: &RoleTable,
    composers: &Composers,
) -> HashSet<u32> {
    if !is_classical(release) {
        return HashSet::new();
    }
    let composed = composed_by(release);
    let performers = performers(release, table);
    main_artists(release)
        .map(|credit| credit.artist)
        .filter(|&artist| {
            (composed.contains(&artist) || composers.contains(artist))
                && !performers.contains(&artist)
        })
        .collect()
}

/// Whether the release has the genre Classical.
pub fn is_classical(release: &RawRelease) -> bool {
    release
        .genres
        .iter()
        .any(|genre| genre.eq_ignore_ascii_case(CLASSICAL))
}

/// The artists credited "Composed By" on this release.
pub fn composed_by(release: &RawRelease) -> HashSet<u32> {
    extra_artists(release)
        .filter(|credit| is_composed_by(credit))
        .map(|credit| credit.artist)
        .collect()
}

/// The artists with a performing role on this release: playing, singing,
/// conducting, or as a guest.
pub fn performers(release: &RawRelease, table: &RoleTable) -> HashSet<u32> {
    extra_artists(release)
        .filter(|credit| {
            split_roles(&credit.role).any(|role| {
                matches!(
                    table.role(role),
                    Some(RoleKind::Performing | RoleKind::Feature)
                )
            })
        })
        .map(|credit| credit.artist)
        .collect()
}

/// Whether the credit has the role "Composed By".
pub fn is_composed_by(credit: &RawCredit) -> bool {
    split_roles(&credit.role).any(|role| base_role(role) == COMPOSED_BY)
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
