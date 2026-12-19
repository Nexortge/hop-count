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
//!
//! Before that, the artists come in from the artists dump (see
//! [`crate::artists`]): aliases are merged, and members are connected with
//! their group.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use graph::{
    CreditLine, CreditedAs, DiscogsId, Evidence, Kind, Memory, NetworkBuilder, PROOFS_FILE, Proofs,
    TrackId,
};

use crate::artists::{AliasClusters, ArtistsDump, display_name};
use crate::composers::{CLASSICAL_COMPOSERS_FILE, ComposerCount, Composers};
use crate::filters;
use crate::raw::{RawCredit, RawMaster, RawRecord, RawRelease, RawTrack, read_raw};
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
    /// Connections a path can use, and of those, how many of each kind.
    pub connections: usize,
    pub feature_connections: usize,
    pub production_connections: usize,
    pub member_connections: usize,
    /// Connections only on tracks with more than three artists, kept with a
    /// flag but not used for paths.
    pub large_track_connections: usize,
    /// Number of different base roles not in the role table.
    pub unclassified_roles: usize,
    /// Number of different joins not in the role table.
    pub unclassified_joins: usize,
    /// Number of clusters of aliases merged into one artist.
    pub alias_clusters: usize,
    /// Number of aliases in the largest such cluster.
    pub largest_alias_cluster: usize,
    /// Releases that make no connections: Various Artists compilations and
    /// unofficial releases.
    pub releases_left_out: usize,
    /// Composers left out of a classical release they only composed,
    /// counted once per release.
    pub composers_left_out: usize,
    /// Artists that count as a composer on every classical release, also
    /// where they are not credited "Composed By".
    pub classical_composers: usize,
    /// How much memory the network takes once the server loads it.
    pub memory: Memory,
}

