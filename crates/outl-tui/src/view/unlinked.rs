//! The Unlinked references section, between the backlinks and the
//! nested pages: a one-line header while closed, one row per mention
//! when open.

use std::rc::Rc;

use ratatui::text::{Line, Span};

use crate::actions::nav::unlinked::LinesKey;
use crate::state::{App, Focus};
use crate::view::backlinks::{push_crumb_trail, render_backlink_node, same_trail, Panel};

/// The section's lines and the focused row, rebuilt only when something
/// they read changed: every keystroke redraws.
pub(super) fn panel(app: &App, width: u16) -> Panel {
    if !app.show_backlinks || !app.page_sections_visible() {
        return built(Vec::new(), None);
    }
    if !app.unlinked_is_open() {
        return notice(app, width, " Unlinked references  (g u)");
    }
    let Some(listing) = app.unlinked_listing() else {
        return notice(app, width, " Unlinked references · indexing…");
    };
    if listing.rows.is_empty() {
        return notice(app, width, " Unlinked references · none  (g u)");
    }
    let focused = match app.focus {
        Focus::Unlinked { idx } => Some(idx),
        _ => None,
    };
    let key = LinesKey {
        generation: app.unlinked.generation(),
        slug: app.current_slug(),
        epoch: app.render_epoch(),
        width,
        newest_first: app.backlinks_newest_first,
        focused,
    };
    if let Some((k, panel)) = app.unlinked.lines.borrow().as_ref() {
        if *k == key {
            return panel.clone();
        }
    }

    let mut out = head(app, width);
    let count = if listing.total > listing.rows.len() {
        format!("showing {} of {}", listing.rows.len(), listing.total)
    } else {
        format!("{} mention(s)", listing.total)
    };
    out.push(Line::from(vec![
        Span::styled(
            format!(" Unlinked references · {count}  "),
            app.theme.heading,
        ),
        Span::styled("(Enter links · g u closes)", app.theme.dim),
    ]));

    let mut selected = None;
    for (idx, bl) in listing.rows.iter().enumerate() {
        let prev = idx.checked_sub(1).and_then(|i| listing.rows.get(i));
        let source = bl.source_page.as_ref();
        let new_page =
            prev.is_none_or(|p| p.source_page.as_ref().map(|s| &s.slug) != source.map(|s| &s.slug));
        if new_page {
            let icon = source
                .and_then(|p| p.icon.as_deref())
                .unwrap_or(app.icons.file);
            let title = source.map_or("", |p| p.title.as_str());
            out.push(Line::from(""));
            out.push(Line::from(Span::styled(
                format!("{icon}  {title}"),
                app.theme.heading,
            )));
        }
        if !bl.ancestors.is_empty() && prev.is_none_or(|p| !same_trail(&p.ancestors, &bl.ancestors))
        {
            push_crumb_trail(&bl.ancestors, app, width, &mut out);
        }
        let focus_id = (focused == Some(idx))
            .then(|| crate::actions::node_id(&bl.block_id))
            .flatten();
        render_backlink_node(
            &bl.source_block,
            0,
            focus_id,
            app,
            &mut out,
            &mut selected,
            width,
        );
    }
    let panel = built(out, selected);
    *app.unlinked.lines.borrow_mut() = Some((key, panel.clone()));
    panel
}

fn built(lines: Vec<Line<'static>>, selected: Option<usize>) -> Panel {
    Panel {
        lines: Rc::new(lines),
        selected,
    }
}

/// The blank line and rule that set the section apart.
fn head(app: &App, width: u16) -> Vec<Line<'static>> {
    let rule = "─".repeat(width.max(1) as usize);
    vec![
        Line::from(""),
        Line::from(Span::styled(rule, app.theme.border)),
    ]
}

/// The section as its header alone.
fn notice(app: &App, width: u16, text: &'static str) -> Panel {
    let mut lines = head(app, width);
    lines.push(Line::from(Span::styled(text, app.theme.dim)));
    built(lines, None)
}
