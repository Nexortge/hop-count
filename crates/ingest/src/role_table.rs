//! The role table: a plain text file, edited by hand, that says which
//! Discogs credits count as a connection.
//!
//! ```text
//! [roles]
//! feature     featuring
//! feature     [featuring]
//! production  producer
//! discard     producer [executive]
//!
//! [joins]
//! guest       feat
//! main        &
//! ```
//!
//! Each line is a kind followed by a name; `#` starts a comment. Names are
//! compared in lower case, with runs of spaces as one space.
//!
//! A role line names a base role (`producer`), an addition in brackets that
//! counts for any base role (`[featuring]`), or a base role with one addition
//! (`producer [executive]`). For a role such as "Vocals [Featuring]" the most
//! specific line wins: base role with addition, then addition, then base
//! role. If several additions of a role have a line, the first one wins.
//!
//! A join line names the word between two main artists ("A Feat. B"),
//! normalized by [`normalize_join`]. The join decides the part of the artist
//! after it.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, bail};

use crate::roles::{base_role, qualifiers};

/// Default path of the role table, relative to the repo root.
pub const ROLE_TABLE_FILE: &str = "role-table.txt";

/// What a role makes of the artist credited with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RoleKind {
    /// A guest artist on the track.
    Feature,
    /// A producer of the track or release.
    Production,
    /// A member of the main artist, a group.
    Member,
    /// Playing, singing or conducting on the record. No connection, but on
    /// a classical release it keeps a composer who is a main artist
    /// connected, as [`RoleKind::Feature`] does (see
    /// [`crate::filters::composers_left_out`]).
    Performing,
    /// No connection.
    Discard,
}

/// What a join makes of the main artist after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JoinKind {
    /// A guest artist ("A Feat. B").
    Guest,
    /// The same part as the artist before it: "A & B" are two main artists,
    /// and in "A Feat. B & C" C is a guest too.
    Main,
    /// A producer ("A Produced By B").
    Production,
    /// No artist of this track ("A Remixed By B").
    Discard,
}

/// The role table as read from the file: what each role and join makes of
/// an artist.
#[derive(Debug, Default)]
pub struct RoleTable {
    /// "producer"
    roles: HashMap<String, Entry<RoleKind>>,
    /// "featuring", from "[featuring]"
    additions: HashMap<String, Entry<RoleKind>>,
    /// ("producer", "executive"), from "producer [executive]"
    role_additions: HashMap<(String, String), Entry<RoleKind>>,
    /// "feat"
    joins: HashMap<String, Entry<JoinKind>>,
}

#[derive(Debug, Clone, Copy)]
struct Entry<K> {
    kind: K,
    line: usize,
}

