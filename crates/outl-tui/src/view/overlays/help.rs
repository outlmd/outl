//! The help popup (`?`): its tab strip and the hand-curated rows per
//! tab. Split out of `overlays.rs` because that file sits at its size
//! ceiling; `overlays` still re-exports what `view` and the tests use.

use crate::state::App;
use crate::theme::Theme;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Tabs};

/// Tab titles for the help popup, in the order they appear. The
/// `App.help_tab` index points into this slice (saturating, so an
/// out-of-range value clamps to the last tab).
pub(crate) const HELP_TABS: &[&str] =
    &["Normal", "Insert", "Visual", "Sidebar", "Overlays", "Dates"];

pub(crate) fn render_help_popup(f: &mut ratatui::Frame<'_>, full: Rect, app: &App) {
    let popup_w = (full.width as f32 * 0.7) as u16;
    let popup_h = 28u16.min(full.height.saturating_sub(2));
    let x = (full.width.saturating_sub(popup_w)) / 2;
    let y = (full.height.saturating_sub(popup_h)) / 2;
    let area = Rect {
        x,
        y,
        width: popup_w,
        height: popup_h,
    };
    f.render_widget(Clear, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(3)])
        .split(area);

    let tab = app.help_tab.min(HELP_TABS.len() - 1);
    let tabs = Tabs::new(
        HELP_TABS
            .iter()
            .map(|t| Line::from(format!(" {t} ")))
            .collect::<Vec<_>>(),
    )
    .select(tab)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(app.theme.border)
            .title(Span::styled(
                " Help · h/l tabs · j/k scroll · PgUp/PgDn page · g/G top/end · ? close ",
                app.theme.help_title,
            )),
    )
    .style(
        app.theme
            .popup_style()
            .fg(app.theme.dim.fg.unwrap_or(ratatui::style::Color::Gray)),
    )
    .highlight_style(app.theme.list_selected)
    .divider(Span::styled("│", app.theme.dim));
    f.render_widget(tabs, chunks[0]);

    let body = help_tab_body(tab, &app.theme, &app.icons);
    let body_len = body.len() as u16;
    // Inner height = block area minus the 2 border rows.
    let inner_h = chunks[1].height.saturating_sub(2);
    // Clamp the requested scroll against the actual body so `G` /
    // PgDn don't park the user past the end of the content.
    let max_scroll = body_len.saturating_sub(inner_h);
    let scroll = app.help_scroll.min(max_scroll);

    // Title carries a scroll indicator when the content overflows —
    // gives the user a visual cue that there's more below / above.
    let title = if body_len > inner_h {
        format!(" {} · ↕ {}/{} ", HELP_TABS[tab], scroll + 1, max_scroll + 1)
    } else {
        format!(" {} ", HELP_TABS[tab])
    };
    let popup = Paragraph::new(body)
        .block(
            Block::default()
                .borders(Borders::ALL)
                // Highlight the border so it reads as "this owns focus"
                // — the dim outline border behind would otherwise
                // suggest the popup is informational.
                .border_style(app.theme.heading)
                .title(Span::styled(title, app.theme.help_title)),
        )
        .style(app.theme.popup_style())
        .scroll((scroll, 0))
        .wrap(ratatui::widgets::Wrap { trim: false });
    f.render_widget(popup, chunks[1]);
}

