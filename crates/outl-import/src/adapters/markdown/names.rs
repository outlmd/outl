//! Page titles and the collision policy.
//!
//! The title is the frontmatter `title`, else the leading `# H1` (cut
//! from the body only when it becomes the title), else the file stem.
//! Then two files that would land on one page are told apart: outl
//! resolves `[[Name]]` by slug, so a second page with the same visible
//! title is unreachable, and twenty `README.md` files must not be twenty
//! pages named "README".

use super::discover::SourceNote;
use crate::report::ImportReport;
use outl_md::frontmatter::{extract_leading_h1, split_frontmatter};
use outl_md::slug::slugify;
use std::collections::{BTreeMap, HashSet};

/// A note with its title decided and its frontmatter split off.
pub(super) struct Prepared<'a> {
    pub note: &'a SourceNote,
    /// Visible page title. Unique by slug once [`assign_unique_titles`]
    /// has run.
    pub title: String,
    /// Frontmatter properties, Obsidian's policy.
    pub props: Vec<(String, String)>,
    /// Markdown body: no frontmatter, and no H1 when it became the title.
    pub body: String,
}

/// Split the frontmatter and pick the title. Malformed YAML is restored
/// verbatim into the body with a warning, never dropped.
pub(super) fn prepare<'a>(note: &'a SourceNote, report: &mut ImportReport) -> Prepared<'a> {
    let (frontmatter, body_after_fm) = split_frontmatter(&note.text);
    let (fm_title, props, body) = match frontmatter.as_deref() {
        Some(yaml) => match super::super::obsidian::parse_obsidian_frontmatter(yaml) {
            Some(fm) => {
                report.artifacts_stripped += fm.dropped;
                (fm.title, fm.props, body_after_fm)
            }
            None => {
                report.artifacts_stripped += 1;
                report.warn(
                    &note.rel,
                    "malformed YAML frontmatter restored verbatim into the body",
                );
                (
                    None,
                    Vec::new(),
                    format!("---\n{yaml}---\n\n{body_after_fm}"),
                )
            }
        },
        None => (None, Vec::new(), body_after_fm),
    };
    let (title, body) = match fm_title {
        Some(t) => (t, body),
        None => match extract_leading_h1(&body) {
            (Some(h1), rest) => (h1, rest),
            (None, _) => (file_stem(note), body),
        },
    };
    Prepared {
        note,
        title,
        props,
        body,
    }
}

fn file_stem(note: &SourceNote) -> String {
    let name = note.rel.rsplit('/').next().unwrap_or(&note.rel);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    if stem.is_empty() { name } else { stem }.to_string()
}

/// Make every title distinct by slug.
///
/// Files sharing a slug (so `Foo.md` and `foo.md` on a case-insensitive
/// disk, many `README.md`, one H1 used twice) are ordered by relative
/// path. The lex-smallest keeps the bare title; each other gets
/// `"<title> (<parent dir>)"`, or `"<title> (<file name>)"` when the
/// parent is the root or the winner's own. A final loop adds ` (2)`,
/// ` (3)` so a derived title can never land on another page's. Each rename
/// is counted as a slug collision and warned by path.
pub(super) fn assign_unique_titles(pages: &mut [Prepared<'_>], report: &mut ImportReport) {
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, p) in pages.iter().enumerate() {
        groups.entry(slugify(&p.title)).or_default().push(i);
    }
    // Every natural slug is reserved before any suffix is invented, so a
    // derived title bumps rather than steals a real page's name.
    let mut used: HashSet<String> = groups.keys().cloned().collect();
    for members in groups.values_mut().filter(|m| m.len() > 1) {
        members.sort_by(|&a, &b| pages[a].note.rel.cmp(&pages[b].note.rel));
        let winner_parent = parent_of(&pages[members[0]].note.rel).to_string();
        for &i in &members[1..] {
            let base = pages[i].title.clone();
            let parent = parent_of(&pages[i].note.rel);
            let qualifier = if parent.is_empty() || parent == winner_parent {
                file_name_of(&pages[i].note.rel)
            } else {
                parent
            };
            let mut candidate = format!("{base} ({qualifier})");
            let mut n = 2;
            while used.contains(&slugify(&candidate)) {
                candidate = format!("{base} ({qualifier}) ({n})");
                n += 1;
            }
            used.insert(slugify(&candidate));
            report.slug_collisions += 1;
            report.warn(
                &pages[i].note.rel,
                format!("title collides with another page, renamed to `{candidate}`"),
            );
            pages[i].title = candidate;
        }
    }
}

fn parent_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(p, _)| p)
}

fn file_name_of(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}
