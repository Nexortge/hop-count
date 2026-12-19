//! The artists from the artists dump, for phase B: which aliases are merged
//! into one artist, which names an artist has, and who is a member of which
//! group.
//!
//! Aliases are merged only along alias links where both sides have the same
//! real name, or where one side's name is exactly the other's real name.
//! A group with a member list is never merged. Following every alias link
//! goes much too far (ticket 02): duos with a shared half fall together, and
//! aliases of aliases add up to clusters of thousands of artists.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use graph::{ArtistNames, CreditedAs, DiscogsId, Evidence, Kind, NetworkBuilder, TrackId};

use crate::raw::{RawArtist, RawRelease, read_raw_artists};

/// What a member from the artists dump counts as for the weight: being in
/// the group counts as one track made together.
const MEMBER_TRACK: TrackId = 0;

/// Which artists are merged with their aliases.
pub struct AliasClusters {
    /// For every artist in a cluster of two or more: the cluster's key, its
    /// lowest Discogs id. Artists not in here are on their own.
    key_of: HashMap<DiscogsId, DiscogsId>,
    /// Number of clusters of two or more artists.
    pub count: usize,
    /// Number of artists in the largest cluster.
    pub largest: usize,
}

impl AliasClusters {
    /// Reads the artists from the intermediate file at `raw_path` and
    /// decides which aliases are merged.
    pub fn read(raw_path: &Path) -> anyhow::Result<Self> {
        let mut with_aliases = Vec::new();
        read_raw_artists(raw_path, |artist| {
            if !artist.aliases.is_empty() {
                with_aliases.push(AliasInfo::of(&artist));
            }
            Ok(())
        })?;
        Ok(Self::from_artists(&with_aliases))
    }

    fn from_artists(artists: &[AliasInfo]) -> Self {
        let index: HashMap<DiscogsId, usize> = artists
            .iter()
            .enumerate()
            .map(|(at, artist)| (artist.id, at))
            .collect();
        let mut clusters = UnionFind::new(artists.len());
        for (at, artist) in artists.iter().enumerate() {
            for alias in &artist.aliases {
                // An alias with no alias list of its own is left alone: Discogs
                // lists nearly every alias link on both sides.
                if let Some(&other) = index.get(alias)
                    && artist.same_person_as(&artists[other])
                {
                    clusters.union(at, other);
                }
            }
        }

        let mut members: HashMap<usize, Vec<DiscogsId>> = HashMap::new();
        for (at, artist) in artists.iter().enumerate() {
            members
                .entry(clusters.find(at))
                .or_default()
                .push(artist.id);
        }
        let mut key_of = HashMap::new();
        let mut count = 0;
        let mut largest = 1;
        for ids in members.values().filter(|ids| ids.len() > 1) {
            let key = *ids.iter().min().unwrap();
            key_of.extend(ids.iter().map(|&id| (id, key)));
            count += 1;
            largest = largest.max(ids.len());
        }
        AliasClusters {
            key_of,
            count,
            largest,
        }
    }

    /// The id under which phase B adds this artist to the network: the same
    /// for all aliases merged together.
    pub fn key(&self, id: DiscogsId) -> DiscogsId {
        self.key_of.get(&id).copied().unwrap_or(id)
    }

    /// Whether this artist is merged with one or more aliases.
    pub fn is_merged(&self, id: DiscogsId) -> bool {
        self.key_of.contains_key(&id)
    }
}

/// What the alias rule needs to know of an artist with aliases.
struct AliasInfo {
    id: DiscogsId,
    /// The name, without Discogs suffix, normalized.
    name: String,
    real_name: Option<String>,
    has_members: bool,
    aliases: Vec<DiscogsId>,
}

impl AliasInfo {
    fn of(artist: &RawArtist) -> Self {
        AliasInfo {
            id: artist.id,
            name: normalize(display_name(&artist.name)),
            real_name: artist
                .real_name
                .as_deref()
                .map(normalize)
                .filter(|name| !name.is_empty()),
            has_members: !artist.members.is_empty(),
            aliases: artist.aliases.clone(),
        }
    }

    /// Whether an alias link between the two may merge them.
    fn same_person_as(&self, other: &AliasInfo) -> bool {
        if self.has_members || other.has_members {
            return false;
        }
        let same_real_name = self.real_name.is_some() && self.real_name == other.real_name;
        let name_is_real_name =
            |a: &AliasInfo, b: &AliasInfo| b.real_name.as_ref() == Some(&a.name);
        same_real_name || name_is_real_name(self, other) || name_is_real_name(other, self)
    }
}

/// Lower case, with runs of white space as one space.
fn normalize(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The name without the number Discogs adds to tell namesakes apart:
/// "Nirvana (2)" becomes "Nirvana".
pub fn display_name(name: &str) -> &str {
    let trimmed = name.trim();
    if let Some(open) = trimmed.strip_suffix(')').and_then(|rest| rest.rfind(" (")) {
        let number = &trimmed[open + 2..trimmed.len() - 1];
        if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) {
            return trimmed[..open].trim_end();
        }
    }
    trimmed
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(len: usize) -> Self {
        UnionFind {
            parent: (0..len).collect(),
        }
    }

    fn find(&mut self, mut at: usize) -> usize {
        while self.parent[at] != at {
            self.parent[at] = self.parent[self.parent[at]];
            at = self.parent[at];
        }
        at
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a.max(b)] = a.min(b);
        }
    }
}

/// An artist merged into a cluster, until the cluster gets its names.
struct MergedArtist {
    id: DiscogsId,
    name: String,
    variations: Vec<String>,
}

/// A member of a group, as Discogs ids.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GroupMember {
    group: DiscogsId,
    member: DiscogsId,
}

