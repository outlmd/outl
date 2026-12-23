//! TUI theming — color palette + ratatui [`Style`]s the renderer applies.
//!
//! A [`Theme`] bundles every styled surface in the TUI under semantic names
//! (`ref_link`, `tag_link`, `bold`, `code`, `cursor_block`, ...) so screen
//! code never references hard-coded colors. Built-in presets cover the
//! common terminal taste palettes; users override via `.outl/config.toml`:
//!
//! ```toml
//! [theme]
//! preset = "dracula"
//! ```
//!
//! Or temporarily via the CLI: `outl --theme nord --path ~/notes`.
//!
//! Adding a preset means adding a `themes/<family>.toml` to the
//! `outl-theme` crate. The render path doesn't need to change.

use outl_theme::Palette;
use ratatui::style::{Color, Modifier, Style};

/// Convert a `#rrggbb` palette string into a ratatui [`Color`].
///
/// Malformed input degrades to [`Color::Reset`] instead of panicking
/// so a bad config never blocks the TUI from booting. The
/// `outl-theme` crate has a test guard (`every_palette_field_is_hex`)
/// that catches a typo before it gets here.
fn hex_to_color(s: &str) -> Color {
    match outl_theme::palette::parse_hex(s) {
        Some((r, g, b)) => Color::Rgb(r, g, b),
        None => Color::Reset,
    }
}

/// Build a `Theme` from a shared `Palette`.
///
/// Modifiers (`BOLD` on `bold`, `UNDERLINED` on links, `ITALIC` on
/// `italic`, `CROSSED_OUT` on `strike`) are consistent across every
/// preset — only the hues vary — so the formula is hard-coded here.
/// A new field in the palette = a new field in `Theme` + a line
/// below. The one modifier applied outside this function is
/// [`Theme::cursor_caret_on_char`], and it lives in this file for the
/// same reason: a modifier decided in a view module is a second owner
/// of the formula.
fn theme_from_palette(p: &Palette) -> Theme {
    Theme {
        name: p.name.clone(),
        background: hex_to_color(&p.bg),
        foreground: hex_to_color(&p.fg),
        bullet: Style::default().fg(hex_to_color(&p.fg_dimmer)),
        selected_bullet: Style::default()
            .fg(hex_to_color(&p.selected_bullet_fg))
            .bg(hex_to_color(&p.selected_bullet_bg))
            .add_modifier(Modifier::BOLD),
        cursor_block: Style::default()
            .fg(hex_to_color(&p.cursor_block_fg))
            .bg(hex_to_color(&p.cursor_block_bg))
            .add_modifier(Modifier::BOLD),
        cursor_caret: Style::default()
            .fg(hex_to_color(&p.cursor_caret_fg))
            .add_modifier(Modifier::BOLD),
        ref_link: Style::default()
            .fg(hex_to_color(&p.ref_link_fg))
            .add_modifier(Modifier::UNDERLINED),
        tag_link: Style::default()
            .fg(hex_to_color(&p.tag_link_fg))
            .add_modifier(Modifier::UNDERLINED),
        md_link: Style::default()
            .fg(hex_to_color(&p.md_link_fg))
            .add_modifier(Modifier::UNDERLINED),
        bold: Style::default()
            .fg(hex_to_color(&p.bold_fg))
            .add_modifier(Modifier::BOLD),
        italic: Style::default()
            .fg(hex_to_color(&p.italic_fg))
            .add_modifier(Modifier::ITALIC),
        strike: Style::default()
            .fg(hex_to_color(&p.strike_fg))
            .add_modifier(Modifier::CROSSED_OUT),
        highlight: Style::default()
            .bg(hex_to_color(&p.highlight_bg))
            .fg(hex_to_color(&p.highlight_fg)),
        code: Style::default().fg(hex_to_color(&p.code_fg)),
        todo_open: Style::default()
            .fg(hex_to_color(&p.todo_open_fg))
            .add_modifier(Modifier::BOLD),
        todo_done: Style::default()
            .fg(hex_to_color(&p.todo_done_fg))
            .add_modifier(Modifier::BOLD),
        todo_done_body: Style::default()
            .fg(hex_to_color(&p.todo_done_body_fg))
            .add_modifier(Modifier::CROSSED_OUT),
        property_key: Style::default().fg(hex_to_color(&p.property_key_fg)),
        property_value: Style::default().fg(hex_to_color(&p.property_value_fg)),
        heading: Style::default()
            .fg(hex_to_color(&p.heading_fg))
            .add_modifier(Modifier::BOLD),
        dim: Style::default().fg(hex_to_color(&p.dim_fg)),
        border: Style::default().fg(hex_to_color(&p.border)),
        hint: Style::default().fg(hex_to_color(&p.hint)),
        status_normal: Style::default()
            .fg(hex_to_color(&p.status_normal_fg))
            .bg(hex_to_color(&p.status_normal_bg))
            .add_modifier(Modifier::BOLD),
        status_insert: Style::default()
            .fg(hex_to_color(&p.status_insert_fg))
            .bg(hex_to_color(&p.status_insert_bg))
            .add_modifier(Modifier::BOLD),
        status_visual: Style::default()
            .fg(hex_to_color(&p.status_visual_fg))
            .bg(hex_to_color(&p.status_visual_bg))
            .add_modifier(Modifier::BOLD),
        status_message: Style::default().fg(hex_to_color(&p.status_message_fg)),
        destructive: Style::default().fg(hex_to_color(&p.destructive)),
        help_title: Style::default()
            .fg(hex_to_color(&p.help_title_fg))
            .add_modifier(Modifier::BOLD),
        popup_bg: hex_to_color(&p.bg_elev),
        list_selected: Style::default()
            .fg(hex_to_color(&p.list_selected_fg))
            .bg(hex_to_color(&p.list_selected_bg))
            .add_modifier(Modifier::BOLD),
    }
}

