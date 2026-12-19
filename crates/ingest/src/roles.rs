//! Role names as Discogs writes them, and the role count of phase A.
//!
//! A credit's role is a list such as `Written-By, Producer` or
//! `Vocals [Featuring, Uncredited], Guitar`: roles separated by commas,
//! each with an optional addition in square brackets that may contain
//! commas itself.

use std::collections::HashMap;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::Context;

/// File names of the role count, per level, in the build directory.
pub const TRACK_ROLES_FILE: &str = "roles-track.tsv";
pub const RELEASE_ROLES_FILE: &str = "roles-release.tsv";
/// The same count by base role (see [`base_role`]); written by the survey.
pub const TRACK_BASE_ROLES_FILE: &str = "roles-track-base.tsv";
pub const RELEASE_BASE_ROLES_FILE: &str = "roles-release-base.tsv";

/// The separate roles in a role list, trimmed, as written.
pub fn split_roles(roles: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0i32;
    roles
        .split(move |c| {
            match c {
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
            c == ',' && depth <= 0
        })
        .map(str::trim)
        .filter(|role| !role.is_empty())
}

/// "Vocals [Featuring]" → "vocals": the role without its addition in
/// brackets, in lower case.
pub fn base_role(role: &str) -> String {
    role.split('[')
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase()
}

/// "Vocals [Featuring, Uncredited]" → "featuring", "uncredited": the
/// additions in brackets, in lower case.
pub fn qualifiers(role: &str) -> impl Iterator<Item = String> + '_ {
    role.split('[')
        .skip(1)
        .flat_map(|part| part.split(']').next().unwrap_or_default().split(','))
        .map(|qualifier| qualifier.trim().to_lowercase())
        .filter(|qualifier| !qualifier.is_empty())
}

/// How often each role occurs, as written.
#[derive(Debug, Default)]
pub struct RoleCount {
    tally: Tally,
}

impl RoleCount {
    /// Counts each role in the role list `roles` once.
    pub fn add(&mut self, roles: &str) {
        for role in split_roles(roles) {
            self.tally.add(role);
        }
    }

    /// Writes the count as `count<TAB>role` lines, most frequent first.
    pub fn write(&self, path: &Path) -> anyhow::Result<()> {
        self.tally.write_tsv(path, "role")
    }
}

/// How often each text occurs.
#[derive(Debug, Default)]
pub struct Tally {
    counts: HashMap<String, u64>,
}

impl Tally {
    pub fn add(&mut self, key: &str) {
        match self.counts.get_mut(key) {
            Some(count) => *count += 1,
            None => {
                self.counts.insert(key.to_owned(), 1);
            }
        }
    }

    /// The number of different texts.
    pub fn len(&self) -> usize {
        self.counts.len()
    }

    /// All texts with their count, most frequent first, then alphabetically.
    pub fn sorted(&self) -> Vec<(&str, u64)> {
        let mut rows: Vec<_> = self
            .counts
            .iter()
            .map(|(key, &count)| (key.as_str(), count))
            .collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        rows
    }

    /// Writes `count<TAB><column>` lines, most frequent first.
    pub fn write_tsv(&self, path: &Path, column: &str) -> anyhow::Result<()> {
        let file = std::fs::File::create(path)
            .with_context(|| format!("cannot create {}", path.display()))?;
        let mut out = BufWriter::new(file);
        writeln!(out, "count\t{column}")?;
        for (key, count) in self.sorted() {
            // A role never contains a tab or a newline in practice; make sure
            // one can't break the file.
            let key = key.replace(['\t', '\n', '\r'], " ");
            writeln!(out, "{count}\t{key}")?;
        }
        out.flush()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{base_role, qualifiers, split_roles};

    #[test]
    fn splits_on_commas_outside_brackets() {
        let roles: Vec<_> =
            split_roles("Vocals [Featuring, Uncredited], Written-By ,Producer,").collect();
        assert_eq!(
            roles,
            ["Vocals [Featuring, Uncredited]", "Written-By", "Producer"]
        );
    }

    #[test]
    fn a_role_is_a_base_role_plus_additions_in_brackets() {
        assert_eq!(base_role("Vocals [Featuring, Uncredited]"), "vocals");
        let additions: Vec<_> = qualifiers("Vocals [Featuring, Uncredited]").collect();
        assert_eq!(additions, ["featuring", "uncredited"]);
    }
}
