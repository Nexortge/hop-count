//! Phase B, building: read the intermediate file, apply the rules and write
//! the network.
//!
//! The role table decides what each credit makes of an artist on a track:
//! main artist, guest, producer, member or nothing. Then, per track:
//! - every guest is connected to every main artist (feature);
//! - guests among each other, and main artists among each other, only if
//!   the track has at most three artists; otherwise the connection is kept
//!   with a flag but not used for paths;
//! - every producer and member is connected to every main artist.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use graph::{Evidence, Kind, NetworkBuilder};

use crate::raw::{RawCredit, RawRecord, RawRelease, RawTrack, read_raw};
use crate::role_table::{JoinKind, RoleKind, RoleTable, normalize_join};
use crate::roles::{Tally, base_role, split_roles};

/// File name of the overview of roles that are not in the role table, in
/// the build directory.
pub const UNCLASSIFIED_ROLES_FILE: &str = "unclassified-roles.tsv";
/// File name of the overview of joins that are not in the role table, in
/// the build directory.
pub const UNCLASSIFIED_JOINS_FILE: &str = "unclassified-joins.tsv";

/// What phase B has built.
#[derive(Debug, Default, Clone, Copy)]
pub struct BuildSummary {
    pub artists: usize,
    /// Connections a path can use.
    pub connections: usize,
    /// Connections only on tracks with more than three artists, kept with a
    /// flag but not used for paths.
    pub large_track_connections: usize,
    /// Number of different base roles not in the role table.
    pub unclassified_roles: usize,
    /// Number of different joins not in the role table.
    pub unclassified_joins: usize,
}

/// Builds the network from the intermediate file in `build_dir` with the
/// rules of `role_table`, and stores it there, together with the overviews
/// of unclassified roles and joins.
pub fn build_network(build_dir: &Path, role_table: &RoleTable) -> anyhow::Result<BuildSummary> {
    let raw_path = build_dir.join(crate::raw::RAW_FILE);
    let mut builder = NetworkBuilder::new();
    let mut rules = Rules::new(role_table);
    read_raw(&raw_path, |record| {
        match record {
            RawRecord::Artist(artist) => builder.add_artist(artist.id, &artist.name),
            RawRecord::Master(_) => {}
            RawRecord::Release(release) => rules.connect(&mut builder, &release),
        }
        Ok(())
    })?;

    let network = builder.build();
    network.save(&build_dir.join(graph::NETWORK_FILE))?;
    rules
        .unclassified_roles
        .write_tsv(&build_dir.join(UNCLASSIFIED_ROLES_FILE), "role")?;
    rules
        .unclassified_joins
        .write_tsv(&build_dir.join(UNCLASSIFIED_JOINS_FILE), "join")?;
    Ok(BuildSummary {
        artists: network.artist_count(),
        connections: network.connection_count(),
        large_track_connections: network.large_track_connection_count(),
        unclassified_roles: rules.unclassified_roles.len(),
        unclassified_joins: rules.unclassified_joins.len(),
    })
}

/// The part an artist plays on a track.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Main,
    Guest,
    Producer,
    Member,
}

/// An artist on a track, with the credit as printed on the record.
#[derive(Clone, Debug)]
struct Credited<'a> {
    id: u32,
    name: &'a str,
    part: Part,
    credit: &'a str,
}

struct Rules<'a> {
    table: &'a RoleTable,
    /// Base roles not in the table, counted per credit.
    unclassified_roles: Tally,
    /// Normalized joins not in the table, counted per artist after the join.
    unclassified_joins: Tally,
}

impl<'a> Rules<'a> {
    fn new(table: &'a RoleTable) -> Self {
        Rules {
            table,
            unclassified_roles: Tally::default(),
            unclassified_joins: Tally::default(),
        }
    }