/// All styled surfaces the TUI knows how to paint.
///
/// Add a field here only when there's a *semantic* surface to name. If
/// two surfaces want exactly the same style, share the field. Don't add
/// `inner_bold_in_quote` and other compound names — keep it flat.
#[derive(Debug, Clone)]
pub struct Theme {
    /// User-visible preset name.
    pub name: String,
    /// Background of the alternate screen.
    pub background: Color,
    /// Base body-text color painted across the canvas together with
    /// `background`. `Color::Reset` on the ANSI presets
    /// (`default-dark`, `light`) so the terminal's own colors show
    /// through; a concrete RGB on every palette-derived preset so a
    /// light theme stays readable on a dark terminal (and vice
    /// versa).
    pub foreground: Color,

    // --- bullets / outline ---
    /// Plain `-` bullet when not selected.
    pub bullet: Style,
    /// Bullet of the currently selected block.
    pub selected_bullet: Style,
    /// Single-char block cursor (vim style) in Normal mode.
    pub cursor_block: Style,
    /// Insert-mode caret past the end of the line, drawn as a `▏`.
    /// On a character the caret uses
    /// [`Theme::cursor_caret_on_char`] instead.
    pub cursor_caret: Style,

    // --- inline tokens (consumed by render_markdown_inline / highlight_inline) ---
    /// `[[page]]` references (pretty: name only; raw: with brackets).
    pub ref_link: Style,
    /// `#tag` references.
    pub tag_link: Style,
    /// `[text](url)` standard markdown link (text only in pretty mode).
    pub md_link: Style,
    /// `**bold**` inner text.
    pub bold: Style,
    /// `*italic*` / `_italic_` inner text.
    pub italic: Style,
    /// `~~strike~~` inner text.
    pub strike: Style,
    /// `==highlight==` inner text (Roam `^^highlight^^` on import).
    pub highlight: Style,
    /// `` `code` `` inner text.
    pub code: Style,
    /// Style for unfinished `TODO` prefix on a block.
    pub todo_open: Style,
    /// Style for finished `DONE` prefix on a block.
    pub todo_done: Style,
    /// Body text of a TODO block (carries `dim` for DONE).
    pub todo_done_body: Style,

    // --- structural surfaces ---
    /// `key:: value` property lines (the key part).
    pub property_key: Style,
    /// `key:: value` property lines (the value part).
    pub property_value: Style,
    /// Page heading shown in the main header, and the base of the two
    /// top block-heading levels ([`Theme::heading_level`]).
    pub heading: Style,
    /// Dim, used for delimiters in raw render (`**`, `~~`, etc).
    pub dim: Style,

