//! The survey: a report on the intermediate file that answers the questions
//! the rules of phase B depend on. How does Discogs credit composers on
//! classical releases? Are leaks recognisable? Where are features credited?
//! Do alias links tie groups, or several people sharing one name, together?
//!
//! It only reads the intermediate file, so it can be run again (for a new
//! month of dumps) without reading the dumps.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::Context;

use crate::raw::{RAW_FILE, RawArtist, RawCredit, RawRecord, RawRelease, read_raw};
use crate::roles::{
    RELEASE_BASE_ROLES_FILE, TRACK_BASE_ROLES_FILE, Tally, base_role, qualifiers, split_roles,
};

/// File name of the survey in the build directory.
pub const SURVEY_FILE: &str = "survey.md";

/// Discogs' artist "Various" (Various Artists compilations).
const VARIOUS: u32 = 194;

/// How many examples each question gets.
const EXAMPLES: usize = 8;

/// Reads the intermediate file in `build_dir` and writes the survey next to
/// it, plus the full count by base role per level. Returns the path of the
/// survey.
pub fn write_survey(build_dir: &Path) -> anyhow::Result<PathBuf> {
    let mut survey = Survey::default();
    read_raw(&build_dir.join(RAW_FILE), |record| {
        match record {
            RawRecord::Artist(artist) => survey.artists.push(artist),
            RawRecord::Master(_) => survey.masters += 1,
            RawRecord::Release(release) => survey.add_release(&release),
        }
        Ok(())
    })?;

    survey
        .track_roles
        .base
        .tally
        .write_tsv(&build_dir.join(TRACK_BASE_ROLES_FILE), "base role")?;
    survey
        .release_roles
        .base
        .tally
        .write_tsv(&build_dir.join(RELEASE_BASE_ROLES_FILE), "base role")?;

    let path = build_dir.join(SURVEY_FILE);
    std::fs::write(&path, survey.report())
        .with_context(|| format!("cannot write {}", path.display()))?;
    Ok(path)
}

#[derive(Default)]
struct Survey {
    artists: Vec<RawArtist>,
    masters: u64,
    releases: u64,
    various: u64,
    features: Features,
    classical: Classical,
    composer_main_by_genre: Counter,
    unofficial: Unofficial,
    track_roles: BaseRoles,
    release_roles: BaseRoles,
}

impl Survey {
    fn add_release(&mut self, release: &RawRelease) {
        self.releases += 1;
        if release
            .artists
            .iter()
            .any(|credit| credit.artist == VARIOUS)
        {
            self.various += 1;
        }
        for credit in &release.extra_artists {
            self.release_roles.add(&credit.role);
        }
        for track in &release.tracks {
            for credit in &track.extra_artists {
                self.track_roles.add(&credit.role);
            }
        }
        self.features.add(release);
        self.unofficial.add(release);

        let composers = composers(release);
        let main_artists = main_artists(release);
        let composer_is_main = main_artists.iter().any(|id| composers.contains(id));
        if composer_is_main {
            for genre in &release.genres {
                self.composer_main_by_genre.add(genre);
            }
        }
        if release.genres.iter().any(|genre| genre == "Classical") {
            let place = if composer_is_main {
                let performs = all_extra_artists(release)
                    .filter(|credit| {
                        composers.contains(&credit.artist) && main_artists.contains(&credit.artist)
                    })
                    .any(|credit| split_roles(&credit.role).any(is_performing));
                if performs {
                    ComposerPlace::MainAndPerforming
                } else {
                    ComposerPlace::MainOnly
                }
            } else if !composers.is_empty() {
                ComposerPlace::OnlyCredited
            } else {
                ComposerPlace::Absent
            };
            self.classical.add(release, place, main_artists.len());
        }
    }

