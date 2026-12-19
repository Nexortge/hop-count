//! Finding artists by name: an index over every name an artist goes by (the
//! name shown, aliases, name variations), forgiving of case, accents,
//! punctuation and typos.
//!
//! The names are folded (see [`fold`]) and stored as the keys of an FST, a
//! compact sorted set of strings that can be searched with an automaton:
//! exactly, by the start of a name, or within a few typos (a Levenshtein
//! automaton). Each key leads to the artists with that name.

use std::collections::HashMap;

use fst::{Automaton, IntoStreamer, Map, MapBuilder, Streamer};
use levenshtein_automata::{DFA, Distance, LevenshteinAutomatonBuilder, SINK_STATE};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::ArtistIndex;

/// From how many letters a query also finds names that start with it: a
/// shorter one finds only the exact name, such as U2.
const START_FROM: usize = 3;

/// From how many letters a query also finds name variations.
const VARIATIONS_FROM: usize = 4;

/// How well a name matches the query; better first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Quality {
    Exact,
    /// The query is the start of the name.
    Start,
    /// The name is this many typos (edits) away.
    Typos(u8),
}

impl Quality {
    /// Matches in the same tier are compared by how well known the artist
    /// is; a better tier always goes first. The exact name and the start of
    /// a name share one: while typing "the", The Beatles should come up.
    pub fn tier(self) -> u8 {
        match self {
            Quality::Exact | Quality::Start => 0,
            Quality::Typos(typos) => typos,
        }
    }
}

/// Which kind of name: the name shown or an alias, or a name variation.
/// Discogs makes a name variation of every way an artist was credited,
/// mistakes included, so it is worth less.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum NameKind {
    Name = 0,
    Variation = 1,
}

/// How an artist was found: the best of their names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct Hit {
    pub quality: Quality,
    pub kind: NameKind,
}

/// The names of all artists, ready to be searched.
pub(crate) struct NameIndex {
    /// Folded name → where its artists are in `postings`: start << 32 | count.
    map: Map<Vec<u8>>,
    /// Per folded name, its artists, each as `artist << 1 | kind`.
    postings: Vec<u32>,
}

impl NameIndex {
    /// The index of `names`: every name of every artist, with its kind.
    pub fn build<'a>(
        names: impl IntoIterator<Item = (ArtistIndex, NameKind, &'a str)>,
    ) -> NameIndex {
        let mut entries: Vec<(String, u32)> = names
            .into_iter()
            .map(|(artist, kind, name)| (fold(name), artist << 1 | kind as u32))
            .filter(|(folded, _)| !folded.is_empty())
            .collect();
        // Per name, per artist, the best kind first.
        entries.sort_unstable();
        entries.dedup_by(|next, kept| next.0 == kept.0 && next.1 >> 1 == kept.1 >> 1);

        let mut builder = MapBuilder::memory();
        let mut postings = Vec::with_capacity(entries.len());
        let mut at = 0;
        while at < entries.len() {
            let key = &entries[at].0;
            let start = postings.len() as u64;
            while at < entries.len() && entries[at].0 == *key {
                postings.push(entries[at].1);
                at += 1;
            }
            let count = postings.len() as u64 - start;
            builder
                .insert(key, start << 32 | count)
                .expect("keys are sorted and unique");
        }
        let map = Map::new(builder.into_inner().expect("writes to memory"))
            .expect("a map just built is valid");
        NameIndex { map, postings }
    }

    /// Memory taken, in bytes.
    pub fn memory_bytes(&self) -> usize {
        self.map.as_fst().as_bytes().len() + std::mem::size_of_val(self.postings.as_slice())
    }