    // --- chrome ---
    /// Borders around panels.
    pub border: Style,
    /// Hint line in the footer.
    pub hint: Style,
    /// Mode badge in Normal mode.
    pub status_normal: Style,
    /// Mode badge in Insert mode.
    pub status_insert: Style,
    /// Mode badge in Visual mode (S2.2).
    pub status_visual: Style,
    /// Transient status messages (saved, error...).
    pub status_message: Style,
    /// Something the user cannot undo by waiting: a page that stopped
    /// syncing, a delete confirmation.
    ///
    /// `Palette::destructive`, and the reason this is a slot rather
    /// than a `Color::Red` literal is invariant 13 — the GUI banner for
    /// the same condition is already painted from that field, and two
    /// surfaces picking their own red for one fact is how a theme ends
    /// up meaning different things per client. Distinct from
    /// `status_message` (which carries `warn`): warn is "look at this",
    /// destructive is "this does not fix itself".
    pub destructive: Style,
    /// Section titles in the help popup.
    pub help_title: Style,
    /// Popup background (quick switcher, command palette, help).
    pub popup_bg: Color,

    // --- accent rails ---
    /// Highlight bar when an item is selected in a list popup.
    pub list_selected: Style,
}

impl Theme {
    /// The Insert-mode caret when it sits *on* a character.
    ///
    /// The caret marks the cell it precedes instead of printing a `▏`
    /// of its own: a glyph spliced between two characters costs a
    /// terminal column, and the whole tail of the line shifts one cell
    /// right for as long as the cursor sits there
    /// ([#320](https://github.com/outlmd/outl/issues/320)).
    ///
    /// The underline is load-bearing, not decoration. `cursor_caret`
    /// is a foreground colour, and a foreground colour paints nothing
    /// on a space — which is where a caret in prose spends much of its
    /// time. It also paints nothing in the four presets whose
    /// `cursor_caret_fg` *is* `fg` (`light`, `dracula`, `nord`,
    /// `monokai`) and in the two ANSI themes over a terminal already
    /// using that foreground. There the underline is the whole cursor.
    ///
    /// Known gap, recorded rather than fixed: the caret styles a
    /// single `char`, not a grapheme cluster. Parked on a zero-width
    /// continuation code point (a combining accent, a ZWJ inside an
    /// emoji sequence) it paints a zero-width cell and disappears.
    /// Closing it properly needs grapheme segmentation, which is not
    /// a dependency of this workspace today.
    pub fn cursor_caret_on_char(&self) -> Style {
        self.cursor_caret.add_modifier(Modifier::UNDERLINED)
    }

    /// Body style of a Markdown heading block, `level` being 1 to 6.
    ///
    /// Built from existing slots. The modifiers keep the levels apart
    /// on the ANSI presets, where `heading` carries no colour.
    pub fn heading_level(&self, level: u8) -> Style {
        match level {
            1 => self.heading.add_modifier(Modifier::UNDERLINED),
            2 => self.heading,
            3 => self.bold,
            4 => self.bold.add_modifier(Modifier::ITALIC),
            5 => self.dim.add_modifier(Modifier::BOLD),
            _ => self.dim.add_modifier(Modifier::BOLD | Modifier::ITALIC),
        }
    }

    /// A find-in-page match on an outline row.
    ///
    /// Modifiers, not a colour, on purpose. `highlight` already means
    /// `==mark==`, and giving a palette token a second meaning is what
    /// invariant 13 forbids; a new `Palette` field would break every
    /// user theme written without `extends`. `REVERSED` reads in every
    /// preset, ANSI included, because it swaps whatever the row's own
    /// colours are. A colour token can replace this here, in one place.
    ///
    /// Painted *over* the row's base style (`base.patch(..)`), so a ref
    /// inside a match keeps its hue.
    pub fn find_match(&self) -> Style {
        Style::default().add_modifier(Modifier::REVERSED)
    }

    /// The match the cursor is on: [`Theme::find_match`] plus bold and
    /// underline, so it stands out among the others without a colour.
    pub fn find_match_current(&self) -> Style {
        self.find_match()
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    }