/// Adds the artists from the artists dump to the network: with all their
/// names, and with a connection between every member and their group. The
/// names of merged aliases are only settled at the end, because the name
/// shown is the one with the most releases.
pub struct ArtistsDump<'a> {
    clusters: &'a AliasClusters,
    /// Per cluster key, the artists merged in it.
    merged: HashMap<DiscogsId, Vec<MergedArtist>>,
    /// Releases per merged artist.
    releases: HashMap<DiscogsId, u32>,
    group_members: Vec<GroupMember>,
}

impl<'a> ArtistsDump<'a> {
    pub fn new(clusters: &'a AliasClusters) -> Self {
        ArtistsDump {
            clusters,
            merged: HashMap::new(),
            releases: HashMap::new(),
            group_members: Vec::new(),
        }
    }

    /// Adds an artist from the artists dump.
    pub fn add(&mut self, builder: &mut NetworkBuilder, artist: RawArtist) {
        let name = display_name(&artist.name).to_owned();
        self.group_members
            .extend(artist.members.iter().map(|&member| GroupMember {
                group: artist.id,
                member,
            }));
        self.group_members
            .extend(artist.groups.iter().map(|&group| GroupMember {
                group,
                member: artist.id,
            }));
        if self.clusters.is_merged(artist.id) {
            let key = self.clusters.key(artist.id);
            builder.add_artist(key, &name);
            self.merged.entry(key).or_default().push(MergedArtist {
                id: artist.id,
                name,
                variations: artist.name_variations,
            });
        } else {
            let variations = unique(artist.name_variations, &[&name]);
            builder.name_artist(
                artist.id,
                ArtistNames {
                    id: artist.id,
                    name,
                    variations,
                    ..ArtistNames::default()
                },
            );
        }
    }

    /// Connects every member with their group, with the group as proof.
    /// Call once all artists are added; a member or group missing from the
    /// dump is left out.
    pub fn connect_members(&mut self, builder: &mut NetworkBuilder) {
        let mut done = HashSet::new();
        for GroupMember { group, member } in std::mem::take(&mut self.group_members) {
            let (group_key, member_key) = (self.clusters.key(group), self.clusters.key(member));
            let Some(group_name) = builder.name_of(group_key).map(str::to_owned) else {
                continue;
            };
            if !builder.contains(member_key) || !done.insert((group_key, member_key)) {
                continue;
            }
            let evidence = Evidence {
                title: group_name.clone(),
                credit: "Member".to_owned(),
                album: None,
                year: None,
                credited_as: [self.credited_as(group), self.credited_as(member)]
                    .into_iter()
                    .flatten()
                    .collect(),
            };
            builder.connect(
                (group_key, &group_name),
                (member_key, ""),
                Kind::Member,
                evidence,
                MEMBER_TRACK,
            );
        }
    }

    /// The alias an artist is credited under, if they are merged.
    fn credited_as(&self, id: DiscogsId) -> Option<CreditedAs> {
        let key = self.clusters.key(id);
        let alias = self.merged.get(&key)?.iter().find(|alias| alias.id == id)?;
        Some(CreditedAs {
            id,
            name: alias.name.clone(),
        })
    }

    /// Counts a release for the merged aliases credited on it.
    pub fn count_release(&mut self, release: &RawRelease) {
        let credits = release.artists.iter().chain(&release.extra_artists).chain(
            release
                .tracks
                .iter()
                .flat_map(|track| track.artists.iter().chain(&track.extra_artists)),
        );
        let mut seen = HashSet::new();
        for credit in credits {
            if self.clusters.is_merged(credit.artist) && seen.insert(credit.artist) {
                *self.releases.entry(credit.artist).or_default() += 1;
            }
        }
    }

    /// Gives every cluster of merged aliases its names: the name shown is
    /// the one with the most releases (on a tie, the lowest id); the others
    /// are its aliases.
    pub fn finish(self, builder: &mut NetworkBuilder) {
        for (key, mut aliases) in self.merged {
            let releases =
                |artist: &MergedArtist| self.releases.get(&artist.id).copied().unwrap_or(0);
            aliases.sort_by_key(|alias| (std::cmp::Reverse(releases(alias)), alias.id));
            let shown = &aliases[0];
            let alias_names = unique(
                aliases[1..].iter().map(|alias| alias.name.clone()),
                &[&shown.name],
            );
            let mut known: Vec<&str> = vec![&shown.name];
            known.extend(alias_names.iter().map(String::as_str));
            let variations = unique(
                aliases.iter().flat_map(|alias| alias.variations.clone()),
                &known,
            );
            builder.name_artist(
                key,
                ArtistNames {
                    id: shown.id,
                    name: shown.name.clone(),
                    alias_ids: aliases[1..].iter().map(|alias| alias.id).collect(),
                    aliases: alias_names,
                    variations,
                },
            );
        }
    }
}

/// The names once each, in order, without those in `except`.
fn unique(names: impl IntoIterator<Item = String>, except: &[&str]) -> Vec<String> {
    let mut seen: HashSet<String> = except.iter().map(|name| name.to_string()).collect();
    names
        .into_iter()
        .filter(|name| !name.is_empty() && seen.insert(name.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::display_name;

    #[test]
    fn the_discogs_suffix_is_left_out_of_the_name_shown() {
        assert_eq!(display_name("Nirvana (2)"), "Nirvana");
        assert_eq!(display_name("Superman (12)"), "Superman");
        assert_eq!(display_name("Nirvana"), "Nirvana");
        assert_eq!(display_name("Live (Remastered)"), "Live (Remastered)");
        assert_eq!(display_name("(2)"), "(2)");
        assert_eq!(display_name("Room 101 ()"), "Room 101 ()");
    }
}
