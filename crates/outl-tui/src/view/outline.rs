//! Outline rendering — turn a `ParsedPage` (current view) into a
//! flat `Vec<Line>` for ratatui, with selection / cursor / TODO
//! decoration.

use crate::outline_ops::path_for_index;
use crate::state::{App, Focus, Mode};
use crate::view::edit_line::{emit_raw_row, row_selection, CursorStyle};
use crate::view::embed::emit_block_embed;
use crate::view::find_highlight::{block_counts, highlight_row};
use crate::view::inline::{render_markdown_inline, render_pretty_block_text};
use crate::view::multiline_inline::render_whole_block;
use crate::view::row_chrome::{
    property_value_spans, push_body_indent, push_property_row, ref_count_span, FoldMarker,
};
use crate::view::wrap::push_wrapped;
use outl_md::parse::{OutlineNode, ParsedPage};
use outl_md::view::{block_to_rows, BlockRowKind};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use std::ops::Range;

/// The one-line hint a brand-new page shows under its empty bullet.
///
/// `None` once there is anything to read, or while the user is already
/// typing.
///
/// Journal-first means the first screen of the product is today's
/// journal, and a fresh one is seeded with a single empty bullet
/// (`actions/lifecycle/loading.rs`). So a new install opened on a box
/// titled `Outline` containing `- ` and named no key at all
/// ([#448](https://github.com/outlmd/outl/issues/448)) — while every
/// overlay in the crate had considered empty copy.
///
/// Not a modal or a wizard: the desktop's two-step first run does not
/// translate to a terminal, where the shell is itself a surface and
/// `outl init` already prints. One line that names the two keys that
/// get you unstuck is the terminal-shaped answer.
fn starter_hint(block_count: usize, first_is_blank: bool, in_insert: bool) -> Option<&'static str> {
    if block_count != 1 || !first_is_blank || in_insert {
        return None;
    }
    Some("  press i to write · ? for keys")
}