    fn report(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Survey of the Discogs dumps\n");
        let _ = writeln!(
            out,
            "{} artists, {} masters, {} releases. {} releases have the main artist \
             Various (id {VARIOUS}).\n",
            self.artists.len(),
            self.masters,
            self.releases,
            self.various,
        );
        self.features.report(&mut out);
        self.classical
            .report(&mut out, &self.composer_main_by_genre);
        self.unofficial.report(&mut out);
        aliases_report(&self.artists, &mut out);
        let _ = writeln!(out, "## Roles\n");
        let _ = writeln!(
            out,
            "Base role = the role without its addition in brackets, in lower case. \
             The full counts are in `roles-track-base.tsv` and `roles-release-base.tsv`, \
             and as written in `roles-track.tsv` and `roles-release.tsv`.\n"
        );
        self.track_roles.report("Track level", &mut out);
        self.release_roles.report("Release level", &mut out);
        out
    }
}

// ---------------------------------------------------------------- features

#[derive(Default)]
struct Features {
    /// "Featuring" credits (also "Vocals [Featuring]") on tracks.
    track_credits: u64,
    /// The same at release level, for specific tracks (`<tracks>` given).
    release_credits_for_tracks: u64,
    /// The same at release level, for the whole release.
    release_credits_whole: u64,
    /// Joins between main artists of a track, such as "Feat." or "&".
    track_joins: Counter,
    /// Joins between main artists of a release.
    release_joins: Counter,
    /// Featured artists named only by a join ("A Feat. B") on the track,
    /// without a Featuring credit for B on that track.
    join_only_track_features: u64,
    releases_with_features: u64,
    releases_with_track_features: u64,
    releases_with_release_level_features_only: u64,
    release_level_only_examples: Vec<String>,
    join_only_examples: Vec<String>,
}

impl Features {
    fn add(&mut self, release: &RawRelease) {
        let mut on_tracks = false;
        let mut on_release = false;

        for credit in &release.extra_artists {
            if is_featuring(&credit.role) {
                on_release = true;
                if credit.tracks.is_some() {
                    self.release_credits_for_tracks += 1;
                } else {
                    self.release_credits_whole += 1;
                }
            }
        }
        add_joins(&release.artists, &mut self.release_joins);
        if feat_join_artists(&release.artists).next().is_some() {
            on_release = true;
        }

        for track in &release.tracks {
            let featured: HashSet<u32> = track
                .extra_artists
                .iter()
                .filter(|credit| is_featuring(&credit.role))
                .map(|credit| credit.artist)
                .collect();
            self.track_credits += featured.len() as u64;
            add_joins(&track.artists, &mut self.track_joins);
            let mut join_only = feat_join_artists(&track.artists)
                .filter(|credit| !featured.contains(&credit.artist))
                .peekable();
            if join_only.peek().is_some() && self.join_only_examples.len() < EXAMPLES {
                self.join_only_examples.push(format!(
                    "{} — {}",
                    release_ref(release),
                    track_line(&track.artists, &track.title)
                ));
            }
            self.join_only_track_features += join_only.count() as u64;
            if !featured.is_empty() || feat_join_artists(&track.artists).next().is_some() {
                on_tracks = true;
            }
        }

        if on_tracks || on_release {
            self.releases_with_features += 1;
        }
        if on_tracks {
            self.releases_with_track_features += 1;
        }
        if on_release && !on_tracks {
            self.releases_with_release_level_features_only += 1;
            if self.release_level_only_examples.len() < EXAMPLES {
                let guests: Vec<_> = release
                    .extra_artists
                    .iter()
                    .filter(|credit| is_featuring(&credit.role))
                    .map(|credit| match &credit.tracks {
                        Some(tracks) => {
                            format!("{} ({}, tracks {tracks})", credit.name, credit.role)
                        }
                        None => format!("{} ({})", credit.name, credit.role),
                    })
                    .collect();
                self.release_level_only_examples.push(format!(
                    "{}: {}",
                    release_ref(release),
                    if guests.is_empty() {
                        credit_line(&release.artists)
                    } else {
                        guests.join("; ")
                    }
                ));
            }
        }
    }

