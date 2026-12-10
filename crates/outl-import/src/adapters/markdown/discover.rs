//! Source discovery for the plain Markdown adapter: the walk, the skip
//! rules and the decoding. Read-only, deterministic (sorted by file
//! name) and never fatal on a single bad file.

use crate::adapter::ImportError;
use crate::report::ImportReport;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Directory names never entered, on top of every dotfile and dot
/// directory (`.git`, `.obsidian`, `.github`, ...). Both hold generated
/// or vendored files that are not the team's docs.
const SKIPPED_DIRS: &[&str] = &["node_modules", "target"];

/// One Markdown file, read once and decoded.
pub(super) struct SourceNote {
    /// Absolute path under the source folder (assets resolve from it).
    pub path: PathBuf,
    /// Path relative to the source folder, `/` separated. Every warning
    /// and the collision policy speak this spelling.
    pub rel: String,
    /// UTF-8 text: BOM stripped, `\n` line endings.
    pub text: String,
}

/// Walk `src` and read every note. Counts each note (or unreadable
/// note) into the reconciliation's page denominator, and says what it
/// did not take in a single aggregate warning.
pub(super) fn discover(
    src: &Path,
    report: &mut ImportReport,
) -> Result<Vec<SourceNote>, ImportError> {
    let mut notes: Vec<SourceNote> = Vec::new();
    let mut others: BTreeMap<String, usize> = BTreeMap::new();
    let mut symlinks = 0usize;
    // `follow_links(false)` is walkdir's default and is spelled out
    // because it is the guarantee: a link pointing out of the folder is
    // never read, so the import cannot be steered to files outside it.
    let walker = walkdir::WalkDir::new(src)
        .min_depth(1)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| !is_skipped(e));
    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                let at = err
                    .path()
                    .map(|p| rel_of(p, src))
                    .unwrap_or_else(|| "(graph)".to_string());
                report.warn(&at, format!("could not walk: {err}"));
                continue;
            }
        };
        let file_type = entry.file_type();
        if file_type.is_symlink() {
            symlinks += 1;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let path = entry.path();
        let rel = rel_of(path, src);
        if !is_note(path) {
            *others.entry(extension_label(path)).or_insert(0) += 1;
            continue;
        }
        report.count_source_pages(1);
        match fs::read(path) {
            Ok(bytes) => {
                let text = decode(&bytes, &rel, report);
                notes.push(SourceNote {
                    path: path.to_path_buf(),
                    rel,
                    text,
                });
            }
            Err(e) => report.skip(rel, format!("could not read: {e}"), 0),
        }
    }
    warn_about_what_was_not_taken(&others, symlinks, report);
    Ok(notes)
}

/// The aggregate `(graph)` warning: other files are not pages, and
/// symlinks are not followed. One line, never one per file.
fn warn_about_what_was_not_taken(
    others: &BTreeMap<String, usize>,
    symlinks: usize,
    report: &mut ImportReport,
) {
    let mut parts: Vec<String> = others.iter().map(|(e, n)| format!("{n} {e}")).collect();
    if symlinks > 0 {
        parts.push(format!("{symlinks} symlinks (not followed)"));
    }
    if parts.is_empty() {
        return;
    }
    report.warn(
        "(graph)",
        format!(
            "not read, and not notes: {}. A file a note links to is still pulled into \
             assets/; dotfiles, node_modules and target are never entered",
            parts.join(", ")
        ),
    );
}

fn is_skipped(entry: &walkdir::DirEntry) -> bool {
    if entry.depth() == 0 {
        return false;
    }
    let Some(name) = entry.file_name().to_str() else {
        return false;
    };
    name.starts_with('.') || (entry.file_type().is_dir() && SKIPPED_DIRS.contains(&name))
}

/// `.md` and `.markdown`, in any case.
fn is_note(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

fn extension_label(path: &Path) -> String {
    match path.extension().and_then(|e| e.to_str()) {
        Some(e) => format!(".{}", e.to_ascii_lowercase()),
        None => "(no extension)".to_string(),
    }
}

fn rel_of(path: &Path, src: &Path) -> String {
    path.strip_prefix(src)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Bytes → the text the adapter works on.
///
/// A UTF-8 BOM is dropped. Invalid UTF-8 is decoded with U+FFFD
/// replacement characters, counted, and warned with the file's path:
/// the page still lands (skipping it would lose a whole document over a
/// stray byte) and the damage is named rather than silent. Line endings
/// become `\n`, because outl writes LF and a lone `\r` would otherwise
/// ride into block text.
pub(super) fn decode(bytes: &[u8], rel: &str, report: &mut ImportReport) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            report.files_decoded_lossy += 1;
            report.warn(
                rel,
                "not valid UTF-8: decoded with U+FFFD replacement characters",
            );
            String::from_utf8_lossy(bytes).into_owned()
        }
    };
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text
    }
}
