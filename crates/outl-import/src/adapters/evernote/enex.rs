//! Finding the `.enex` files and reading their notes.

use std::collections::BTreeMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use base64::Engine;
use chrono::{DateTime, NaiveDateTime, Utc};
use md5::{Digest, Md5};
use quick_xml::events::Event;
use quick_xml::Reader;
use walkdir::WalkDir;

use crate::report::ImportReport;
use crate::ImportError;

/// One `<note>` of an export.
#[derive(Debug, Default)]
pub(super) struct Note {
    pub title: String,
    /// The ENML document, still unparsed.
    pub content: String,
    pub created: Option<DateTime<Utc>>,
    pub updated: Option<DateTime<Utc>>,
    pub tags: Vec<String>,
    pub resources: Vec<Resource>,
    pub notebook: String,
    pub stack: Option<String>,
    pub encrypted: bool,
}

/// One attachment of a note.
#[derive(Debug, Default)]
pub(super) struct Resource {
    /// Lowercase hex MD5 of the bytes, what `<en-media hash>` names.
    pub hash: String,
    pub file_name: Option<String>,
    pub mime: Option<String>,
    /// `None` when the payload did not decode. Empty under `--no-assets`.
    pub bytes: Option<Vec<u8>>,
}

fn is_enex(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("enex"))
}

/// Every `.enex` under `dir`, in name order, hidden entries left out.
fn walk(dir: &Path) -> impl Iterator<Item = walkdir::Result<walkdir::DirEntry>> {
    WalkDir::new(dir)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
        .filter(|e| match e {
            Ok(e) => e.file_type().is_file() && is_enex(e.path()),
            Err(_) => true,
        })
}

pub(super) fn detect(src: &Path) -> bool {
    if src.is_file() {
        return is_enex(src);
    }
    src.is_dir() && walk(src).any(|e| e.is_ok())
}

/// Read every note of `src` (one file, or a directory of notebooks).
pub(super) fn read(
    src: &Path,
    keep_bytes: bool,
    report: &mut ImportReport,
) -> Result<Vec<Note>, ImportError> {
    let files: Vec<(PathBuf, Option<String>)> = if src.is_file() {
        vec![(src.to_path_buf(), None)]
    } else {
        let mut files = Vec::new();
        for entry in walk(src) {
            match entry {
                Ok(e) => files.push((e.path().to_path_buf(), stack_of(src, e.path()))),
                Err(e) => report.warn("(graph)", format!("could not read part of the source: {e}")),
            }
        }
        files
    };
    if files.is_empty() {
        return Err(ImportError::Parse(format!(
            "no .enex file in {}",
            src.display()
        )));
    }
    let mut notes = Vec::new();
    let mut unmapped = BTreeMap::new();
    for (path, stack) in files {
        let notebook = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        for mut note in read_file(&path, keep_bytes, &mut unmapped, report)? {
            note.notebook = notebook.clone();
            note.stack = stack.clone();
            if note.encrypted {
                report.count_source(1, 0);
                report.skip(
                    format!("{}: {}", path.display(), note.title),
                    "the note is encrypted",
                    0,
                );
                continue;
            }
            notes.push(note);
        }
    }
    if !unmapped.is_empty() {
        let fields: Vec<String> = unmapped.iter().map(|(k, n)| format!("{k} ({n})")).collect();
        report.warn(
            "(graph)",
            format!("note metadata not imported: {}", fields.join(", ")),
        );
    }
    Ok(notes)
}