    /// The artists with a name like `query`, each with their best match:
    /// every exact name and start of a name, and if those are fewer than
    /// `wanted`, also the names with typos. `typos` makes the automaton for a query
    /// with typos.
    pub fn find(
        &self,
        query: &str,
        wanted: usize,
        typos: &TypoAutomata,
    ) -> HashMap<ArtistIndex, Hit> {
        let query = fold(query);
        let mut hits = HashMap::new();
        if query.is_empty() {
            return hits;
        }
        let letters = query.chars().count();
        // Short name variations, such as "The" for the London Symphony
        // Orchestra or "MC" for Mariah Carey, are mostly mistakes.
        let variations = letters >= VARIATIONS_FROM;
        if let Some(value) = self.map.get(&query) {
            self.add(&mut hits, value, Quality::Exact, variations);
        }
        if letters >= START_FROM {
            let mut stream = self
                .map
                .search(fst::automaton::Str::new(&query).starts_with())
                .into_stream();
            while let Some((_, value)) = stream.next() {
                self.add(&mut hits, value, Quality::Start, variations);
            }
        }
        if hits.len() < wanted
            && let Some(dfa) = typos.automaton(&query)
        {
            let mut stream = self
                .map
                .search_with_state(TypoAutomaton(&dfa))
                .into_stream();
            while let Some((_, value, state)) = stream.next() {
                if let Distance::Exact(typos) = dfa.distance(state) {
                    self.add(&mut hits, value, Quality::Typos(typos), variations);
                }
            }
        }
        hits
    }

    /// Adds the artists of one name to `hits`, unless they matched better;
    /// those for whom it is a name variation only if `variations`.
    fn add(
        &self,
        hits: &mut HashMap<ArtistIndex, Hit>,
        value: u64,
        quality: Quality,
        variations: bool,
    ) {
        let (start, count) = (
            (value >> 32) as usize,
            (value & u64::from(u32::MAX)) as usize,
        );
        for &posting in &self.postings[start..start + count] {
            let kind = if posting & 1 == 0 {
                NameKind::Name
            } else if variations {
                NameKind::Variation
            } else {
                continue;
            };
            let hit = Hit { quality, kind };
            hits.entry(posting >> 1)
                .and_modify(|known| *known = (*known).min(hit))
                .or_insert(hit);
        }
    }
}

impl Serialize for NameIndex {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (self.map.as_fst().as_bytes(), &self.postings).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for NameIndex {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (bytes, postings): (Vec<u8>, Vec<u32>) = Deserialize::deserialize(deserializer)?;
        let map = Map::new(bytes).map_err(D::Error::custom)?;
        Ok(NameIndex { map, postings })
    }
}

/// Builds the automata that find names with typos. Making a builder takes a
/// few milliseconds, so it is made once.
pub(crate) struct TypoAutomata {
    /// For one typo and for two; a typo is a letter added, left out,
    /// changed, or two letters swapped.
    builders: [LevenshteinAutomatonBuilder; 2],
}

impl Default for TypoAutomata {
    fn default() -> Self {
        TypoAutomata {
            builders: [1, 2].map(|typos| LevenshteinAutomatonBuilder::new(typos, true)),
        }
    }
}

impl TypoAutomata {
    /// The automaton for a folded query: one typo allowed in three to five
    /// characters, two from six; none if shorter.
    fn automaton(&self, query: &str) -> Option<DFA> {
        let builder = match query.chars().count() {
            0..=2 => return None,
            3..=5 => &self.builders[0],
            _ => &self.builders[1],
        };
        Some(builder.build_dfa(query))
    }
}

/// A Levenshtein automaton as an FST automaton.
struct TypoAutomaton<'a>(&'a DFA);

impl Automaton for TypoAutomaton<'_> {
    type State = u32;

    fn start(&self) -> u32 {
        self.0.initial_state()
    }

    fn is_match(&self, state: &u32) -> bool {
        matches!(self.0.distance(*state), Distance::Exact(_))
    }

    fn can_match(&self, state: &u32) -> bool {
        *state != SINK_STATE
    }

    fn accept(&self, state: &u32, byte: u8) -> u32 {
        self.0.transition(*state, byte)
    }
}

/// A name as it is compared: in plain ASCII letters (accents removed, other
/// scripts transliterated), lower case, with every run of punctuation and
/// spaces as one space. "Beyoncé" becomes "beyonce", "Jay-Z" "jay z". A name
/// of only punctuation, such as "!!!", stays as it is, in lower case.
pub(crate) fn fold(name: &str) -> String {
    let ascii = deunicode::deunicode(name);
    let mut folded = String::with_capacity(ascii.len());
    for word in ascii
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        if !folded.is_empty() {
            folded.push(' ');
        }
        folded.push_str(&word.to_ascii_lowercase());
    }
    if folded.is_empty() {
        name.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    } else {
        folded
    }
}