/// Render the outline into a flat list of `Line`s for ratatui, and
/// report the visual line index where the *selected* block's bullet
/// row landed. The caller uses that index to keep the selection
/// inside the scrolled viewport.
pub(crate) fn render_outline(
    p: &ParsedPage,
    app: &App,
    text_width: u16,
) -> (Vec<Line<'static>>, Option<usize>, Vec<(usize, usize)>) {
    let mut out = Vec::new();
    for (k, v) in &p.properties {
        let mut spans = vec![Span::styled(format!("{k}:: "), app.theme.property_key)];
        spans.extend(property_value_spans(v, app));
        out.push(Line::from(spans));
    }
    if !p.properties.is_empty() && !p.blocks.is_empty() {
        out.push(Line::from(""));
    }
    let mut cursor = 0usize;
    let mut selected_line: Option<usize> = None;
    // `block_starts` records `(first visual line, flat index)` for each
    // block as it's emitted, in DFS order with ascending start lines, so
    // a mouse click can resolve a screen row back to the block it landed
    // on (see `App::block_at_visual_line`).
    let mut block_starts: Vec<(usize, usize)> = Vec::new();
    // Zoom (Roam/Workflowy): when the user has zoomed into a block, draw
    // only that block's subtree. We render the single root node instead
    // of every top-level block; `cursor` still counts from 0 in whole-
    // page DFS order (advanced through the skipped prefix first) so
    // `selected` / `id_by_flat` / `block_starts` keep their whole-page
    // indices — the zoom is a render window, not a re-indexing.
    if let Some((root, root_index)) = app.zoom_root_node() {
        cursor = root_index;
        render_block(
            root,
            0,
            &mut cursor,
            app,
            &mut out,
            &mut selected_line,
            &mut block_starts,
            text_width,
        );
    } else {
        for block in &p.blocks {
            render_block(
                block,
                0,
                &mut cursor,
                app,
                &mut out,
                &mut selected_line,
                &mut block_starts,
                text_width,
            );
        }
    }
    // A brand-new page otherwise renders as a lone `- ` that names no
    // key. Appended after the rows so it sits under the bullet, and
    // it is not a `block_starts` entry: there is no block to click.
    if let Some(hint) = starter_hint(
        p.blocks.len(),
        p.blocks.first().is_some_and(|b| b.text.trim().is_empty()),
        matches!(app.mode, Mode::Insert { .. }),
    ) {
        out.push(Line::from(Span::styled(hint, app.theme.hint)));
    }

    (out, selected_line, block_starts)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_block(
    b: &OutlineNode,
    indent: u32,
    cursor: &mut usize,
    app: &App,
    out: &mut Vec<Line<'static>>,
    selected_line: &mut Option<usize>,
    block_starts: &mut Vec<(usize, usize)>,
    text_width: u16,
) {
    // This block's first visual row is wherever `out` is right now —
    // record it against the flat index before emitting any line.
    block_starts.push((out.len(), *cursor));
    // Outline only owns selection/cursor decoration when focus lives
    // here. With `Focus::Backlink`, the bullet/caret belong to the
    // backlinks section — drawing them on the outline too would leave
    // a "ghost cursor" on the last outline block (the value `selected`
    // still happens to point at).
    let focused_on_outline = matches!(app.focus, Focus::Outline);
    let is_selected = focused_on_outline && *cursor == app.selected;
    // Record the visual line where this block's bullet row begins so
    // the caller can scroll the viewport to keep it visible.
    if is_selected && selected_line.is_none() {
        *selected_line = Some(out.len());
    }
    let in_visual_range = focused_on_outline
        && app
            .visual_range()
            .is_some_and(|(lo, hi)| *cursor >= lo && *cursor <= hi);
    let editing_here = focused_on_outline
        && matches!(&app.mode, Mode::Insert { block_path, .. }
            if path_for_index(&app.page.blocks, *cursor).as_deref() == Some(block_path.as_slice()));

    let bullet_style = if is_selected || in_visual_range {
        app.theme.selected_bullet
    } else {
        app.theme.bullet
    };

    // The block's stable id (needed both for the collapsed lookup
    // below and the content-transformer cache lookup in the `mode`
    // decision). `None` on a sidecar gap — no id, no cached transform.
    let block_id = app.id_by_flat.get(*cursor).copied();

    // Determine which text and cursor position to render. Four cases:
    //   1. Editing here       → buffer with caret cursor (raw fence).
    //   2. Selected in Normal → block text with block-style cursor (raw).
    //   3. Plugin-transformed → cached transformer output (read-only).
    //   4. Anything else      → block text, no cursor, pretty render.
    //
    // The cursor cases (1, 2) always win over a cached transform: a
    // block under the cursor shows its real fence source so the user
    // edits what they see. Only a read-only block swaps in the
    // transformer output.
    let mode = if editing_here {
        if let Mode::Insert { buffer, .. } = &app.mode {
            RenderMode::Editing {
                text: buffer.as_string(),
                cursor_char: buffer.cursor,
                selection: buffer.selection(),
            }
        } else {
            unreachable!("editing_here matched but mode isn't Insert")
        }
    } else if is_selected && matches!(app.mode, Mode::Normal) {
        RenderMode::NormalCursor {
            text: b.text.clone(),
            cursor_char: app.cursor_col,
        }
    } else if let Some(content) = block_id.and_then(|id| app.transform_cache.get(&id)) {
        RenderMode::Transformed {
            content: content.clone(),
        }
    } else {
        RenderMode::Pretty {
            text: b.text.clone(),
        }
    };

    // Fold indicator for the bullet row.
    //   - `IconSet.fold_open` when the block has children and is expanded
    //   - `IconSet.fold_closed` when it has children and is collapsed
    //   - `  ` (two spaces) when it has no children — keeps column
    //     alignment with the other two cases so the bullet column
    //     never jitters across blocks on the same indent.
    let is_collapsed = block_id
        .map(|id| app.collapsed.contains(&id))
        .unwrap_or(false);
    let has_children = !b.children.is_empty();
    let fold_marker = match (has_children, is_collapsed) {
        (false, _) => FoldMarker::None,
        (true, false) => FoldMarker::Expanded,
        (true, true) => FoldMarker::Collapsed,
    };

    let has_auto_run = b.properties.iter().any(|(k, _)| k == "auto-run");
    emit_block_lines(
        indent,
        bullet_style,
        &mode,
        has_auto_run,
        fold_marker,
        app,
        // Not on the row being typed in: the caret and selection own it.
        // Nor on a block the find does not count, whatever its resolved
        // refs show.
        app.find_highlight()
            .filter(|q| !editing_here && block_counts(&b.text, q)),
        // The caret owns the row being typed in; the count is not drawn there.
        block_id
            .filter(|_| !editing_here)
            .and_then(|id| ref_count_span(app, id)),
        out,
        text_width,
    );

    for (k, v) in &b.properties {
        push_property_row(indent, k, v, has_auto_run, app, out, text_width);
    }

    // Expand a bare `!((blk-XXXXXX))` or `![[page]]` as a read-only
    // subtree under the carrying block. Which texts qualify and what
    // each spelling expands to is `view::embed`'s; `indent` is all this
    // module contributes, and it matches the carrying block's own so
    // the `│ ` guides line up with the outline's indent pattern.
    //
    // The expanded rows are visual-only — they don't move `cursor`
    // (the flat index used for navigation), so `j` / `k` cross them
    // in one step instead of paging through borrowed content. The
    // carrying block's own row keeps whatever render `mode` chose
    // (raw with cursor, raw with caret, or pretty) so column-to-byte
    // alignment is never broken by the expansion.
    emit_block_embed(&b.text, indent, app, out, text_width);

    *cursor += 1;
    if is_collapsed {
        // Children are hidden — but the flat cursor still has to
        // skip past them because `App.selected` and friends index
        // the full DFS preorder (collapsed or not). Without this
        // bump, selection bookkeeping for blocks *below* the
        // collapsed subtree would shift up by `flat_count(children)`.
        *cursor += outl_md::outline_ops::flat_count(&b.children);
    } else {
        for child in &b.children {
            render_block(
                child,
                indent + 1,
                cursor,
                app,
                out,
                selected_line,
                block_starts,
                text_width,
            );
        }
    }
}

/// Where the cursor sits on a block being rendered, and what style
/// the renderer should use for it. The UI-agnostic decomposition
/// lives in [`outl_md::view`]; this enum carries the *TUI-flavored*
/// detail of "caret vs block cursor".
pub(crate) enum RenderMode {
    /// Insert mode — show the live buffer with the caret on
    /// `cursor_char`. Markdown is rendered raw so columns match bytes.
    ///
    /// `selection` is the char range the user has selected inside the
    /// buffer (`Shift+arrows`), painted with the selected-bullet token.
    Editing {
        text: String,
        cursor_char: usize,
        selection: Option<Range<usize>>,
    },
    /// Normal mode on the selected block — show a vim-style block
    /// cursor on the character under `cursor_char`. Raw render.
    NormalCursor { text: String, cursor_char: usize },
    /// Anything else — markdown is rendered prettily; no cursor.
    Pretty { text: String },
    /// A read-only block whose code fence a plugin content-transformer
    /// turned into text/markdown. `content` replaces the raw fence in
    /// the outline; the bullet stays so the block is still anchored.
    /// Never carries a cursor — the cursor cases render the raw fence so
    /// the user edits the real source. Multi-line `content` becomes a
    /// bullet row plus continuation rows.
    Transformed { content: String },
}

/// Emit one or more ratatui [`Line`]s for a block's text.
///
/// Decomposition into visual rows (bullet vs continuation vs code
/// fence marker vs code fence body) is delegated to
/// [`outl_md::view::block_to_rows`] so the Tauri GUI and mobile
/// clients use the same classification. This function is the
/// TUI-specific mapping: each [`outl_md::view::BlockRow`] becomes a
/// `Line` of `Span`s using the active theme.
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_block_lines(
    indent: u32,
    bullet_style: Style,
    mode: &RenderMode,
    has_auto_run: bool,
    fold: FoldMarker,
    app: &App,
    find: Option<&str>,
    suffix: Option<Span<'static>>,
    out: &mut Vec<Line<'static>>,
    text_width: u16,
) {
    let (text, cursor_char, cursor_style, selection) = match mode {
        RenderMode::Editing {
            text,
            cursor_char,
            selection,
        } => (
            text.as_str(),
            Some(*cursor_char),
            Some(CursorStyle::Caret),
            selection.clone(),
        ),
        RenderMode::NormalCursor { text, cursor_char } => (
            text.as_str(),
            Some(*cursor_char),
            Some(CursorStyle::Block),
            None,
        ),
        RenderMode::Pretty { text } => (text.as_str(), None, None, None),
        // Transformer output renders as pretty markdown — same styling
        // path as `Pretty`, just sourced from the cached `content`
        // instead of the raw fence text.
        RenderMode::Transformed { content } => (content.as_str(), None, None, None),
    };
    let pretty = matches!(
        mode,
        RenderMode::Pretty { .. } | RenderMode::Transformed { .. }
    );
    // A table block is re-emitted column-padded before it is split into
    // rows, so the `│` separators line up down the grid. Only when
    // painting pretty: the cursor modes render the raw source, because a
    // column of padding the user never typed would put the caret on the
    // wrong character.
    let grid = pretty
        .then(|| crate::view::table::aligned_grid(text))
        .flatten();
    let is_table_grid = grid.is_some();
    let text = grid.as_deref().unwrap_or(text);
    let rows = block_to_rows(text, indent, cursor_char);

    // TODO/DONE checkbox decoration only fits on single-line bullets
    // (multi-line ones would have the icon floating above body text).
    let single_line_pretty = pretty && rows.len() == 1;
    let (th, ix, ic) = (&app.theme, &app.index, &app.icons);
    let whole_block_rows = render_whole_block(pretty, text, &rows, th, ix, ic);
    let mut row_start = 0usize;
    let last_row = rows.len().saturating_sub(1);
    for (i, row) in rows.iter().enumerate() {
        let row_chars = row.text.chars().count();
        let row_sel = selection
            .as_ref()
            .and_then(|sel| row_selection(sel, row_start, row_chars));
        // Rows are the buffer split on `\n`, so each starts one char
        // (the newline) after the previous one ended.
        row_start += row_chars + 1;
        // The line is built in three parts so word-wrap can keep the
        // prefix on the first visual row and re-indent continuations:
        //   - `guides`  : the `│ ` indent rails (repeated on every wrap row)
        //   - `head`    : fold marker + bullet (first wrap row only)
        //   - `content` : the styled block text that may wrap
        let mut guides: Vec<Span<'static>> = Vec::new();
        for _ in 0..row.indent {
            guides.push(Span::styled("│ ", app.theme.dim));
        }
        let mut head: Vec<Span<'static>> = Vec::new();
        match row.kind {
            BlockRowKind::Bullet => {
                // Fold indicator goes first — two-cell slot whether
                // the marker is visible or not. Keeps the bullet `-`
                // column stable across siblings (leaf next to a
                // parent must line up).
                head.push(app.icons.fold_span(fold, &app.theme));
                // Blocks with `auto-run::` get a ⚡ before the bullet
                // so the user can see at a glance which cells re-run
                // themselves on page open.
                if has_auto_run {
                    head.push(Span::styled(app.icons.bolt, app.theme.hint));
                }
                head.push(Span::styled("- ", bullet_style));
            }
            BlockRowKind::Continuation
            | BlockRowKind::CodeFenceMarker
            | BlockRowKind::CodeFenceBody
            | BlockRowKind::TableRow
            | BlockRowKind::TableRule => {
                push_body_indent(&mut head, has_auto_run, &app.icons);
            }
        }

        let mut content: Vec<Span<'static>> = Vec::new();
        // If the cursor is on this row we always go raw — we want
        // bytes to line up with what the user typed, regardless of
        // fence state.
        let mut cursor_cell: Option<Style> = None;
        let cursor = row.cursor_col.zip(cursor_style);
        if cursor.is_some() || row_sel.is_some() {
            cursor_cell = emit_raw_row(row.text, cursor, row_sel, &app.theme, &mut content);
        } else {
            // A bullet row whose text opens a code fence (`` ```lisp ``)
            // is *both* a bullet and a fence marker — style the text
            // dimly so the fence reads visually like the rest of the
            // code block while keeping the `- ` glyph emitted above.
            let bullet_is_fence_opener = matches!(row.kind, BlockRowKind::Bullet)
                && row.text.trim_start().starts_with("```");
            match row.kind {
                _ if pretty && bullet_is_fence_opener => {
                    content.push(Span::styled(row.text.to_string(), app.theme.dim));
                }
                BlockRowKind::CodeFenceMarker if pretty => {
                    content.push(Span::styled(row.text.to_string(), app.theme.dim));
                }
                BlockRowKind::CodeFenceBody if pretty => {
                    content.push(Span::styled(row.text.to_string(), app.theme.code));
                }
                BlockRowKind::Bullet | BlockRowKind::Continuation
                    if pretty && outl_md::view::is_thematic_break(row.text) =>
                {
                    content.push(crate::view::table::thematic_rule(
                        row.indent, text_width, &app.theme,
                    ));
                }
                BlockRowKind::TableRule if pretty => {
                    content.extend(crate::view::table::render_rule(row.text, &app.theme));
                }
                BlockRowKind::TableRow | BlockRowKind::Bullet if pretty && is_table_grid => {
                    content.extend(crate::view::table::render_row(
                        row.text, &app.theme, &app.index, &app.icons,
                    ));
                }
                BlockRowKind::Bullet if single_line_pretty => {
                    // Single owner for the bullet's pretty render: it
                    // strips TODO/DONE + `"> "` markers in either
                    // order, paints the `│ ` quote bar and the
                    // `☐`/`☑` checkbox, then tokenises the body. Same
                    // function the embed expansion uses, so the
                    // chrome stays in lockstep between bullet and
                    // embed root.
                    content.extend(render_pretty_block_text(
                        row.text, &app.theme, &app.index, &app.icons,
                    ));
                }
                _ => content.extend(
                    whole_block_rows
                        .as_ref()
                        .and_then(|r| r.get(i).cloned())
                        .unwrap_or_else(|| {
                            render_markdown_inline(row.text, &app.theme, &app.index, &app.icons)
                        }),
                ),
            }
        }

        // Cursor rows wrap too (#99). The cursor is already baked into
        // `content` as a styled span by `emit_raw_row` *before*
        // we wrap, so reflowing the spans just carries the cursor onto
        // its wrapped visual row — the char offset was already consumed
        // turning it into a span, there's nothing left to desync. A
        // `text_width` of 0 (headless render) is still the "don't wrap"
        // sentinel for every row, cursor or not.
        if let Some(query) = find {
            let cell = cursor.map(|(col, _)| col);
            content = highlight_row(content, query, cell, &app.theme);
        }
        // Added after the find marks so a count is never highlighted, and
        // before the wrap so it can never overflow the pane.
        if i == last_row {
            content.extend(suffix.clone());
        }
        push_wrapped(guides, head, content, text_width, cursor_cell, out);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod starter_hint_tests {
    use super::starter_hint;
    use crate::state::App;
    use outl_core::{ActorId, Workspace};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use tempfile::TempDir;

    /// The real render path. The pure tests below pass whether or not
    /// `render_outline` calls `starter_hint`, so this is what pins it.
    fn painted(blocks: Vec<&str>) -> String {
        let dir = TempDir::new().unwrap();
        let actor = ActorId::new();
        let ws = Workspace::open_in_memory(actor).unwrap();
        let mut app = App::new_for_tests(
            dir.path().to_path_buf(),
            ws,
            actor,
            crate::theme::default_theme(),
            false,
        )
        .unwrap();
        app.page.blocks = blocks
            .into_iter()
            .map(|t| outl_md::parse::OutlineNode {
                text: t.to_string(),
                children: vec![],
                properties: vec![],
            })
            .collect();
        app.flat_len = app.page.blocks.len();
        app.selected = 0;
        let mut terminal = Terminal::new(TestBackend::new(90, 30)).unwrap();
        terminal
            .draw(|f| crate::view::render_app(f, &mut app))
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    #[test]
    fn a_fresh_journal_paints_the_hint() {
        let screen = painted(vec![""]);
        assert!(
            screen.contains("press i to write"),
            "the starting screen named no key: {screen}"
        );
    }

    #[test]
    fn a_page_with_a_block_paints_no_hint() {
        let screen = painted(vec!["ship it"]);
        assert!(
            !screen.contains("press i to write"),
            "the hint outstayed its welcome: {screen}"
        );
    }

    #[test]
    fn a_fresh_page_names_the_keys_that_unstick_you() {
        let hint = starter_hint(1, true, false).expect("a fresh page must say something");
        assert!(
            hint.contains('i'),
            "the hint must name the edit key: {hint:?}"
        );
        assert!(hint.contains('?'), "the hint must name help: {hint:?}");
    }

    #[test]
    fn a_page_with_content_shows_no_hint() {
        assert_eq!(starter_hint(1, false, false), None);
        assert_eq!(starter_hint(4, false, false), None);
    }

    #[test]
    fn more_than_one_block_shows_no_hint() {
        // Even if the first is blank: the user has clearly started.
        assert_eq!(starter_hint(3, true, false), None);
    }

    #[test]
    fn typing_dismisses_the_hint() {
        // They found `i`. Telling them to press it is noise, and the
        // row would shift under the caret.
        assert_eq!(starter_hint(1, true, true), None);
    }

    #[test]
    fn a_page_with_no_blocks_at_all_shows_no_hint() {
        // `save()` always re-adds a bullet, so this is a transient
        // state rather than a screen anyone sees; guarded so the
        // predicate cannot underflow into it.
        assert_eq!(starter_hint(0, true, false), None);
    }
}