    fn report(&self, out: &mut String) {
        let _ = writeln!(out, "## Features: on tracks or at release level?\n");
        let _ = writeln!(
            out,
            "A feature is a credit with the role Featuring, or with Featuring in brackets \
             (\"Vocals [Featuring]\"), or a main artist after a join such as \"Feat.\".\n"
        );
        let _ = writeln!(out, "| | count |\n|---|---:|");
        let _ = writeln!(
            out,
            "| Featuring credits on tracks | {} |",
            self.track_credits
        );
        let _ = writeln!(
            out,
            "| Featuring credits at release level, for specific tracks | {} |",
            self.release_credits_for_tracks
        );
        let _ = writeln!(
            out,
            "| Featuring credits at release level, for the whole release | {} |",
            self.release_credits_whole
        );
        let _ = writeln!(
            out,
            "| Featured artists only as a track main artist after a feat join | {} |",
            self.join_only_track_features
        );
        let _ = writeln!(
            out,
            "| Releases with any feature | {} |",
            self.releases_with_features
        );
        let _ = writeln!(
            out,
            "| … of which with a feature on a track | {} |",
            self.releases_with_track_features
        );
        let _ = writeln!(
            out,
            "| … of which only at release level | {} |\n",
            self.releases_with_release_level_features_only
        );
        examples(
            out,
            "Releases with features only at release level",
            &self.release_level_only_examples,
        );
        examples(
            out,
            "Tracks where the featured artist is only a main artist after a feat join",
            &self.join_only_examples,
        );
        self.track_joins
            .report(out, "Joins between the main artists of a track", 25);
        self.release_joins
            .report(out, "Joins between the main artists of a release", 25);
    }
}

fn add_joins(artists: &[RawCredit], joins: &mut Counter) {
    // The join of the last artist is meaningless (and usually absent).
    for credit in artists.iter().take(artists.len().saturating_sub(1)) {
        joins.add(credit.join.as_deref().unwrap_or("(none)"));
    }
}

/// The main artists that come after a feat-like join.
fn feat_join_artists(artists: &[RawCredit]) -> impl Iterator<Item = &RawCredit> {
    artists
        .windows(2)
        .filter(|pair| pair[0].join.as_deref().is_some_and(is_feat_join))
        .map(|pair| &pair[1])
}

fn is_feat_join(join: &str) -> bool {
    let join = join.trim().trim_end_matches(['.', ':']).to_lowercase();
    matches!(
        join.as_str(),
        "feat" | "featuring" | "ft" | "f/" | "feat/" | "w/"
    )
}

/// Whether a role list contains a featuring role.
fn is_featuring(roles: &str) -> bool {
    split_roles(roles)
        .any(|role| base_role(role) == "featuring" || qualifiers(role).any(|q| q == "featuring"))
}

// --------------------------------------------------------------- classical

/// Where the composer of a classical release is credited.
#[derive(Clone, Copy)]
enum ComposerPlace {
    /// A composer is a main artist and also performs on the release
    /// (conducts, plays, sings): Stockhausen conducting his own work.
    MainAndPerforming,
    /// A composer is a main artist but only composed: Mozart.
    MainOnly,
    /// "Composed By" credits, but no composer is a main artist.
    OnlyCredited,
    /// No "Composed By" credit at all.
    Absent,
}

impl ComposerPlace {
    /// All places, in the order of [`Classical::places`].
    const ALL: [ComposerPlace; 4] = [
        ComposerPlace::MainAndPerforming,
        ComposerPlace::MainOnly,
        ComposerPlace::OnlyCredited,
        ComposerPlace::Absent,
    ];

    fn label(self) -> &'static str {
        match self {
            ComposerPlace::MainAndPerforming => {
                "A composer is a main artist and also performs (conducts, plays, sings)"
            }
            ComposerPlace::MainOnly => "A composer is a main artist and only composed",
            ComposerPlace::OnlyCredited => {
                "\"Composed By\" credits, but no composer is a main artist"
            }
            ComposerPlace::Absent => "No \"Composed By\" credit",
        }
    }
}

#[derive(Default)]
struct Classical {
    releases: u64,
    /// Per [`ComposerPlace`], in its order: count and examples.
    places: [(u64, Vec<String>); 4],
    main_artist_count: Counter,
}