/// The help popup's rows for one tab.
///
/// Takes the `Theme` rather than the whole `App`: styling was all it
/// ever needed, and a bare theme lets a test assert the text without
/// constructing a workspace. The rows are hand-curated (grouped and
/// worded for the terminal) rather than generated from
/// `outl-shortcuts`, so a chord added to the catalog does NOT appear
/// here on its own. The guard test in `overlays/tests.rs` is what
/// keeps the reminder chords from silently dropping out again.
pub(super) fn help_tab_body(
    tab: usize,
    theme: &Theme,
    icons: &crate::icons::IconSet,
) -> Vec<Line<'static>> {
    match HELP_TABS.get(tab).copied().unwrap_or("Normal") {
        "Normal" => vec![
            Line::from(Span::styled("Editing", theme.help_title)),
            Line::from("  i           edit current block"),
            Line::from("  I           edit, cursor at start of block"),
            Line::from("  o / O       new block below / above"),
            Line::from("  Tab / S-Tab indent / outdent"),
            Line::from("  K / J       move block up / down (Alt/C-S-↑/↓ too)"),
            Line::from("  dd          delete block"),
            Line::from("  yy / p / P  yank · paste after · paste before"),
            Line::from("  Ctrl+T      cycle TODO / DOING / DONE / none"),
            Line::from("  c           fold / unfold the selected block"),
            Line::from(icons.fold_legend),
            Line::from("  u / Ctrl+R  undo / redo"),
            Line::from("  g P         toggle pinned:: on this page (chord)"),
            Line::from(""),
            Line::from(Span::styled("Navigation", theme.help_title)),
            Line::from("  j/k ↑↓      move between blocks"),
            Line::from("  PgDn/PgUp   one viewport"),
            Line::from("  Ctrl+D / U  half-page"),
            Line::from("  g g / G     first / last block"),
            Line::from("  h/l ←→      cursor inside the current block"),
            Line::from("  w / b       next / previous word"),
            Line::from("  0 / $       start / end of block"),
            Line::from("  Enter       open [[ref]] / #tag / journal under cursor"),
            Line::from("  g b         list the blocks that cite this block"),
            Line::from("  g u         unlinked references (Enter links one)"),
            Line::from("  / Ctrl+F    find in this page (Enter lands, Esc goes back)"),
            Line::from("  n / N       next / previous match of the last search"),
            Line::from("  * / #       search the workspace for the word under cursor"),
            Line::from("  Esc         clear the find highlight"),
            Line::from(""),
            Line::from(Span::styled("Journal & workspace", theme.help_title)),
            Line::from("  t / g j     today's journal"),
            Line::from("  [ / ]       prev / next day on an unzoomed journal, else back / forward"),
            Line::from("  g [ / g ]   previous / next day"),
            Line::from("  g x         run code block under cursor (also `:run`)"),
            Line::from("  Ctrl+S      force save"),
            Line::from("  Ctrl+L      reload workspace from disk"),
            Line::from("  Ctrl+B      toggle inline backlinks"),
            Line::from("  Ctrl+E      toggle left sidebar (opens with focus on Pinned)"),
            Line::from("  q q         quit (chord)"),
            Line::from(""),
            Line::from(Span::styled("Properties (key:: value)", theme.help_title)),
            Line::from("  g p         open the property editor for this block"),
            Line::from("              j/k move · Enter edit · o add · dd delete"),
            Line::from("              p switches between block and page properties"),
            Line::from("              Tab completes the key from the workspace"),
            Line::from("              [[ picks a page in the value, # a tag"),
            Line::from("  :prop <key> <value>        set / clear on the block"),
            Line::from("  :prop-page <key> <value>   set / clear on the page"),
            Line::from(""),
            Line::from(Span::styled("Reminders", theme.help_title)),
            Line::from("  g r         add remind:: to this block"),
            Line::from("  g R         nag me (now every 1h until DONE)"),
            Line::from("  g n         open the reminders list"),
            Line::from("  g s         snooze this block 1h (every device)"),
            Line::from("  :prop remind <rule>   edit or clear the rule"),
        ],
        "Insert" => vec![
            Line::from(Span::styled("Commit / cancel", theme.help_title)),
            Line::from("  Esc         commit (write buffer → AST → disk)"),
            Line::from("  Enter       commit + new block below"),
            Line::from(""),
            Line::from(Span::styled("Block ops (stay in Insert)", theme.help_title)),
            Line::from("  Tab / S-Tab indent / outdent"),
            Line::from("  Ctrl+T      cycle TODO / DOING / DONE / none"),
            Line::from(""),
            Line::from(Span::styled("Text editing", theme.help_title)),
            Line::from("  chars       insert at cursor"),
            Line::from("  Backspace   delete previous (deletes block if empty)"),
            Line::from("  arrows/home/end   move cursor (+Shift: select)"),
            Line::from("  ( [ {       auto-pair with matching close"),
            Line::from(""),
            Line::from(Span::styled("Autocomplete", theme.help_title)),
            Line::from("  [[          page-ref picker"),
            Line::from("  #           tag picker"),
            Line::from("  /           slash command picker"),
        ],
        "Visual" => vec![
            Line::from(Span::styled("Selection", theme.help_title)),
            Line::from("  V           enter Visual (Normal mode)"),
            Line::from("  j / k       extend selection"),
            Line::from("  Esc         cancel"),
            Line::from(""),
            Line::from(Span::styled("Batch ops on the range", theme.help_title)),
            Line::from("  d / x       delete selected blocks"),
            Line::from("  y           yank selected blocks"),
            Line::from("  Tab / S-Tab indent / outdent the range"),
        ],
        "Sidebar" => vec![
            Line::from(Span::styled("Open / close", theme.help_title)),
            Line::from("  Ctrl+E      toggle sidebar (opens with focus on Pinned)"),
            Line::from("  F6 / S-F6   move focus between the outline and open sidebar"),
            Line::from("  Esc         return focus to the outline (sidebar stays open)"),
            Line::from(""),
            Line::from(Span::styled("Inside the sidebar", theme.help_title)),
            Line::from("  j / k ↑↓    move between items in the focused section"),
            Line::from("  g / G       first / last item"),
            Line::from("  Tab / S-Tab cycle sections (Pinned → Recent → Calendar)"),
            Line::from("  Enter       open the highlighted page or journal"),
            Line::from(""),
            Line::from(Span::styled("Sections", theme.help_title)),
            Line::from(format!(
                "  {} Calendar  current month — journals marked with ●",
                icons.calendar
            )),
            Line::from(format!(
                "  {} Pinned    pages with `pinned:: true` property",
                icons.star
            )),
            Line::from("              (toggle with `g P` chord in Normal, or `/pin`)"),
            Line::from(format!(
                "  {} Recent    pages opened this session (LRU, cap 20)",
                icons.history
            )),
        ],
        "Overlays" => vec![
            Line::from(Span::styled("Open", theme.help_title)),
            Line::from("  Ctrl+P      quick switcher (pages + journals, with preview)"),
            Line::from("  \\           slash command menu (Notion-style)"),
            Line::from("  :           vim-style palette (same registry as \\)"),
            Line::from("  ?           toggle this help"),
            Line::from(""),
            Line::from(Span::styled("Inside an overlay", theme.help_title)),
            Line::from("  ↑↓          navigate candidates (j / k are typed)"),
            Line::from("  Enter       accept / run / open"),
            Line::from("  Esc         dismiss"),
            Line::from(""),
            Line::from(Span::styled("Editing the query", theme.help_title)),
            Line::from("  ←→ Home End move the caret (Ctrl+B/F, Ctrl+A/E too)"),
            Line::from("  Ctrl+←→     word left / right (Alt+B / Alt+F too)"),
            Line::from("  Del         delete the char under the caret"),
            Line::from("  Ctrl+W      delete the word before the caret"),
            Line::from("  Ctrl+U      delete to the start of the query"),
            Line::from("  Ctrl+K      delete to the end of the query"),
            Line::from(""),
            Line::from(Span::styled("Find bar (/ or Ctrl+F) and search hits", theme.help_title)),
            Line::from("  ↑↓          step through the matches, folded ones too"),
            Line::from("  Enter / Esc land on the match (unfolds it) / go back"),
            Line::from("  n / N       repeat the last search: page match or workspace hit"),
        ],
        "Dates" => vec![
            Line::from(Span::styled("Insert-mode slash commands", theme.help_title)),
            Line::from("  /date-today          [[YYYY-MM-DD]]  (also /dt, /dtm, /dy)"),
            Line::from("  /date-next-monday    next Monday's journal ref"),
            Line::from("                       (one alias per weekday)"),
            Line::from("  /date                pick a day (h/l j/k H/L t); `:date +3d` / YYYY-MM-DD types it"),
            Line::from("  /time-now            HH:MM, plain (no brackets)"),
            Line::from("  /datetime-now        [[YYYY-MM-DD]] HH:MM  (alias /stamp)"),
            Line::from("  /iso-date-today      YYYY-MM-DD, no brackets (for `due::` etc)"),
            Line::from("  /week-num            #YYYY-Www  (ISO week as a tag)"),
            Line::from(""),
            Line::from(Span::styled(format!("theme: {}", theme.name), theme.dim)),
        ],
        _ => vec![Line::from("  (no content for this tab)")],
    }
}
