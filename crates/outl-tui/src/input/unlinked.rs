//! The key gate for a focused unlinked-reference row.
//!
//! Many Normal-mode handlers ask only whether the focus is a backlink and
//! otherwise edit the outline's selected block, so on this row the keys
//! are an allowlist: movement, navigation, quit, `g u` and `Enter`. A new
//! key is refused here until it is shown not to write.

use crate::state::{App, Focus};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const HINT: &str = "unlinked reference: Enter links it · j/k move · g u closes";

/// `true` when the key was consumed here and must not reach the Normal
/// handler.
pub(super) fn intercept(app: &mut App, key: KeyEvent) -> bool {
    if !matches!(app.focus, Focus::Unlinked { .. })
        || app.show_help
        || app.pending_page_action.is_some()
    {
        return false;
    }
    let plain = super::is_typed_text(key.modifiers);
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if app.sidebar_focus.is_some() {
        // The sidebar lets keys it does not handle fall through.
        let own = match key.code {
            KeyCode::Char('j' | 'k' | 'g' | 'G' | 'd') => plain,
            KeyCode::Char('e' | 'E') => ctrl,
            KeyCode::Up | KeyCode::Down => plain,
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Enter | KeyCode::Esc => true,
            _ => false,
        };
        return !own && refuse(app);
    }
    if let Some(pending) = app.pending_chord {
        let allowed = matches!(
            (pending, key.code),
            ('g', KeyCode::Char('g' | 'j' | 'u' | '[' | ']'))
                | ('q', KeyCode::Char('q'))
                | ('Z', KeyCode::Char('Z'))
                | ('z', KeyCode::Char('z' | 'f'))
        );
        if allowed {
            return false;
        }
        app.pending_chord = None;
        return refuse(app);
    }
    match key.code {
        KeyCode::Enter if key.modifiers.is_empty() => {
            app.link_focused_unlinked();
            true
        }
        KeyCode::Char('b' | 'B') if ctrl => {
            // Hiding the panel takes the focused row with it.
            app.focus = Focus::Outline;
            false
        }
        KeyCode::Char('d' | 'u' | 'p' | 'f' | 'o' | 'O' | 'e' | 'E') if ctrl => false,
        KeyCode::Char(
            'j' | 'k' | 'G' | 't' | 'q' | 'Z' | 'g' | 'z' | '?' | '[' | ']' | '/' | 'n' | 'N',
        ) if plain => false,
        KeyCode::Up | KeyCode::Down if plain => false,
        KeyCode::PageUp | KeyCode::PageDown | KeyCode::Esc | KeyCode::F(6) => false,
        _ => refuse(app),
    }
}

fn refuse(app: &mut App) -> bool {
    app.status = HINT.into();
    true
}