/// Builds the network from the intermediate file in `build_dir` with the
/// rules of `role_table`, and stores it there, together with the proof
/// tracks and the overviews of unclassified roles and joins and of
/// classical composers.
pub fn build_network(build_dir: &Path, role_table: &RoleTable) -> anyhow::Result<BuildSummary> {
    let raw_path = build_dir.join(crate::raw::RAW_FILE);
    let clusters = AliasClusters::read(&raw_path)?;
    // A first round over the masters and releases: who is a composer, and
    // the year and how well known each master is.
    let mut composer_count = ComposerCount::default();
    let mut masters = Masters::default();
    read_raw(&raw_path, |record| {
        match record {
            RawRecord::Master(master) => masters.add_master(&master),
            RawRecord::Release(release) => {
                composer_count.add(&release, role_table);
                masters.add_release(&release);
            }
            RawRecord::Artist(_) => {}
        }
        Ok(())
    })?;
    let composers = composer_count.finish(&build_dir.join(CLASSICAL_COMPOSERS_FILE))?;

    let mut builder = NetworkBuilder::new();
    let mut artists = ArtistsDump::new(&clusters);
    let mut rules = Rules::new(role_table, &clusters, &composers, &masters);
    // Phase A writes the artists first; members are connected once they
    // are all in.
    let mut members_connected = false;
    let mut releases_left_out = 0;
    read_raw(&raw_path, |record| {
        if let RawRecord::Artist(artist) = record {
            artists.add(&mut builder, artist);
            return Ok(());
        }
        if !members_connected {
            artists.connect_members(&mut builder);
            members_connected = true;
        }
        if let RawRecord::Release(release) = record {
            if filters::makes_connections(&release) {
                artists.count_release(&release);
                rules.connect(&mut builder, &release);
                let year = masters.year_of(&release);
                count_music_made(&mut builder, &clusters, role_table, &release, year);
            } else {
                releases_left_out += 1;
            }
        }
        Ok(())
    })?;
    if !members_connected {
        artists.connect_members(&mut builder);
    }
    artists.finish(&mut builder);

    let (network, proofs) = builder.build();
    network.save(&build_dir.join(graph::NETWORK_FILE))?;
    Proofs::write(&build_dir.join(PROOFS_FILE), proofs)?;
    rules
        .unclassified_roles
        .write_tsv(&build_dir.join(UNCLASSIFIED_ROLES_FILE), "role")?;
    rules
        .unclassified_joins
        .write_tsv(&build_dir.join(UNCLASSIFIED_JOINS_FILE), "join")?;
    Ok(BuildSummary {
        artists: network.artist_count(),
        connections: network.connection_count(),
        feature_connections: network.connection_count_of(Kind::Feature),
        production_connections: network.connection_count_of(Kind::Production),
        member_connections: network.connection_count_of(Kind::Member),
        large_track_connections: network.large_track_connection_count(),
        unclassified_roles: rules.unclassified_roles.len(),
        unclassified_joins: rules.unclassified_joins.len(),
        alias_clusters: clusters.count,
        largest_alias_cluster: clusters.largest,
        releases_left_out,
        composers_left_out: rules.composers_left_out,
        classical_composers: composers.len(),
        memory: network.memory(),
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
    /// The id the artist is added under (see [`AliasClusters::key`]).
    id: DiscogsId,
    name: &'a str,
    /// The name as printed on the record: the name variation if there is
    /// one, otherwise the name; without a Discogs suffix such as "(2)".
    printed: &'a str,
    part: Part,
    credit: &'a str,
    /// For a merged alias: its own id and name.
    alias: Option<(DiscogsId, &'a str)>,
}

impl<'a> Credited<'a> {
    fn new(clusters: &AliasClusters, credit: &'a RawCredit, part: Part, text: &'a str) -> Self {
        let name = display_name(&credit.name);
        Credited {
            id: clusters.key(credit.artist),
            name,
            printed: credit.anv.as_deref().map_or(name, display_name),
            part,
            credit: text,
            alias: clusters
                .is_merged(credit.artist)
                .then_some((credit.artist, name)),
        }
    }
}

struct Rules<'a> {
    table: &'a RoleTable,
    clusters: &'a AliasClusters,
    composers: &'a Composers,
    masters: &'a Masters,
    /// Base roles not in the table, counted per credit.
    unclassified_roles: Tally,
    /// Normalized joins not in the table, counted per artist after the join.
    unclassified_joins: Tally,
    /// See [`BuildSummary::composers_left_out`].
    composers_left_out: usize,
}

impl<'a> Rules<'a> {
    fn new(
        table: &'a RoleTable,
        clusters: &'a AliasClusters,
        composers: &'a Composers,
        masters: &'a Masters,
    ) -> Self {
        Rules {
            table,
            clusters,
            composers,
            masters,
            unclassified_roles: Tally::default(),
            unclassified_joins: Tally::default(),
            composers_left_out: 0,
        }
    }

    /// Connects the artists of one release: first per track, then at
    /// release level for the credits that are not for particular tracks.
    fn connect(&mut self, builder: &mut NetworkBuilder, release: &RawRelease) {
        let mut release_cast = self.main_artists(&release.artists);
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

        // A composer who only composed a classical release has no part in it.
        let left_out: HashSet<DiscogsId> =
            filters::composers_left_out(release, self.table, self.composers)
                .into_iter()
                .map(|artist| self.clusters.key(artist))
                .collect();
        self.composers_left_out += left_out.len();
        if !left_out.is_empty() {
            let casts = [&mut release_cast, &mut release_extras];
            for cast in casts.into_iter().chain(&mut track_casts) {
                cast.retain(|artist| !left_out.contains(&artist.id));
            }
        }

        // Track credits go first: a pair already connected on a track of
        // this release is not connected again at release level.
        let work = Work::of(release);
        let releases = self.masters.releases_of(release);
        let mut on_tracks = HashSet::new();
        for (track, cast) in release.tracks.iter().zip(&track_casts) {
            let track_id = work.track(&track.title);
            let evidence = Evidence {
                title: track.title.clone(),
                credits: credit_lines(cast),
                album: Some(release.title.clone()),
                year: release.year,
                master: release.master,
                release: Some(release.id),
                master_releases: releases,
                credited_as: Vec::new(),
            };
            for pair in pairs(cast, Level::Track) {
                if pair.used {
                    on_tracks.insert(pair.key());
                }
                pair.add_to(builder, &evidence, track_id);
            }
        }
        let mut cast = release_cast;
        cast.extend(release_extras);
        let evidence = Evidence {
            title: release.title.clone(),
            credits: credit_lines(&cast),
            album: None,
            year: release.year,
            master: release.master,
            release: Some(release.id),
            master_releases: releases,
            credited_as: Vec::new(),
        };
        let whole = work.whole();
        for pair in pairs(&cast, Level::Release) {
            if !on_tracks.contains(&pair.key()) {
                pair.add_to(builder, &evidence, whole);
            }
        }
    }

    /// The main artists of a track or release, with the part their join
    /// gives them. Artists after a discard join, and placeholders, are left
    /// out.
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
            if let Some(part) = part
                && !filters::is_placeholder(credit.artist)
            {
                cast.push(Credited::new(self.clusters, credit, part, credit_text));
            }
        }
        cast
    }

    /// What the roles of an extra artist (a credit with a role) make of
    /// them: one entry per role that counts; nothing for a placeholder.
    fn extra_artist<'c>(&mut self, credit: &'c RawCredit) -> Vec<Credited<'c>> {
        let mut cast = Vec::new();
        if filters::is_placeholder(credit.artist) {
            return cast;
        }
        for role in split_roles(&credit.role) {
            let part = match self.table.role(role) {
                Some(RoleKind::Feature) => Part::Guest,
                Some(RoleKind::Production) => Part::Producer,
                Some(RoleKind::Member) => Part::Member,
                Some(RoleKind::Performing | RoleKind::Discard) => continue,
                None => {
                    self.unclassified_roles.add(&base_role(role));
                    continue;
                }
            };
            cast.push(Credited::new(self.clusters, credit, part, role));
        }
        cast
    }
}