impl RoleTable {
    /// Reads the role table from a file; an error names the file and line.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read the role table {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("in the role table {}", path.display()))
    }

    /// Reads the role table from its text; an error names the line.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        enum Section {
            None,
            Roles,
            Joins,
        }
        let mut table = RoleTable::default();
        let mut section = Section::None;
        for (index, line) in text.lines().enumerate() {
            let line_no = index + 1;
            let line = line.split('#').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            match line.to_lowercase().as_str() {
                "[roles]" => {
                    section = Section::Roles;
                    continue;
                }
                "[joins]" => {
                    section = Section::Joins;
                    continue;
                }
                _ => {}
            }
            let (kind, name) = line
                .split_once(char::is_whitespace)
                .map(|(kind, name)| (kind.to_lowercase(), name.trim()))
                .with_context(|| {
                    format!("line {line_no}: expected a kind and a name, found \"{line}\"")
                })?;
            match section {
                Section::None => {
                    bail!("line {line_no}: \"{line}\" comes before [roles] or [joins]")
                }
                Section::Roles => {
                    let kind = match kind.as_str() {
                        "feature" => RoleKind::Feature,
                        "production" => RoleKind::Production,
                        "member" => RoleKind::Member,
                        "performing" => RoleKind::Performing,
                        "discard" => RoleKind::Discard,
                        _ => bail!(
                            "line {line_no}: unknown kind \"{kind}\" for a role; \
                             use feature, production, member, performing or discard"
                        ),
                    };
                    table.add_role(
                        name,
                        Entry {
                            kind,
                            line: line_no,
                        },
                    )?;
                }
                Section::Joins => {
                    let kind = match kind.as_str() {
                        "guest" => JoinKind::Guest,
                        "main" => JoinKind::Main,
                        "production" => JoinKind::Production,
                        "discard" => JoinKind::Discard,
                        _ => bail!(
                            "line {line_no}: unknown kind \"{kind}\" for a join; \
                             use guest, main, production or discard"
                        ),
                    };
                    let join = normalize_join(name);
                    if join.is_empty() {
                        bail!("line {line_no}: \"{name}\" is empty after normalizing");
                    }
                    insert(
                        &mut table.joins,
                        join,
                        Entry {
                            kind,
                            line: line_no,
                        },
                    )?;
                }
            }
        }
        Ok(table)
    }

    fn add_role(&mut self, name: &str, entry: Entry<RoleKind>) -> anyhow::Result<()> {
        let line_no = entry.line;
        let base = normalize(&base_role(name));
        let additions: Vec<_> = qualifiers(name)
            .map(|addition| normalize(&addition))
            .collect();
        if name.matches('[').count() > 1 || additions.len() > 1 {
            bail!("line {line_no}: \"{name}\": give one addition per line");
        }
        if name.contains('[') && !name.trim_end().ends_with(']') {
            bail!("line {line_no}: \"{name}\": the addition should end with ]");
        }
        match (base.is_empty(), additions.into_iter().next()) {
            (true, None) => bail!("line {line_no}: no role"),
            (false, None) => insert(&mut self.roles, base, entry),
            (true, Some(addition)) => insert(&mut self.additions, addition, entry),
            (false, Some(addition)) => insert(&mut self.role_additions, (base, addition), entry),
        }
    }

    /// The kind of one role, such as "Vocals [Featuring]"; `None` if the
    /// table doesn't know it.
    pub fn role(&self, role: &str) -> Option<RoleKind> {
        let base = normalize(&base_role(role));
        let additions: Vec<_> = qualifiers(role)
            .map(|addition| normalize(&addition))
            .collect();
        // Looking up a (String, String) key needs owned strings; additions
        // are rare, so this is cheap enough.
        additions
            .iter()
            .find_map(|addition| self.role_additions.get(&(base.clone(), addition.clone())))
            .or_else(|| {
                additions
                    .iter()
                    .find_map(|addition| self.additions.get(addition))
            })
            .or_else(|| self.roles.get(&base))
            .map(|entry| entry.kind)
    }

    /// The kind of a join as written, such as "Feat. "; `None` if the table
    /// doesn't know it. A join that is empty after normalizing (none, or a
    /// comma) is [`JoinKind::Main`].
    pub fn join(&self, join: &str) -> Option<JoinKind> {
        let join = normalize_join(join);
        if join.is_empty() {
            return Some(JoinKind::Main);
        }
        self.joins.get(&join).map(|entry| entry.kind)
    }
}

fn insert<Key: std::hash::Hash + Eq, K>(
    map: &mut HashMap<Key, Entry<K>>,
    key: Key,
    entry: Entry<K>,
) -> anyhow::Result<()> {
    if let Some(earlier) = map.get(&key) {
        bail!(
            "line {}: this name is already on line {}",
            entry.line,
            earlier.line
        );
    }
    map.insert(key, entry);
    Ok(())
}

/// Lower case, with runs of whitespace as one space.
fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// A join as the role table names it: lower case, runs of whitespace as one
/// space, and without spaces, brackets, quotes and the punctuation `. , : ;`
/// at the edges. "Feat. ", ", Featuring", "Feat:" and "(Feat.)" become
/// "feat" and "featuring"; "&" and "f/" stay as they are; "," becomes empty.
pub fn normalize_join(join: &str) -> String {
    normalize(join.trim_matches(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '.' | ',' | ':' | ';' | '(' | ')' | '[' | ']' | '"' | '\''
            )
    }))
}