    /// Connects the artists of one release: first per track, then at
    /// release level for the credits that are not for particular tracks.
    fn connect(&mut self, builder: &mut NetworkBuilder, release: &RawRelease) {
        let release_cast = self.main_artists(&release.artists);
        let mut track_casts = Vec::with_capacity(release.tracks.len());
        for track in &release.tracks {
            let mut cast = if track.artists.is_empty() {
                release_cast.clone()
            } else {
                self.main_artists(&track.artists)
            };
            for credit in &track.extra_artists {
                cast.extend(self.extra_artist(credit));
            }
            track_casts.push(cast);
        }

        // A release credit with `tracks` is for those tracks; otherwise it
        // is for the release as a whole.
        let mut release_extras = Vec::new();
        for credit in &release.extra_artists {
            let credited = self.extra_artist(credit);
            let tracks = credit
                .tracks
                .as_deref()
                .and_then(|tracks| track_indexes(tracks, &release.tracks));
            match tracks {
                Some(tracks) => {
                    for track in tracks {
                        track_casts[track].extend(credited.iter().cloned());
                    }
                }
                None => release_extras.extend(credited),
            }
        }

        // Track credits go first: a pair already connected on a track of
        // this release is not connected again at release level.
        let mut on_tracks = HashSet::new();
        for (track, cast) in release.tracks.iter().zip(&track_casts) {
            let evidence = Evidence {
                title: track.title.clone(),
                credit: String::new(),
                album: Some(release.title.clone()),
                year: release.year,
            };
            for pair in pairs(cast, Level::Track) {
                if pair.used {
                    on_tracks.insert(pair.key());
                }
                pair.add_to(builder, &evidence);
            }
        }
        let mut cast = release_cast;
        cast.extend(release_extras);
        let evidence = Evidence {
            title: release.title.clone(),
            credit: String::new(),
            album: None,
            year: release.year,
        };
        for pair in pairs(&cast, Level::Release) {
            if !on_tracks.contains(&pair.key()) {
                pair.add_to(builder, &evidence);
            }
        }
    }

    /// The main artists of a track or release, with the part their join
    /// gives them. Artists after a discard join are left out.
    fn main_artists<'c>(&mut self, credits: &'c [RawCredit]) -> Vec<Credited<'c>> {
        let mut cast = Vec::new();
        let mut part = Some(Part::Main);
        let mut credit_text = "";
        for (index, credit) in credits.iter().enumerate() {
            if index > 0 {
                let join = credits[index - 1].join.as_deref().unwrap_or_default();
                credit_text = join.trim();
                let kind = self.table.join(join).unwrap_or_else(|| {
                    self.unclassified_joins.add(&normalize_join(join));
                    JoinKind::Main
                });
                match kind {
                    JoinKind::Main => {}
                    JoinKind::Guest => part = Some(Part::Guest),
                    JoinKind::Production => part = Some(Part::Producer),
                    JoinKind::Discard => part = None,
                }
            }
            if let Some(part) = part {
                cast.push(Credited {
                    id: credit.artist,
                    name: &credit.name,
                    part,
                    credit: credit_text,
                });
            }
        }
        cast
    }

    /// What the roles of an extra artist (a credit with a role) make of
    /// them: one entry per role that counts.
    fn extra_artist<'c>(&mut self, credit: &'c RawCredit) -> Vec<Credited<'c>> {
        let mut cast = Vec::new();
        for role in split_roles(&credit.role) {
            let part = match self.table.role(role) {
                Some(RoleKind::Feature) => Part::Guest,
                Some(RoleKind::Production) => Part::Producer,
                Some(RoleKind::Member) => Part::Member,
                Some(RoleKind::Discard) => continue,
                None => {
                    self.unclassified_roles.add(&base_role(role));
                    continue;
                }
            };
            cast.push(Credited {
                id: credit.artist,
                name: &credit.name,
                part,
                credit: role,
            });
        }
        cast
    }
}

/// Where a cast of artists is credited.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Track,
    /// The release as a whole: main artists are not connected among each
    /// other here, only on the tracks they share.
    Release,
}