impl Classical {
    fn add(&mut self, release: &RawRelease, place: ComposerPlace, main_artists: usize) {
        self.releases += 1;
        let count = release.artists.len();
        self.main_artist_count.add(&match count {
            0..=4 => count.to_string(),
            _ => "5+".to_owned(),
        });
        let (count, list) = &mut self.places[place as usize];
        *count += 1;
        // Prefer examples with several main artists (the composer-with-orchestra
        // case) and with a master (better known).
        if list.len() < EXAMPLES && main_artists >= 2 && release.master.is_some() {
            let composer_names = dedup(
                composer_credits(release)
                    .map(|credit| credit.name.as_str())
                    .collect(),
            );
            list.push(format!(
                "{} — main: {}; Composed By: {}",
                release_ref(release),
                credit_line(&release.artists),
                if composer_names.is_empty() {
                    "—".to_owned()
                } else {
                    composer_names.join(", ")
                }
            ));
        }
    }

    fn report(&self, out: &mut String, composer_main_by_genre: &Counter) {
        let _ = writeln!(out, "## Composers on classical releases\n");
        let _ = writeln!(
            out,
            "Releases with the genre Classical: {}. A composer is an artist credited \
             \"Composed By\" anywhere on the release (release or track level); a main \
             artist is a release or track main artist.\n",
            self.releases
        );
        let labels = ComposerPlace::ALL.map(ComposerPlace::label);
        let _ = writeln!(out, "| | releases |\n|---|---:|");
        for (label, (count, _)) in labels.iter().zip(&self.places) {
            let _ = writeln!(out, "| {label} | {count} |");
        }
        out.push('\n');
        self.main_artist_count.report(
            out,
            "Number of release main artists on classical releases",
            10,
        );
        for (label, (_, lines)) in labels.iter().zip(&self.places) {
            examples(out, label, lines);
        }
        composer_main_by_genre.report(
            out,
            "Releases where a composer is also a main artist, by genre (all genres)",
            15,
        );
    }
}

fn composer_credits(release: &RawRelease) -> impl Iterator<Item = &RawCredit> {
    all_extra_artists(release)
        .filter(|credit| split_roles(&credit.role).any(|role| base_role(role) == "composed by"))
}

/// Extra artists at release and track level.
fn all_extra_artists(release: &RawRelease) -> impl Iterator<Item = &RawCredit> {
    release
        .extra_artists
        .iter()
        .chain(release.tracks.iter().flat_map(|track| &track.extra_artists))
}

/// Whether a single role is performing on the record (an instrument, vocals,
/// conducting), roughly: not a "... By" role and not a known office role.
fn is_performing(role: &str) -> bool {
    const NOT_PERFORMING: &[&str] = &[
        "producer",
        "co-producer",
        "executive-producer",
        "executive producer",
        "songwriter",
        "remix",
        "liner notes",
        "design",
        "artwork",
        "engineer",
        "a&r",
        "management",
        "copyist",
        "translated by",
        "libretto by",
    ];
    let base = base_role(role);
    !(base.ends_with(" by") || base.ends_with("-by") || NOT_PERFORMING.contains(&base.as_str()))
}

fn composers(release: &RawRelease) -> HashSet<u32> {
    composer_credits(release)
        .map(|credit| credit.artist)
        .collect()
}

/// Release and track main artists.
fn main_artists(release: &RawRelease) -> HashSet<u32> {
    release
        .artists
        .iter()
        .chain(release.tracks.iter().flat_map(|track| &track.artists))
        .map(|credit| credit.artist)
        .collect()
}

// -------------------------------------------------------------- unofficial

#[derive(Default)]
struct Unofficial {
    releases: u64,
    by_format: Counter,
    descriptions: Counter,
    leak_titles: u64,
    leak_titles_unofficial: u64,
    leak_official_examples: Vec<String>,
    leak_unofficial_examples: Vec<String>,
}

impl Unofficial {
    fn add(&mut self, release: &RawRelease) {
        let unofficial = release
            .format_descriptions
            .iter()
            .any(|description| description.eq_ignore_ascii_case("Unofficial Release"));
        for description in &release.format_descriptions {
            self.descriptions.add(description);
        }
        if unofficial {
            self.releases += 1;
            for name in &release.format_names {
                self.by_format.add(name);
            }
        }
        if mentions_leak(&release.title) {
            self.leak_titles += 1;
            let line = format!(
                "{} — {}",
                release_ref(release),
                release.format_names.join(", ")
            );
            if unofficial {
                self.leak_titles_unofficial += 1;
                if self.leak_unofficial_examples.len() < EXAMPLES {
                    self.leak_unofficial_examples.push(line);
                }
            } else if self.leak_official_examples.len() < EXAMPLES {
                self.leak_official_examples.push(line);
            }
        }
    }

