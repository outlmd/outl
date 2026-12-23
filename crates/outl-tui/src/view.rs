//! ratatui rendering: turn the current `App` into a frame.
//!
//! This file is the orchestrator — it composes the panels but delegates
//! the actual painting to siblings:
//!
//! - `ahead_of_log_banner` — the page has stopped syncing (invariant
//!   8's refusal, the one banner that outlives focus mode).
//! - `overlays` — every modal popup (quick switcher, search, slash,
//!   command bar, error, help, inline autocomplete).
//! - `properties` — the `g p` property editor popup.
//! - `outline` — the current page's block tree.
//! - `find` / `find_highlight` — the find-in-page bar, and the match
//!   marks it paints on outline rows.
//! - `plugin_page_view` — a plugin's text view of the page, above the
//!   outline.
//! - `backlinks` — the inline backlinks section below the outline.
//! - `inline` — span-level markdown (used by `outline` and
//!   `backlinks`).
//! - `table` — the pretty reading of a markdown-table block: column
//!   padding, `│` separators, a drawn rule row.
//!
//! Only `render_app` is callable from outside the module — the rest is
//! `pub(crate)` for cross-file reuse inside `view/`.

mod ahead_of_log_banner;
mod autolink;
pub(crate) mod backlinks;
mod block_refs;
mod chrome;
pub(crate) mod date_picker;
mod edit_line;
mod embed;
mod find;
mod find_highlight;
#[cfg(test)]
mod follow_cursor_tests;
mod inline;
mod journal_label;
mod multiline_inline;
mod namespace;
pub(crate) mod outline;
pub(crate) mod overlays;
mod plugin_page_view;
mod properties;
pub(crate) mod row_chrome;
mod sidebar;
mod sync_panel;
mod table;
mod toasts;
mod trash;
mod unlinked;
mod warnings_banner;
mod window;
mod wrap;