/// Counts the release, with the year it first came out, once for every
/// artist who made music on it: for the detail line that tells namesakes
/// apart. That is a main artist, or an extra artist with a role that is not
/// discarded (feature, production, member or performing). Writers and the
/// like don't count: Discogs often links a writer to the wrong artist of
/// the same name (Ervin Drake's songs to Drake, the rapper).
fn count_music_made(
    builder: &mut NetworkBuilder,
    clusters: &AliasClusters,
    table: &RoleTable,
    release: &RawRelease,
    year: Option<u16>,
) {
    let main = release
        .artists
        .iter()
        .chain(release.tracks.iter().flat_map(|track| &track.artists));
    let made_music = |credit: &&RawCredit| {
        split_roles(&credit.role)
            .any(|role| !matches!(table.role(role), Some(RoleKind::Discard) | None))
    };
    let extra = release
        .extra_artists
        .iter()
        .chain(release.tracks.iter().flat_map(|track| &track.extra_artists))
        .filter(made_music);
    let mut counted = HashSet::new();
    for credit in main.chain(extra) {
        let artist = clusters.key(credit.artist);
        if counted.insert(artist) {
            builder.add_release(artist, year);
        }
    }
}

/// Per master: how many releases it has, which tells how well known its
/// tracks are, and the year it first came out.
#[derive(Default)]
struct Masters {
    releases: HashMap<u32, u32>,
    years: HashMap<u32, u16>,
}

impl Masters {
    fn add_master(&mut self, master: &RawMaster) {
        if let Some(year) = master.year {
            self.years.insert(master.id, year);
        }
    }

    fn add_release(&mut self, release: &RawRelease) {
        if let Some(master) = release.master {
            *self.releases.entry(master).or_default() += 1;
        }
    }

    /// The year the music of this release first came out: that of its
    /// master, so that a reissue counts as the original; otherwise its own.
    fn year_of(&self, release: &RawRelease) -> Option<u16> {
        release
            .master
            .and_then(|master| self.years.get(&master).copied())
            .or(release.year)
    }

    /// The number of releases of the master of this release; 1 if it has
    /// no master.
    fn releases_of(&self, release: &RawRelease) -> u32 {
        release
            .master
            .and_then(|master| self.releases.get(&master).copied())
            .unwrap_or(1)
    }
}

/// The work a release is a version of: its master, or the release itself if
/// it has no master. Versions of the same track share it.
#[derive(Hash, Clone, Copy)]
enum Work {
    Master(u32),
    Release(u32),
}

impl Work {
    fn of(release: &RawRelease) -> Self {
        release
            .master
            .map_or(Work::Release(release.id), Work::Master)
    }

    /// The track of this work with this title, compared without case and
    /// extra spaces.
    fn track(self, title: &str) -> TrackId {
        let mut hasher = self.hasher(Level::Track);
        for word in title.split_whitespace() {
            word.to_lowercase().hash(&mut hasher);
        }
        hasher.finish()
    }

    /// The work as a whole, for credits on the release rather than on a
    /// track: an album producer counts as one track made together.
    fn whole(self) -> TrackId {
        self.hasher(Level::Release).finish()
    }