    fn report(&self, out: &mut String) {
        let _ = writeln!(out, "## Unofficial releases and leaks\n");
        let _ = writeln!(
            out,
            "Releases with the format description \"Unofficial Release\": {}.\n",
            self.releases
        );
        let _ = writeln!(
            out,
            "Releases with \"leak\" in the title: {}, of which {} marked Unofficial Release.\n",
            self.leak_titles, self.leak_titles_unofficial
        );
        examples(
            out,
            "\"Leak\" in the title, not marked unofficial",
            &self.leak_official_examples,
        );
        examples(
            out,
            "\"Leak\" in the title, marked unofficial",
            &self.leak_unofficial_examples,
        );
        self.by_format
            .report(out, "Unofficial releases by format", 15);
        self.descriptions.report(out, "All format descriptions", 40);
    }
}

fn mentions_leak(title: &str) -> bool {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| matches!(word, "leak" | "leaks" | "leaked"))
}

// ----------------------------------------------------------------- aliases

/// Alias links as groups of artists: if merging follows every alias link,
/// which artists end up as one?
fn aliases_report(artists: &[RawArtist], out: &mut String) {
    let index: HashMap<u32, usize> = artists
        .iter()
        .enumerate()
        .map(|(i, artist)| (artist.id, i))
        .collect();
    let is_group = |i: usize| !artists[i].members.is_empty();
    let name = |i: usize| artists[i].name.as_str();

    let mut sets = UnionFind::new(artists.len());
    let mut links = 0u64;
    let mut symmetric = 0u64;
    let mut group_member_links = Vec::new();
    let mut group_group_links = Vec::new();
    let mut group_member_count = 0u64;
    let mut group_group_count = 0u64;
    let alias_sets: Vec<HashSet<u32>> = artists
        .iter()
        .map(|artist| artist.aliases.iter().copied().collect())
        .collect();

    for (i, artist) in artists.iter().enumerate() {
        for alias in &artist.aliases {
            let Some(&j) = index.get(alias) else { continue };
            links += 1;
            if alias_sets[j].contains(&artist.id) {
                symmetric += 1;
            }
            sets.union(i, j);
            if i < j || !alias_sets[j].contains(&artist.id) {
                let member_of = |group: usize, person: usize| {
                    artists[group].members.contains(&artists[person].id)
                };
                if member_of(i, j) || member_of(j, i) {
                    group_member_count += 1;
                    if group_member_links.len() < EXAMPLES {
                        group_member_links.push(format!("{} ↔ {}", name(i), name(j)));
                    }
                } else if is_group(i) && is_group(j) {
                    group_group_count += 1;
                    if group_group_links.len() < EXAMPLES {
                        group_group_links.push(format!("{} ↔ {}", name(i), name(j)));
                    }
                }
            }
        }
    }

    // Shared names: an artist with alias partners that are not aliases
    // of each other, so merging chains unrelated artists together.
    let mut hubs = 0u64;
    let mut hub_examples = Vec::new();
    for (i, artist) in artists.iter().enumerate() {
        let partners: Vec<usize> = artist
            .aliases
            .iter()
            .filter_map(|alias| index.get(alias).copied())
            .take(50)
            .collect();
        let unrelated = partners.iter().enumerate().any(|(a, &p)| {
            partners[a + 1..].iter().any(|&q| {
                !alias_sets[p].contains(&artists[q].id) && !alias_sets[q].contains(&artists[p].id)
            })
        });
        if unrelated {
            hubs += 1;
            if hub_examples.len() < EXAMPLES && artist.aliases.len() >= 3 {
                let names: Vec<_> = partners.iter().take(6).map(|&p| name(p)).collect();
                hub_examples.push(format!(
                    "{}{}: {}",
                    name(i),
                    artist
                        .real_name
                        .as_deref()
                        .map(|real| format!(" (real name: {real})"))
                        .unwrap_or_default(),
                    names.join(", ")
                ));
            }
        }
    }

    let mut components: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, artist) in artists.iter().enumerate() {
        if !artist.aliases.is_empty() {
            components.entry(sets.find(i)).or_default();
        }
    }
    for i in 0..artists.len() {
        let root = sets.find(i);
        if let Some(members) = components.get_mut(&root) {
            members.push(i);
        }
    }
    let mut sizes = Counter::default();
    let mut mixed = 0u64;
    for members in components.values() {
        sizes.add(size_bucket(members.len()));
        if members.iter().any(|&i| is_group(i)) && members.iter().any(|&i| !is_group(i)) {
            mixed += 1;
        }
    }
    let mut largest: Vec<&Vec<usize>> = components.values().collect();
    largest.sort_by_key(|members| std::cmp::Reverse(members.len()));

    let with_aliases = artists
        .iter()
        .filter(|artist| !artist.aliases.is_empty())
        .count();
    let _ = writeln!(out, "## Alias links\n");
    let _ = writeln!(
        out,
        "{with_aliases} artists list at least one alias; {links} alias links, of which \
         {symmetric} are listed on both sides. Following every link gives {} alias clusters.\n",
        components.len()
    );
    let _ = writeln!(out, "| | count |\n|---|---:|");
    let _ = writeln!(
        out,
        "| Alias clusters with both a group and a non-group | {mixed} |"
    );
    let _ = writeln!(
        out,
        "| Alias links between a group and one of its members | {group_member_count} |"
    );
    let _ = writeln!(
        out,
        "| Alias links between two groups | {group_group_count} |"
    );
    let _ = writeln!(
        out,
        "| Artists whose aliases are not aliases of each other (possibly one name shared by several people) | {hubs} |\n"
    );
    sizes.report(out, "Size of the alias clusters (artists per cluster)", 10);
    let largest: Vec<String> = largest
        .iter()
        .take(10)
        .map(|members| {
            let names: Vec<_> = members.iter().take(8).map(|&i| name(i)).collect();
            format!("{} artists: {}, …", members.len(), names.join(", "))
        })
        .collect();
    examples(out, "Largest alias clusters", &largest);
    examples(
        out,
        "Alias link between a group and its member",
        &group_member_links,
    );
    examples(out, "Alias link between two groups", &group_group_links);
    examples(
        out,
        "Aliases that are not aliases of each other",
        &hub_examples,
    );

    // Alternatives: merge only along some of the alias links.
    let real_name = |i: usize| {
        artists[i]
            .real_name
            .as_deref()
            .map(|real| real.trim().to_lowercase())
            .filter(|real| !real.is_empty())
    };
    merge_variant(
        artists,
        &index,
        "alias links between two non-groups",
        |i, j| !is_group(i) && !is_group(j),
        out,
    );
    merge_variant(
        artists,
        &index,
        "alias links between two artists with the same real name",
        |i, j| real_name(i).is_some() && real_name(i) == real_name(j),
        out,
    );
}

