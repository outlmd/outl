//! Note titles: the link index and the unique page title of every note.

use std::collections::{BTreeMap, HashSet};

use chrono::NaiveDate;
use outl_md::slugify;

use super::enex::Note;
use crate::report::ImportReport;

pub(super) struct Titles {
    /// Page title of each note, in note order.
    assigned: Vec<String>,
    /// Exact source title → the notes carrying it.
    by_title: BTreeMap<String, Vec<usize>>,
}

/// A title on one line: a line break would cut `title::` short.
pub(super) fn normalize(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Titles {
    pub fn new(notes: &[Note], report: &mut ImportReport) -> Self {
        let titles: Vec<String> = notes
            .iter()
            .map(|n| match normalize(&n.title) {
                t if t.is_empty() => "Untitled".to_string(),
                t => t,
            })
            .collect();
        let mut by_title: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, title) in titles.iter().enumerate() {
            by_title.entry(title.clone()).or_default().push(i);
        }
        warn_duplicates(notes, &by_title, report);

        // Natural slugs are reserved first, so a suffixed title never
        // takes the page of a note that is really called that.
        let reserved: HashSet<String> = titles.iter().map(|t| slugify(t)).collect();
        let mut used = HashSet::new();
        let assigned = titles
            .iter()
            .zip(notes)
            .map(|(title, note)| {
                if used.insert(slugify(title)) {
                    return title.clone();
                }
                let base = format!("{title} ({})", note.notebook);
                let mut candidate = base.clone();
                let mut n = 2;
                while reserved.contains(&slugify(&candidate)) || !used.insert(slugify(&candidate)) {
                    candidate = format!("{base} ({n})");
                    n += 1;
                }
                report.slug_collisions += 1;
                report.warn(
                    title,
                    format!("another note takes this page name, imported as `{candidate}`"),
                );
                candidate
            })
            .collect();
        Self { assigned, by_title }
    }

    pub fn assigned(&self) -> &[String] {
        &self.assigned
    }

    /// The page an `evernote:///` link labelled `text` points at, or why
    /// it cannot be told.
    pub fn resolve(&self, text: &str) -> Result<&str, &'static str> {
        match self.by_title.get(&normalize(text)).map(Vec::as_slice) {
            None => Err("no note has that title"),
            Some([one]) => {
                let title = &self.assigned[*one];
                // `[[2024-01-15]]` opens the journal, not the note.
                if title.contains("[[")
                    || title.contains("]]")
                    || NaiveDate::parse_from_str(title, "%Y-%m-%d").is_ok()
                {
                    Err("the title cannot be written as a page link")
                } else {
                    Ok(title)
                }
            }
            Some(_) => Err("several notes have that title"),
        }
    }
}

/// One warning, first in the report, so a `--dry-run` shows every
/// duplicate before anything else can push it off the summary.
fn warn_duplicates(
    notes: &[Note],
    by_title: &BTreeMap<String, Vec<usize>>,
    report: &mut ImportReport,
) {
    let listed: Vec<String> = by_title
        .iter()
        .filter(|(_, at)| at.len() > 1)
        .map(|(title, at)| {
            let notebooks: Vec<&str> = at.iter().map(|i| notes[*i].notebook.as_str()).collect();
            format!("`{title}` ({})", notebooks.join(", "))
        })
        .collect();
    if listed.is_empty() {
        return;
    }
    report.warn(
        "(graph)",
        format!(
            "duplicate note titles, rename them in Evernote to keep links to them: {}",
            listed.join("; ")
        ),
    );
    report.warnings.rotate_right(1);
}
