//! How a journal date is **drawn**: `[[2026-12-14]]` refs, the journal
//! heading and the sidebar's recent list.
//!
//! `[calendar] journal_title_format` is display only. The slug, the file
//! and the stored ref stay `YYYY-MM-DD`, so every function here returns a
//! label and no caller may hand one back to navigation or to an op.
//!
//! The renderers have many callers without an `App` (inline spans, embeds,
//! backlinks, tables), so the format lives in a per-thread cell and not on
//! `App`, the same shape as `actions/nav/journal_scroll.rs`:
//!
//! - **Who writes it:** the boot read of `outl_config::load().calendar`,
//!   once, validated by `JournalTitleFormat::from_config` (an invalid
//!   pattern warns and degrades to the plain date).
//! - **Who reads it:** the renderers, through [`ref_label`] and
//!   [`journal_heading`].
//! - **How a test gets its own copy:** a `#[cfg(test)]` per-thread cell
//!   that starts unset and never reads the user's `config.toml`; see
//!   `set_for_test`.
//! - **What cleans it up:** nothing, it lives for the process. Like
//!   `week_start`, a change applies on restart.
//!
//! With the format unset both functions return what the TUI has always
//! drawn.

use chrono::NaiveDate;
use outl_actions::{journal_ref_label, journal_title_display, JournalTitleFormat};
use std::borrow::Cow;

#[cfg(not(test))]
thread_local! {
    static FORMAT: std::cell::OnceCell<Option<JournalTitleFormat>> =
        const { std::cell::OnceCell::new() };
}

#[cfg(not(test))]
fn with_format<R>(f: impl FnOnce(Option<&JournalTitleFormat>) -> R) -> R {
    FORMAT.with(|cell| {
        let fmt = cell.get_or_init(|| {
            JournalTitleFormat::from_config(
                outl_config::load().calendar.journal_title_format.as_deref(),
            )
        });
        f(fmt.as_ref())
    })
}

#[cfg(test)]
thread_local! {
    static TEST_FORMAT: std::cell::RefCell<Option<JournalTitleFormat>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn with_format<R>(f: impl FnOnce(Option<&JournalTitleFormat>) -> R) -> R {
    TEST_FORMAT.with(|cell| f(cell.borrow().as_ref()))
}

/// Set (or clear) this test thread's format.
#[cfg(test)]
pub(crate) fn set_for_test(pattern: Option<&str>) {
    let fmt = pattern.map(|p| JournalTitleFormat::parse(p).expect("test pattern is valid"));
    TEST_FORMAT.with(|cell| *cell.borrow_mut() = fmt);
}

/// What to draw for a `[[name]]` ref: the formatted date when a format is
/// set and `name` is a canonical `YYYY-MM-DD` journal slug, else `name`
/// untouched (so a page called `2026-1-5` or `Project` never changes).
pub(crate) fn ref_label(name: &str) -> Cow<'_, str> {
    match with_format(|f| journal_ref_label(name, f)) {
        Some(label) => Cow::Owned(label),
        None => Cow::Borrowed(name),
    }
}

/// The journal heading: `Monday, 2026-12-14` while the format is unset,
/// `Monday, Dec 14th, 2026` with `"MMM do, yyyy"`. The weekday stays in
/// front either way.
pub(crate) fn journal_heading(date: NaiveDate) -> String {
    let format = with_format(|f| f.map(|_| ()));
    match format {
        None => date.format("%A, %Y-%m-%d").to_string(),
        Some(()) => {
            with_format(|f| format!("{}, {}", date.format("%A"), journal_title_display(date, f)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::IconSet;
    use crate::theme::default_theme;
    use crate::view::inline::render_markdown_inline;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 14).expect("valid date")
    }

    #[test]
    fn unset_keeps_the_plain_slug_and_heading() {
        set_for_test(None);
        assert_eq!(ref_label("2026-12-14"), "2026-12-14");
        assert_eq!(journal_heading(day()), "Monday, 2026-12-14");
    }

    #[test]
    fn a_set_format_relabels_only_canonical_journal_slugs() {
        set_for_test(Some("MMM do, yyyy"));
        assert_eq!(ref_label("2026-12-14"), "Dec 14th, 2026");
        assert_eq!(ref_label("2026-1-5"), "2026-1-5");
        assert_eq!(ref_label("Project"), "Project");
        assert_eq!(journal_heading(day()), "Monday, Dec 14th, 2026");
    }

    #[test]
    fn a_ref_span_shows_the_formatted_label_and_keeps_its_style() {
        set_for_test(Some("MMM do, yyyy"));
        let theme = default_theme();
        let index = outl_md::index::WorkspaceIndex::default();
        let spans = render_markdown_inline(
            "see [[2026-12-14]] and [[Project]]",
            &theme,
            &index,
            &IconSet::default(),
        );
        let shown: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(shown, "see Dec 14th, 2026 and Project");
        let label = spans
            .iter()
            .find(|s| s.content == "Dec 14th, 2026")
            .expect("the journal ref is its own span");
        assert_eq!(label.style, theme.ref_link);
    }
}
