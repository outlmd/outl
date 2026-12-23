//! Heading level, encoded as a prefix on a block's text.
//!
//! Same convention as [`crate::quote`]: the marker lives **in the
//! block's text** as 1 to 6 `#` followed by one space. Only read-only
//! renderers hide it; the text on disk keeps it.
//!
//! A `#` run without the space is not a heading, so `#tag` stays a tag.

/// Deepest heading level, matching CommonMark.
const MAX_LEVEL: usize = 6;

/// Split a block's raw text into `(level, body)`. `level` is `Some` for
/// 1 to 6 `#` followed by a space, and `body` is what follows that one
/// space. Otherwise `level` is `None` and `body` is the untouched input.
pub fn split_heading(raw: &str) -> (Option<u8>, &str) {
    let hashes = raw.bytes().take_while(|&b| b == b'#').count();
    if !(1..=MAX_LEVEL).contains(&hashes) {
        return (None, raw);
    }
    match raw[hashes..].strip_prefix(' ') {
        Some(body) => (Some(hashes as u8), body),
        None => (None, raw),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_levels_one_to_six() {
        for level in 1..=6u8 {
            let raw = format!("{} Title", "#".repeat(level.into()));
            assert_eq!(split_heading(&raw), (Some(level), "Title"));
        }
    }

    #[test]
    fn non_headings_are_returned_untouched() {
        for raw in ["", "#", "######", "#tag", "####### foo", " # x", "a # b"] {
            assert_eq!(split_heading(raw), (None, raw));
        }
    }

    #[test]
    fn only_one_space_belongs_to_the_marker() {
        assert_eq!(split_heading("# "), (Some(1), ""));
        assert_eq!(split_heading("#  x"), (Some(1), " x"));
    }
}