/// The subfolder a notebook sits in, relative to the import root.
fn stack_of(root: &Path, file: &Path) -> Option<String> {
    let parts: Vec<String> = file
        .parent()?
        .strip_prefix(root)
        .ok()?
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn read_file(
    path: &Path,
    keep_bytes: bool,
    unmapped: &mut BTreeMap<String, usize>,
    report: &mut ImportReport,
) -> Result<Vec<Note>, ImportError> {
    let bad = |why: String| ImportError::Parse(format!("{}: {why}", path.display()));
    let file = std::fs::File::open(path).map_err(|e| ImportError::io(path, e))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    let mut buf = Vec::new();
    let mut state = State::default();
    loop {
        match reader
            .read_event_into(&mut buf)
            .map_err(|e| bad(e.to_string()))?
        {
            Event::Start(e) => {
                let name = e.name().0.to_string();
                if state.stack.is_empty() && name != "en-export" {
                    return Err(bad("not an Evernote export".to_string()));
                }
                match name.as_str() {
                    "note" => state.note = Note::default(),
                    "resource" => state.resource = Resource::default(),
                    "content" => {
                        state.note.encrypted = e.attributes().flatten().any(|a| {
                            a.key.0 == "encoding" && a.value.as_ref().starts_with("base64")
                        });
                    }
                    _ => {}
                }
                state.stack.push(name);
                state.text.clear();
                state.seen_root = true;
            }
            Event::Text(e) => state.text.push_str(&e.xml10_content()),
            // A `]]>` inside the ENML splits it into several CDATA runs.
            Event::CData(e) => state.text.push_str(&e.xml10_content()),
            Event::GeneralRef(e) => super::dom::push_entity(&mut state.text, &e),
            Event::End(_) => {
                state.close(keep_bytes, unmapped, report);
                state.text.clear();
            }
            Event::Empty(e) => {
                if state.stack.is_empty() {
                    if e.name().0 != "en-export" {
                        return Err(bad("not an Evernote export".to_string()));
                    }
                    state.seen_root = true;
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if !state.seen_root || !state.stack.is_empty() {
        return Err(bad("truncated or empty export".to_string()));
    }
    Ok(state.notes)
}

/// The element being read and what has been collected so far.
#[derive(Default)]
struct State {
    stack: Vec<String>,
    text: String,
    note: Note,
    resource: Resource,
    notes: Vec<Note>,
    seen_root: bool,
}

impl State {
    fn close(
        &mut self,
        keep_bytes: bool,
        unmapped: &mut BTreeMap<String, usize>,
        report: &mut ImportReport,
    ) {
        let Some(name) = self.stack.pop() else { return };
        let parent = self.stack.last().map(String::as_str).unwrap_or("");
        let text = std::mem::take(&mut self.text);
        let value = text.trim();
        match (parent, name.as_str()) {
            ("en-export", "note") => self.notes.push(std::mem::take(&mut self.note)),
            ("note", "title") => self.note.title = value.to_string(),
            ("note", "content") => self.note.content = text,
            ("note", "created") => self.note.created = date(value, &self.note.title, report),
            ("note", "updated") => self.note.updated = date(value, &self.note.title, report),
            ("note", "tag") if !value.is_empty() => self.note.tags.push(value.to_string()),
            ("note", "resource") => self.note.resources.push(std::mem::take(&mut self.resource)),
            ("note", "tag" | "note-attributes") => {}
            ("resource", "data") => self.decode(value, keep_bytes, report),
            ("resource", "mime") if !value.is_empty() => {
                self.resource.mime = Some(value.to_string());
            }
            ("resource-attributes", "file-name") if !value.is_empty() => {
                self.resource.file_name = Some(value.to_string());
            }
            ("note" | "note-attributes", field) => {
                *unmapped.entry(field.to_string()).or_default() += 1;
            }
            _ => {}
        }
    }

    fn decode(&mut self, data: &str, keep_bytes: bool, report: &mut ImportReport) {
        let packed: String = data.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        match base64::engine::general_purpose::STANDARD.decode(packed) {
            Ok(bytes) => {
                self.resource.hash = Md5::digest(&bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                self.resource.bytes = Some(if keep_bytes { bytes } else { Vec::new() });
            }
            Err(e) => report.warn(
                &self.note.title,
                format!("an attachment is not valid base64: {e}"),
            ),
        }
    }
}

/// Evernote's ISO basic UTC form, `YYYYMMDDTHHMMSSZ`.
fn date(value: &str, note: &str, report: &mut ImportReport) -> Option<DateTime<Utc>> {
    let parsed = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%SZ");
    if parsed.is_err() && !value.is_empty() {
        report.warn(note, format!("unreadable date `{value}`"));
    }
    parsed.ok().map(|d| d.and_utc())
}