/// Two artists to connect.
struct Pair<'a> {
    a: (u32, &'a str),
    b: (u32, &'a str),
    kind: Kind,
    /// How `b` is credited.
    credit: &'a str,
    /// False for a pair that only shares a track with more than three artists.
    used: bool,
}

impl Pair<'_> {
    fn key(&self) -> (u32, u32) {
        (self.a.0.min(self.b.0), self.a.0.max(self.b.0))
    }

    fn add_to(&self, builder: &mut NetworkBuilder, evidence: &Evidence) {
        let evidence = Evidence {
            credit: self.credit.to_owned(),
            ..evidence.clone()
        };
        if self.used {
            builder.connect(self.a, self.b, self.kind, evidence);
        } else {
            builder.connect_on_large_track(self.a, self.b, self.kind, evidence);
        }
    }
}

/// The pairs to connect in one cast, each pair once:
/// - every guest with every main artist (feature);
/// - guests among each other, and on a track main artists among each other,
///   used only if there are at most three artists;
/// - every producer and member with every main artist.
fn pairs<'c>(cast: &[Credited<'c>], level: Level) -> Vec<Pair<'c>> {
    let with_part = |part| cast.iter().filter(move |artist| artist.part == part);
    let mut artists: Vec<u32> = cast
        .iter()
        .filter(|artist| matches!(artist.part, Part::Main | Part::Guest))
        .map(|artist| artist.id)
        .collect();
    artists.sort_unstable();
    artists.dedup();
    let small = artists.len() <= 3;

    let mut pairs: Vec<Pair> = Vec::new();
    let mut index: HashMap<(u32, u32), usize> = HashMap::new();
    let mut add = |a: &Credited<'c>, b: &Credited<'c>, kind, used| {
        if a.id == b.id {
            return;
        }
        let pair = Pair {
            a: (a.id, a.name),
            b: (b.id, b.name),
            kind,
            credit: b.credit,
            used,
        };
        match index.get(&pair.key()) {
            // The first way the two are connected wins, unless only that
            // one is on a large track.
            Some(&at) => {
                if used && !pairs[at].used {
                    pairs[at] = pair;
                }
            }
            None => {
                index.insert(pair.key(), pairs.len());
                pairs.push(pair);
            }
        }
    };

    for (part, kind) in [
        (Part::Guest, Kind::Feature),
        (Part::Producer, Kind::Production),
        (Part::Member, Kind::Member),
    ] {
        for other in with_part(part) {
            for main in with_part(Part::Main) {
                add(main, other, kind, true);
            }
        }
    }
    let mut groups = vec![Part::Guest];
    if level == Level::Track {
        groups.push(Part::Main);
    }
    for part in groups {
        let group: Vec<_> = with_part(part).collect();
        for (at, a) in group.iter().enumerate() {
            for b in &group[at + 1..] {
                add(a, b, Kind::Feature, small);
            }
        }
    }
    pairs
}

/// Which tracks a release credit with `tracks` is for, such as "A1, B2" or
/// "A1 to A3", as indexes into `tracks`; `None` if none of them is found.
fn track_indexes(spec: &str, tracks: &[RawTrack]) -> Option<Vec<usize>> {
    let find = |position: &str| {
        let position = position.trim();
        tracks
            .iter()
            .position(|track| track.position.trim().eq_ignore_ascii_case(position))
    };
    let mut indexes = Vec::new();
    for part in spec
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        // `to_ascii_lowercase` keeps byte offsets, so `at` is valid in `part`.
        match part.to_ascii_lowercase().find(" to ") {
            Some(at) => {
                if let (Some(from), Some(to)) = (find(&part[..at]), find(&part[at + 4..])) {
                    indexes.extend(from.min(to)..=from.max(to));
                }
            }
            None => indexes.extend(find(part)),
        }
    }
    indexes.sort_unstable();
    indexes.dedup();
    (!indexes.is_empty()).then_some(indexes)
}
