//! What a graph's `logseq/config.edn` says that the import acts on.
//!
//! Three keys, read once per `parse`:
//!
//! - `:file/name-format` - how a page file name encodes `/` (see
//!   [`super::names`])
//! - `:journal/file-name-format` - how a journal **file** is named
//! - `:journal/page-title-format` - how a journal's **title** is written
//!   in `[[refs]]`, which is what turns `[[Dec 14th, 2026]]` back into
//!   the journal it points at
//!
//! The shipped `config.edn` carries most keys commented out, so every
//! lookup goes through [`edn_code`]: a `;`-prefixed mention is
//! documentation, not a setting, and reading one would silently change
//! how every page in the graph is read.

use super::names::NameFormat;
use crate::report::ImportReport;
use outl_actions::JournalTitleFormat;
use std::path::Path;

const NAME_FORMAT_KEY: &str = ":file/name-format";
const JOURNAL_FILE_KEY: &str = ":journal/file-name-format";
const JOURNAL_TITLE_KEY: &str = ":journal/page-title-format";

/// The settings the Logseq adapter reads from `config.edn`.
#[derive(Debug)]
pub(super) struct LogseqConfig {
    /// Page file name encoding. Absent or unreadable is triple-lowbar.
    pub(super) name_format: NameFormat,
    /// Journal file stem format; `None` when unset or invalid.
    pub(super) journal_file: Option<JournalTitleFormat>,
    /// Journal title format used inside `[[refs]]`; `None` when unset or
    /// invalid.
    pub(super) journal_title: Option<JournalTitleFormat>,
}

impl Default for LogseqConfig {
    fn default() -> Self {
        Self {
            name_format: NameFormat::TripleLowbar,
            journal_file: None,
            journal_title: None,
        }
    }
}

/// Read `<graph>/logseq/config.edn`.
///
/// A missing or unreadable file is the default config. A journal format
/// that is present but unusable is one `(graph)` warning each, and the
/// key then counts as unset, so the import falls back to what it did
/// before the key was honoured.
pub(super) fn read_config(src: &Path, report: &mut ImportReport) -> LogseqConfig {
    let Ok(text) = std::fs::read_to_string(src.join("logseq").join("config.edn")) else {
        return LogseqConfig::default();
    };
    let code = edn_code(&text);
    LogseqConfig {
        name_format: name_format_in(&code).unwrap_or(NameFormat::TripleLowbar),
        journal_file: journal_format_in(&code, JOURNAL_FILE_KEY, report),
        journal_title: journal_format_in(&code, JOURNAL_TITLE_KEY, report),
    }
}