    /// Base style for elevated surfaces (popups, toasts): `popup_bg`
    /// background plus the theme's base text color. Every overlay
    /// paints this before its content so unstyled spans inherit a
    /// readable foreground instead of the terminal's default — which
    /// may have no contrast against `popup_bg` (light theme on a
    /// dark terminal and vice versa).
    pub fn popup_style(&self) -> Style {
        Style::default().fg(self.foreground).bg(self.popup_bg)
    }
}

/// List of preset names exposed to users (CLI / config / `outl theme list`).
///
/// Re-exported from [`outl_theme::preset_names`], which is the owner: the
/// names are derived from the theme files themselves. The TUI renders
/// these through ratatui `Style`s rather than hex, but *which presets
/// exist* is one fact, and it used to be declared here as a second
/// identical array — with `outl theme list` reading this copy while the
/// GUI read the other one.
pub use outl_theme::preset_names;

/// Look up a built-in preset by name.
///
/// Name resolution belongs to [`outl_theme::Registry`] — case folding,
/// the derived `-dark` / `-light` suffixes, the bare family name and the
/// legacy spellings are all answered there. This used to be a second
/// `match` with its own alias list, and `crates/outl-tui/tests/theme_parity.rs`
/// existed because the two could disagree.
pub fn by_name(name: &str) -> Option<Theme> {
    outl_theme::Registry::builtin()
        .by_name(name)
        .map(from_palette)
}

/// Render any palette as a `Theme`, including one that came from the
/// user's own `themes/` directory.
///
/// The two ANSI presets are the exception and stay hand-built: they use
/// ratatui's *named* colours (`Color::Reset`, `Color::Cyan`) so the
/// terminal's own palette shows through, which is the whole point of
/// having them. Every other preset derives from its hex.
pub fn from_palette(p: &Palette) -> Theme {
    match p.name.as_str() {
        "ansi" => default_dark(),
        "ansi-light" => light(),
        _ => theme_from_palette(p),
    }
}

/// Default fallback when nothing is configured — the brand preset.
pub fn default_theme() -> Theme {
    from_palette(&outl_theme::default())
}

// --- presets -------------------------------------------------------------

/// Default dark — the original outl-tui palette.
pub fn default_dark() -> Theme {
    Theme {
        name: "ansi".into(),
        background: Color::Reset,
        foreground: Color::Reset,
        bullet: Style::default().fg(Color::DarkGray),
        selected_bullet: Style::default()
            .fg(Color::Black)
            .bg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
        cursor_block: Style::default()
            .fg(Color::Black)
            .bg(Color::White)
            .add_modifier(Modifier::BOLD),
        cursor_caret: Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD),
        ref_link: Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::UNDERLINED),
        tag_link: Style::default()
            .fg(Color::Magenta)
            .add_modifier(Modifier::UNDERLINED),
        md_link: Style::default()
            .fg(Color::Blue)
            .add_modifier(Modifier::UNDERLINED),
        bold: Style::default().add_modifier(Modifier::BOLD),
        italic: Style::default().add_modifier(Modifier::ITALIC),
        strike: Style::default().add_modifier(Modifier::CROSSED_OUT),
        highlight: Style::default().bg(Color::Yellow).fg(Color::Black),
        code: Style::default().fg(Color::Green),
        todo_open: Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
        todo_done: Style::default()
            .fg(Color::Green)
            .add_modifier(Modifier::BOLD),
        todo_done_body: Style::default()
            .fg(Color::DarkGray)
            .add_modifier(Modifier::CROSSED_OUT),
        property_key: Style::default().fg(Color::DarkGray),
        property_value: Style::default().fg(Color::Gray),
        heading: Style::default().add_modifier(Modifier::BOLD),
        dim: Style::default().fg(Color::DarkGray),
        border: Style::default().fg(Color::DarkGray),
        hint: Style::default().fg(Color::Gray),
        status_normal: Style::default()
            .fg(Color::Black)
            .bg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
        status_insert: Style::default()
            .fg(Color::Black)
            .bg(Color::Green)
            .add_modifier(Modifier::BOLD),
        status_visual: Style::default()
            .fg(Color::Black)
            .bg(Color::Magenta)
            .add_modifier(Modifier::BOLD),
        status_message: Style::default().fg(Color::Yellow),
        destructive: Style::default().fg(Color::Red),
        help_title: Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
        popup_bg: Color::Black,
        list_selected: Style::default()
            .fg(Color::Black)
            .bg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    }
}