/// Reports the alias clusters that merging only along the alias links that
/// pass `follow` would give.
fn merge_variant(
    artists: &[RawArtist],
    index: &HashMap<u32, usize>,
    label: &str,
    follow: impl Fn(usize, usize) -> bool,
    out: &mut String,
) {
    let mut sets = UnionFind::new(artists.len());
    let mut followed = 0u64;
    for (i, artist) in artists.iter().enumerate() {
        for alias in &artist.aliases {
            if let Some(&j) = index.get(alias)
                && follow(i, j)
            {
                followed += 1;
                sets.union(i, j);
            }
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..artists.len() {
        groups.entry(sets.find(i)).or_default().push(i);
    }
    let mut groups: Vec<Vec<usize>> = groups
        .into_values()
        .filter(|members| members.len() >= 2)
        .collect();
    groups.sort_by_key(|members| std::cmp::Reverse(members.len()));
    let mut sizes = Counter::default();
    for members in &groups {
        sizes.add(size_bucket(members.len()));
    }
    let _ = writeln!(
        out,
        "Merging only along {label}: {followed} links followed, {} alias clusters.\n",
        groups.len()
    );
    sizes.report(out, &format!("Size of the alias clusters, {label}"), 10);
    let largest: Vec<String> = groups
        .iter()
        .take(10)
        .map(|members| {
            let names: Vec<_> = members
                .iter()
                .take(8)
                .map(|&i| artists[i].name.as_str())
                .collect();
            format!("{} artists: {}, …", members.len(), names.join(", "))
        })
        .collect();
    examples(out, &format!("Largest alias clusters, {label}"), &largest);
}

fn size_bucket(size: usize) -> &'static str {
    match size {
        1 => "1 (alias outside the dump)",
        2 => "2",
        3 => "3",
        4..=5 => "4–5",
        6..=10 => "6–10",
        11..=50 => "11–50",
        51..=500 => "51–500",
        _ => "over 500",
    }
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(size: usize) -> Self {
        UnionFind {
            parent: (0..size).collect(),
        }
    }

    fn find(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a] = b;
        }
    }
}