use crate::state::{App, Focus, Overlay, View};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::widgets::{
    Block, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

// Inline-rendering helpers used by tests in `app.rs` — keep them
// reachable via `crate::view::…` for backwards compat with the
// pre-split layout.
#[cfg(test)]
pub(crate) use inline::{highlight_inline, render_markdown_inline};

// Re-export the help-tabs constant so `input` can compute the tab
// count without needing the whole `overlays` module visible.
pub(crate) use overlays::HELP_TABS;

// Re-export the single-embed predicate so the actions layer can tell a
// query-result row (a block that *is* one `!((blk-…))` token) apart from
// an ordinary block, without reaching into the private `embed` module.
pub(crate) use embed::embed_only_handle;

pub(crate) fn render_app(f: &mut ratatui::Frame<'_>, app: &mut App) {
    let area = f.area();
    // Reset the whole frame buffer before composing the new view.
    //
    // Without this, navigating from a long page (many outline lines +
    // multi-block backlinks) to a shorter one leaves behind the cells
    // ratatui's diff renderer thinks are still up to date — the new
    // paint covers fewer rows than the previous one. The leftover
    // cells look like random truncated text after a journal switch,
    // an empty page, or a TUI resize while a popup was up.
    //
    // `Clear` writes the default background style across `area`, so
    // every subsequent `render_widget` paints onto a known-empty
    // buffer. The cost is one extra full-area write per frame, which
    // is well inside the 60fps budget the TUI targets.
    f.render_widget(Clear, area);
    // Paint the theme's canvas (background + base text color) across
    // the whole frame. On the palette-derived RGB presets this is what
    // makes a light theme readable on a dark terminal (and vice
    // versa): spans that don't set an explicit fg/bg inherit these
    // cell attributes instead of the terminal's defaults. The two
    // ANSI presets (`default-dark`, `light`) carry `Color::Reset`
    // here, so for them this paint is a no-op and the terminal's own
    // palette keeps showing through — that behavior is intentional
    // and documented in docs/theming.md.
    f.render_widget(
        Block::default().style(
            ratatui::style::Style::default()
                .fg(app.theme.foreground)
                .bg(app.theme.background),
        ),
        area,
    );
    render_main(f, area, app);

    // Overlays draw on top of everything else.
    match &app.overlay {
        Some(Overlay::QuickSwitch(qs)) => overlays::render_quick_switch(f, area, app, qs),
        Some(Overlay::Search(s)) => overlays::render_search_overlay(f, area, app, s),
        Some(Overlay::Command(c)) => overlays::render_command_bar(f, area, app, c),
        Some(Overlay::Error(e)) => overlays::render_error_overlay(f, area, app, e),
        Some(Overlay::Slash(s)) => overlays::render_slash_overlay(f, area, app, s),
        Some(Overlay::TemplatePicker(tp)) => overlays::render_template_picker(f, area, app, tp),
        Some(Overlay::Reminders(r)) => overlays::render_reminders(f, area, app, r),
        Some(Overlay::PluginSettings(ps)) => overlays::render_plugin_settings(f, area, app, ps),
        Some(Overlay::Properties(p)) => properties::render_properties(f, area, app, p),
        Some(Overlay::SyncPanel(s)) => sync_panel::render_sync_panel(f, area, app, s),
        Some(Overlay::Trash(t)) => trash::render_trash(f, area, app, t),
        Some(Overlay::BlockRefs(b)) => block_refs::render_block_refs(f, area, app, b),
        Some(Overlay::DatePicker(d)) => date_picker::render_date_picker(f, area, app, d),
        Some(Overlay::Find(s)) => find::render_find_bar(f, area, app, s),
        None => {}
    }

    if let Some(ac) = &app.autocomplete {
        overlays::render_autocomplete(f, area, app, ac);
    }

    if app.show_help {
        overlays::render_help_popup(f, area, app);
    }

    // Toasts render last so they sit visually on top of every other
    // surface (even open overlays). They're harmless decoration —
    // never block input, never own focus.
    toasts::render_toasts(f, area, app);
}

fn render_main(f: &mut ratatui::Frame<'_>, area: Rect, app: &mut App) {
    // Focus mode (`z f`) drops the header, banner, sidebar and status
    // bar: the outline alone, the terminal's version of the GUI fade.
    let chrome_h = if app.focus_mode { 0 } else { 3 };
    let banner_h = if app.focus_mode {
        0
    } else {
        warnings_banner::banner_height(app)
    };
    // The ahead-of-log banner is NOT gated on focus mode. `z f` hides
    // chrome; a page that has stopped syncing with every other device
    // is not chrome, and hiding it is the failure #292 closed.
    let frozen_h = ahead_of_log_banner::banner_height(app);
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(chrome_h),
            Constraint::Length(frozen_h),
            Constraint::Length(banner_h),
            Constraint::Min(5),
            Constraint::Length(chrome_h),
        ])
        .split(area);

    chrome::render_header(f, outer[0], app);

    // Above the parse-warning banner: this one says the page is not
    // converging at all, which outranks "a line needed recovering".
    ahead_of_log_banner::render_banner(f, outer[1], app);

    // Warning banner — collapses to zero height when `parse_warnings`
    // is empty (clean files), so this slot is invisible most of the
    // time.
    warnings_banner::render_banner(f, outer[2], app);

    let middle = outer[3];

    // Optional left sidebar: splits the middle row horizontally when
    // toggled on (`\` in Normal mode). Default off keeps the classic
    // single-pane layout intact for users who never opt in.
    let body_area = if app.show_sidebar && !app.focus_mode {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(sidebar::SIDEBAR_WIDTH),
                Constraint::Min(20),
            ])
            .split(middle);
        sidebar::render_sidebar(f, cols[0], app);
        cols[1]
    } else {
        middle
    };

    // Build the single scrollable region: outline lines, then the
    // inline backlinks section. The `─` separator and headers live
    // inside `backlinks::render_backlinks_inline`.
    let inner_width = body_area.width.saturating_sub(2);
    let (outline_lines, sel_outline, block_starts) =
        outline::render_outline(&app.page, app, inner_width);
    // A plugin's text view of the page sits above the outline, so every
    // outline line index below is shifted down by its height.
    let top_lines = plugin_page_view::section_lines(app, inner_width);
    let top = top_lines.len();
    let sel_outline = sel_outline.map(|n| n + top);
    let block_starts: Vec<(usize, usize)> = block_starts
        .into_iter()
        .map(|(line, idx)| (line + top, idx))
        .collect();
    let outline_len = outline_lines.len() + top;
    let bl_panel = backlinks::panel(app, inner_width);
    let sel_bl = bl_panel.selected;
    let bl_offset = outline_len;
    // Nested pages sit below the backlinks and carry no selection —
    // `j`/`k` stop at the backlinks section (recorded as
    // `Capability::NestedPages` → `Partial` for the TUI), so nothing
    // here shifts `sel_bl`'s offset.
    let nested_lines = namespace::render_nested_pages(app, inner_width);

    let unlinked_panel = unlinked::panel(app, inner_width);
    let unlinked_offset = bl_offset + bl_panel.lines.len();

    let title = match &app.view {
        View::Journal(_) | View::Page(_) => plugin_page_view::outline_title(app),
    };

    // Pick the selected line based on where the focus currently is.
    let selected_line = match &app.focus {
        Focus::Outline => sel_outline,
        Focus::Backlink { .. } => sel_bl.map(|n| n + bl_offset),
        Focus::Unlinked { .. } => unlinked_panel.selected.map(|n| n + unlinked_offset),
    };
    let _ = outline_len; // kept for future scroll heuristics

    // Viewport math: body_area is the outline area (borders included).
    // Subtract 2 for top + bottom border lines to get the actually
    // drawable region.
    let viewport_h = body_area.height.saturating_sub(2);
    app.viewport_height = viewport_h;

    // Auto-scroll: keep the selection visible. If it scrolled off the
    // top, drop the offset down to it; if it scrolled off the bottom,
    // push the offset up so the bullet sits on the last row.
    if let Some(sel) = selected_line {
        let sel = sel as u16;
        if sel < app.scroll_y {
            app.scroll_y = sel;
        } else if viewport_h > 0 && sel >= app.scroll_y + viewport_h {
            app.scroll_y = sel + 1 - viewport_h;
        }
    }
    // Clamp: never scroll past `last_line - viewport_h + 1`.
    let total = (unlinked_offset + unlinked_panel.lines.len() + nested_lines.len()) as u16;
    if total > viewport_h {
        let max_scroll = total - viewport_h;
        if app.scroll_y > max_scroll {
            app.scroll_y = max_scroll;
        }
    } else {
        app.scroll_y = 0;
    }

    // Only the rows on screen are copied out of the memoised panel: the
    // whole body is `O(page + panel)` lines and a frame needs `viewport_h`.
    let visible = window::visible_window(
        &[
            &top_lines,
            &outline_lines,
            &bl_panel.lines,
            &unlinked_panel.lines,
            &nested_lines,
        ],
        app.scroll_y as usize,
        viewport_h as usize,
    );
    let body = Paragraph::new(visible)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(app.theme.border)
                .title(title),
        )
        .scroll((0, 0));
    // NB: no ratatui `.wrap(...)`. It expands one logical line into N
    // visual lines *after* layout, whose count depends on width — that
    // would invalidate the `selected_line` index the scroll math above
    // relies on. Instead the outline pre-wraps to `inner_width` itself
    // (`view::wrap::push_wrapped`), so the lines already hold the
    // final visual rows and the index stays honest. See issue #99.
    f.render_widget(body, body_area);

    // Persist what the mouse handler needs to map a click back to a
    // block next frame: the outline's on-screen rect (borders included),
    // the block-start map, and how many lines the outline itself took
    // (so a click in the backlinks tail below it is ignored).
    app.outline_area = Some(body_area);
    app.block_starts = block_starts;
    app.outline_line_count = outline_len;

    // Vertical scrollbar on the right border. Only meaningful when the
    // body actually overflows the viewport; the widget renders nothing
    // when `content_length <= viewport_height`, but we skip the call
    // entirely to keep the body title pristine on short pages.
    if total > viewport_h && viewport_h > 0 {
        let mut sb_state = ScrollbarState::new(total as usize)
            .viewport_content_length(viewport_h as usize)
            .position(app.scroll_y as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("▲"))
            .end_symbol(Some("▼"))
            .track_symbol(Some("│"))
            .thumb_symbol("█")
            .style(app.theme.dim)
            .thumb_style(app.theme.heading);
        f.render_stateful_widget(scrollbar, body_area, &mut sb_state);
    }

    chrome::render_footer(f, outer[4], app);
}