/// Light theme — for high-brightness terminals.
pub fn light() -> Theme {
    Theme {
        name: "ansi-light".into(),
        background: Color::Reset,
        foreground: Color::Reset,
        bullet: Style::default().fg(Color::Gray),
        selected_bullet: Style::default()
            .fg(Color::White)
            .bg(Color::Blue)
            .add_modifier(Modifier::BOLD),
        cursor_block: Style::default()
            .fg(Color::White)
            .bg(Color::Black)
            .add_modifier(Modifier::BOLD),
        cursor_caret: Style::default()
            .fg(Color::Black)
            .add_modifier(Modifier::BOLD),
        ref_link: Style::default()
            .fg(Color::Blue)
            .add_modifier(Modifier::UNDERLINED),
        tag_link: Style::default()
            .fg(Color::Red)
            .add_modifier(Modifier::UNDERLINED),
        md_link: Style::default()
            .fg(Color::Blue)
            .add_modifier(Modifier::UNDERLINED),
        bold: Style::default()
            .fg(Color::Black)
            .add_modifier(Modifier::BOLD),
        italic: Style::default()
            .fg(Color::Black)
            .add_modifier(Modifier::ITALIC),
        strike: Style::default().add_modifier(Modifier::CROSSED_OUT),
        highlight: Style::default().bg(Color::Yellow).fg(Color::Black),
        code: Style::default().fg(Color::Magenta),
        todo_open: Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        todo_done: Style::default()
            .fg(Color::Green)
            .add_modifier(Modifier::BOLD),
        todo_done_body: Style::default()
            .fg(Color::Gray)
            .add_modifier(Modifier::CROSSED_OUT),
        property_key: Style::default().fg(Color::Gray),
        property_value: Style::default().fg(Color::DarkGray),
        heading: Style::default()
            .fg(Color::Black)
            .add_modifier(Modifier::BOLD),
        dim: Style::default().fg(Color::Gray),
        border: Style::default().fg(Color::Gray),
        hint: Style::default().fg(Color::DarkGray),
        status_normal: Style::default()
            .fg(Color::White)
            .bg(Color::Blue)
            .add_modifier(Modifier::BOLD),
        status_insert: Style::default()
            .fg(Color::White)
            .bg(Color::Green)
            .add_modifier(Modifier::BOLD),
        status_visual: Style::default()
            .fg(Color::White)
            .bg(Color::Magenta)
            .add_modifier(Modifier::BOLD),
        status_message: Style::default().fg(Color::Yellow),
        destructive: Style::default().fg(Color::Red),
        help_title: Style::default()
            .fg(Color::Blue)
            .add_modifier(Modifier::BOLD),
        popup_bg: Color::White,
        list_selected: Style::default()
            .fg(Color::White)
            .bg(Color::Blue)
            .add_modifier(Modifier::BOLD),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_preset_resolves() {
        for name in preset_names() {
            assert!(by_name(name).is_some(), "preset {name} should resolve");
        }
    }

    #[test]
    fn lookup_is_case_and_separator_insensitive() {
        assert!(by_name("Dracula").is_some());
        assert!(by_name("DRACULA").is_some());
        assert!(by_name("solarized_dark").is_some());
        assert!(by_name("Solarized Dark").is_some());
        assert!(by_name("default-dark").is_some());
    }

    #[test]
    fn unknown_preset_returns_none() {
        assert!(by_name("vampire").is_none());
        assert!(by_name("").is_none());
    }

    #[test]
    fn find_styles_carry_no_colour_so_every_preset_keeps_its_hues() {
        for name in preset_names() {
            let t = by_name(name).unwrap();
            for style in [t.find_match(), t.find_match_current()] {
                assert_eq!((style.fg, style.bg), (None, None), "{name}");
                assert!(style.add_modifier.contains(Modifier::REVERSED));
            }
            assert_ne!(
                t.find_match(),
                t.find_match_current(),
                "{name}: the current match must be told apart"
            );
        }
    }

    #[test]
    fn theme_name_matches_preset_id() {
        // Catches the "shipped Monokai but typo'd its name" class of bug.
        for name in preset_names() {
            let t = by_name(name).unwrap();
            assert_eq!(
                t.name, name,
                "preset {name} resolved to a theme with name {}",
                t.name
            );
        }
    }
}