    fn hasher(self, level: Level) -> DefaultHasher {
        let mut hasher = DefaultHasher::new();
        (self, level).hash(&mut hasher);
        hasher
    }
}

/// Where a cast of artists is credited.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Level {
    Track,
    /// The release as a whole: main artists are not connected among each
    /// other here, only on the tracks they share.
    Release,
}

/// Two artists to connect.
struct Pair<'a> {
    a: (DiscogsId, &'a str),
    b: (DiscogsId, &'a str),
    /// The aliases `a` and `b` were credited under, if merged.
    aliases: [Option<(DiscogsId, &'a str)>; 2],
    kind: Kind,
    /// False for a pair that only shares a track with more than three artists.
    used: bool,
}

impl Pair<'_> {
    fn key(&self) -> (u32, u32) {
        (self.a.0.min(self.b.0), self.a.0.max(self.b.0))
    }

    fn add_to(&self, builder: &mut NetworkBuilder, evidence: &Evidence, track: TrackId) {
        let evidence = Evidence {
            credited_as: self
                .aliases
                .iter()
                .flatten()
                .map(|&(id, name)| CreditedAs {
                    id,
                    name: name.to_owned(),
                })
                .collect(),
            ..evidence.clone()
        };
        if self.used {
            builder.connect(self.a, self.b, self.kind, evidence, track);
        } else {
            builder.connect_on_large_track(self.a, self.b, self.kind, evidence, track);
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
            aliases: [a.alias, b.alias],
            kind,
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

/// The credits of a cast, a line per role, as shown under the title of its
/// proof track: the main artists without a role, then "Featuring",
/// "Produced by" and "Co-produced by", then a line per other role (that of a
/// member). Each artist once per line, in the order of Discogs; a role
/// without artists gets no line. Mixing, mastering and the like are not in
/// the cast, so not in the credits.
fn credit_lines(cast: &[Credited]) -> Arc<[CreditLine]> {
    let mut lines: Vec<(Label, Vec<DiscogsId>, Vec<String>)> = Vec::new();
    for artist in cast {
        let label = Label::of(artist);
        let at = match lines.iter().position(|(other, ..)| *other == label) {
            Some(at) => at,
            None => {
                lines.push((label, Vec::new(), Vec::new()));
                lines.len() - 1
            }
        };
        let (_, ids, names) = &mut lines[at];
        if !ids.contains(&artist.id) {
            ids.push(artist.id);
            names.push(artist.printed.to_owned());
        }
    }
    // Stable: lines of other roles keep the order of Discogs.
    lines.sort_by_key(|(label, ..)| label.rank());
    lines
        .into_iter()
        .map(|(label, _, names)| CreditLine {
            role: label.role().map(str::to_owned),
            names,
        })
        .collect()
}

/// The role a line of credits is labelled with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Label<'a> {
    Main,
    Featuring,
    ProducedBy,
    CoProducedBy,
    /// Any other role, as printed on the record.
    Other(&'a str),
}

impl<'a> Label<'a> {
    fn of(artist: &Credited<'a>) -> Self {
        match artist.part {
            Part::Main => Label::Main,
            Part::Guest => Label::Featuring,
            Part::Producer if is_co_producer(artist.credit) => Label::CoProducedBy,
            Part::Producer => Label::ProducedBy,
            Part::Member => Label::Other(artist.credit),
        }
    }

    fn role(self) -> Option<&'a str> {
        match self {
            Label::Main => None,
            Label::Featuring => Some("Featuring"),
            Label::ProducedBy => Some("Produced by"),
            Label::CoProducedBy => Some("Co-produced by"),
            Label::Other(role) => Some(role),
        }
    }

    /// Where the line goes: in the order of the variants.
    fn rank(self) -> u8 {
        match self {
            Label::Main => 0,
            Label::Featuring => 1,
            Label::ProducedBy => 2,
            Label::CoProducedBy => 3,
            Label::Other(_) => 4,
        }
    }
}

/// Whether a production role is that of a co-producer, such as
/// "Co-producer" or "Producer [Co-producer]".
fn is_co_producer(role: &str) -> bool {
    let role = role.to_lowercase();
    ["co-produc", "co produc", "coproduc"]
        .iter()
        .any(|word| role.contains(word))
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