/// EDN text with every `;` comment removed.
///
/// The one place comments are stripped, so each key is read from the
/// same text and a commented-out key is ignored by all of them.
fn edn_code(text: &str) -> String {
    text.lines()
        .map(|l| match l.find(';') {
            Some(i) => &l[..i],
            None => l,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text following `key`, if the key is present in comment-free code.
fn value_after<'a>(code: &'a str, key: &str) -> Option<&'a str> {
    let at = code.find(key)?;
    Some(code[at + key.len()..].trim_start())
}

/// `:file/name-format <keyword>` from comment-free EDN.
fn name_format_in(code: &str) -> Option<NameFormat> {
    let value = value_after(code, NAME_FORMAT_KEY)?;
    if value.starts_with(":triple-lowbar") {
        return Some(NameFormat::TripleLowbar);
    }
    if value.starts_with(":legacy") {
        return Some(NameFormat::Legacy);
    }
    None
}

/// A journal format key from comment-free EDN.
///
/// Absent is `None` without a word. Present but not a string, or a
/// string outl cannot read as a date pattern, is `None` with one
/// warning: the user wrote something, and the import is not honouring it.
fn journal_format_in(
    code: &str,
    key: &str,
    report: &mut ImportReport,
) -> Option<JournalTitleFormat> {
    let value = value_after(code, key)?;
    let Some(pattern) = edn_string(value) else {
        report.warn(
            "(graph)",
            format!("{key} in logseq/config.edn is not a string - ignored"),
        );
        return None;
    };
    match JournalTitleFormat::parse(&pattern) {
        Ok(format) => Some(format),
        Err(e) => {
            report.warn(
                "(graph)",
                format!("{key} \"{pattern}\" in logseq/config.edn is not usable ({e}) - ignored"),
            );
            None
        }
    }
}

/// The string literal at the start of `value`, unescaped.
fn edn_string(value: &str) -> Option<String> {
    let mut chars = value.strip_prefix('"')?.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => out.push(chars.next()?),
            c => out.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn read(config: &str) -> (LogseqConfig, ImportReport) {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("logseq")).expect("mkdir");
        std::fs::write(dir.path().join("logseq/config.edn"), config).expect("write");
        let mut report = ImportReport::new("logseq");
        let config = read_config(dir.path(), &mut report);
        (config, report)
    }

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 14).expect("date")
    }

    #[test]
    fn the_format_comes_from_config_edn() {
        let name = |t: &str| name_format_in(&edn_code(t));
        assert_eq!(
            name("{:file/name-format :triple-lowbar}"),
            Some(NameFormat::TripleLowbar)
        );
        assert_eq!(
            name("{:file/name-format :legacy}"),
            Some(NameFormat::Legacy)
        );
        assert_eq!(
            name("{:file/name-format\n :legacy}"),
            Some(NameFormat::Legacy)
        );
    }

    /// Logseq ships `config.edn` with most keys commented out. A
    /// `;;`-prefixed mention is documentation, not a setting.
    #[test]
    fn a_commented_out_key_is_not_a_setting() {
        assert_eq!(
            name_format_in(&edn_code(";; :file/name-format :legacy\n{:foo 1}")),
            None
        );
        let (config, report) = read(
            ";; :journal/file-name-format \"dd-MM-yyyy\"\n\
             ;; :journal/page-title-format \"MMM do, yyyy\"\n\
             {:foo 1 ; :journal/page-title-format \"MMM do, yyyy\"\n}",
        );
        assert!(config.journal_file.is_none());
        assert!(config.journal_title.is_none());
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }

    /// No config (or no key) reads as the modern format - see the
    /// `names` module doc for why this does not follow Logseq's default.
    #[test]
    fn a_graph_without_the_key_reads_as_triple_lowbar() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut report = ImportReport::new("logseq");
        let config = read_config(dir.path(), &mut report);
        assert_eq!(config.name_format, NameFormat::TripleLowbar);
        assert!(config.journal_file.is_none());
        let (config, _) = read("{:foo 1}");
        assert_eq!(config.name_format, NameFormat::TripleLowbar);
    }

    #[test]
    fn a_legacy_graph_is_read_as_legacy() {
        let (config, _) = read(";; comment\n{:file/name-format :legacy}\n");
        assert_eq!(config.name_format, NameFormat::Legacy);
    }

    #[test]
    fn both_journal_formats_are_read() {
        let (config, report) = read(
            "{:journal/file-name-format \"dd-MM-yyyy\"\n \
             :journal/page-title-format \"MMM do, yyyy\"}",
        );
        let file = config.journal_file.expect("file format");
        let title = config.journal_title.expect("title format");
        assert_eq!(file.format(day()), "14-12-2026");
        assert_eq!(title.format(day()), "Dec 14th, 2026");
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }

    #[test]
    fn a_quoted_literal_with_an_escaped_quote_is_unescaped() {
        assert_eq!(edn_string(r#""a\"b" rest"#).as_deref(), Some("a\"b"));
        assert_eq!(edn_string("\"never closed"), None);
        assert_eq!(edn_string(":keyword"), None);
    }

    /// An unusable format is one warning per key and the key is unset, so
    /// the import behaves as it did before the key was honoured.
    #[test]
    fn an_invalid_format_warns_once_and_falls_back() {
        let (config, report) = read("{:journal/page-title-format \"QQ do\"}");
        assert!(config.journal_title.is_none());
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
        assert_eq!(report.warnings[0].page, "(graph)");
        assert!(report.warnings[0].detail.contains(JOURNAL_TITLE_KEY));

        let (config, report) = read("{:journal/file-name-format :nope}");
        assert!(config.journal_file.is_none());
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
    }
}