// ------------------------------------------------------------------- roles

/// Counts per base role, plus the additions in brackets.
#[derive(Default)]
struct BaseRoles {
    base: Counter,
    qualifiers: Counter,
}

impl BaseRoles {
    fn add(&mut self, roles: &str) {
        for role in split_roles(roles) {
            self.base.add(&base_role(role));
            for qualifier in qualifiers(role) {
                self.qualifiers.add(&qualifier);
            }
        }
    }

    fn report(&self, level: &str, out: &mut String) {
        self.base.report(
            out,
            &format!("{level}: base roles ({} different)", self.base.len()),
            80,
        );
        self.qualifiers.report(
            out,
            &format!(
                "{level}: additions in brackets ({} different)",
                self.qualifiers.len()
            ),
            30,
        );
    }
}

// ----------------------------------------------------------------- helpers

/// A [`Tally`] that can show itself as a Markdown table.
#[derive(Default)]
struct Counter {
    tally: Tally,
}

impl Counter {
    fn add(&mut self, key: &str) {
        self.tally.add(key);
    }

    fn len(&self) -> usize {
        self.tally.len()
    }

    /// A table of the `top` most frequent keys.
    fn report(&self, out: &mut String, title: &str, top: usize) {
        let rows = self.tally.sorted();
        let _ = writeln!(out, "**{title}**\n\n| | count |\n|---|---:|");
        for (key, count) in rows.iter().take(top) {
            let _ = writeln!(out, "| {} | {count} |", key.replace('|', "\\|"));
        }
        if rows.len() > top {
            let rest: u64 = rows[top..].iter().map(|(_, count)| count).sum();
            let _ = writeln!(out, "| ({} more) | {rest} |", rows.len() - top);
        }
        out.push('\n');
    }
}

fn examples(out: &mut String, title: &str, lines: &[String]) {
    let _ = writeln!(out, "**Examples: {title}**\n");
    if lines.is_empty() {
        let _ = writeln!(out, "- (none)");
    }
    for line in lines {
        let _ = writeln!(out, "- {line}");
    }
    out.push('\n');
}

/// "r123 Title (2001)", with a link to Discogs.
fn release_ref(release: &RawRelease) -> String {
    format!(
        "[r{}](https://www.discogs.com/release/{}) {}{} by {}",
        release.id,
        release.id,
        release.title,
        release
            .year
            .map(|year| format!(" ({year})"))
            .unwrap_or_default(),
        credit_line(&release.artists),
    )
}

/// Main artists with their joins, as on the record: "A Feat. B".
fn credit_line(artists: &[RawCredit]) -> String {
    let mut line = String::new();
    for (i, credit) in artists.iter().enumerate() {
        line.push_str(credit.anv.as_deref().unwrap_or(&credit.name));
        if i + 1 < artists.len() {
            match credit.join.as_deref() {
                Some(",") => line.push_str(", "),
                Some(join) => {
                    line.push(' ');
                    line.push_str(join);
                    line.push(' ');
                }
                None => line.push_str(", "),
            }
        }
    }
    line
}

fn track_line(artists: &[RawCredit], title: &str) -> String {
    format!("{} – {title}", credit_line(artists))
}

fn dedup(names: Vec<&str>) -> Vec<&str> {
    let mut seen = HashSet::new();
    names
        .into_iter()
        .filter(|name| seen.insert(*name))
        .collect()
}
