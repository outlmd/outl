//! Does a `/` sit inside a bracketed ref the user is still typing?
//!
//! `detect_trigger` walks back from the caret and stops at the first
//! trigger character, so in `[[Read /W` it meets the `/` before the
//! `[[` and opens the slash menu over a page title. Picking a command
//! there runs it where the user meant to finish a link.
//!
//! Its own file because `autocomplete.rs` sits at its frozen size. The
//! rule mirrors `openRefAt` in `@outl/shared/autocomplete`, which the
//! GUI clients ask through `detectSlashContext`: keep the two in step.

/// `true` when `before` (the text up to the `/`) ends inside an
/// unclosed `[[` or `((` on the same line.
pub(crate) fn inside_open_ref(before: &[char]) -> bool {
    for i in (1..before.len()).rev() {
        let pair = (before[i - 1], before[i]);
        if before[i] == '\n' || pair == (']', ']') || pair == (')', ')') {
            return false;
        }
        if pair == ('[', '[') || pair == ('(', '(') {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::inside_open_ref;
    use crate::actions::autocomplete::detect_trigger;
    use crate::state::AutocompleteKind;

    fn trigger(text: &str) -> Option<(AutocompleteKind, String)> {
        let chars: Vec<char> = text.chars().collect();
        detect_trigger(&chars, chars.len())
    }

    /// The terminal's page popup already closes at a space, so what is
    /// left inside an open ref is nothing at all, never a command list.
    #[test]
    fn a_slash_in_an_open_ref_opens_no_command_menu() {
        assert_eq!(trigger("[[Read /W"), None);
        assert_eq!(trigger("[[Read /"), None);
        assert_eq!(trigger("see ((abc /"), None);
    }

    #[test]
    fn a_closed_ref_or_a_new_line_gives_the_slash_back() {
        assert_eq!(
            trigger("[[Read]] /da"),
            Some((AutocompleteKind::SlashCommand, "da".to_string()))
        );
        assert_eq!(
            trigger("[[Read\n/da"),
            Some((AutocompleteKind::SlashCommand, "da".to_string()))
        );
        assert_eq!(
            trigger("nota /date"),
            Some((AutocompleteKind::SlashCommand, "date".to_string()))
        );
    }

    #[test]
    fn the_walk_stops_at_the_nearest_bracket() {
        let chars = |s: &str| s.chars().collect::<Vec<_>>();
        assert!(inside_open_ref(&chars("x [[a ")));
        assert!(!inside_open_ref(&chars("[[a]] b ")));
        assert!(!inside_open_ref(&chars("")));
        assert!(!inside_open_ref(&chars("[")));
    }
}
