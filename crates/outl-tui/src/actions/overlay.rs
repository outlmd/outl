//! Modal overlays: quick switcher, workspace search, command palette,
//! and the Insert-mode inline `[[`/`#` autocomplete popup.
//!
//! Each overlay has the same shape — `open_*` initialises it,
//! `refresh_*` updates the candidate list as the user types,
//! `accept_*` commits the selection.

use crate::state::{
    App, CommandState, ErrorState, LastSearch, Overlay, QuickSwitchState, SearchHit, SearchState,
    SlashCommand, SlashOrigin, SlashState, SwitchCandidate, SwitchKind, TemplatePickerState, View,
};
use anyhow::Result;
use std::path::{Path, PathBuf};

impl App {
    /// Build the universe of switchable items: every page in `pages/`,
    /// every existing journal in `journals/`, plus today's date even if
    /// the journal file doesn't exist yet.
    fn collect_switch_candidates(&self) -> Vec<SwitchCandidate> {
        let mut out = Vec::new();

        // Pages.
        for path in &self.page_list {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            // Page title comes from the `title::` property if set, else slug.
            // Prefer the index — it already parsed everything once at
            // load time and reading from disk on every keystroke would
            // make the switcher noticeably laggy on big workspaces.
            let (title, icon, aliases) = self
                .index
                .by_slug(&stem)
                .map(|p| (p.title.clone(), p.icon.clone(), p.aliases.clone()))
                .unwrap_or_else(|| {
                    (
                        read_page_title(path).unwrap_or_else(|| stem.clone()),
                        None,
                        Vec::new(),
                    )
                });
            let label = match icon {
                Some(i) => format!("{i} {title}"),
                None => title,
            };
            out.push(SwitchCandidate {
                label,
                key: stem,
                aliases,
                kind: SwitchKind::Page,
                score: 0,
            });
        }

        // Journals.
        let journals_dir = self.workspace_root.join("journals");
        if journals_dir.is_dir() {
            let mut journals: Vec<PathBuf> = walkdir::WalkDir::new(&journals_dir)
                .max_depth(1)
                .into_iter()
                .filter_map(Result::ok)
                .filter(|e| {
                    e.file_type().is_file()
                        && e.path().extension().is_some_and(|x| x == "md")
                        && !e.file_name().to_string_lossy().starts_with('.')
                })
                .map(|e| e.path().to_path_buf())
                .collect();
            journals.sort_by(|a, b| b.cmp(a)); // newest first
            for p in journals {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    out.push(SwitchCandidate {
                        label: stem.to_string(),
                        key: stem.to_string(),
                        aliases: Vec::new(),
                        kind: SwitchKind::Journal,
                        score: 0,
                    });
                }
            }
        }

        // Always include today even if no file exists yet — typing
        // "today" always lands somewhere.
        let today_str = outl_actions::clock::today().format("%Y-%m-%d").to_string();
        if !out
            .iter()
            .any(|c| c.kind == SwitchKind::Journal && c.key == today_str)
        {
            out.push(SwitchCandidate {
                label: format!("{today_str} (new)"),
                key: today_str,
                aliases: Vec::new(),
                kind: SwitchKind::Journal,
                score: 0,
            });
        }

        out
    }

    pub(crate) fn open_quick_switch(&mut self) {
        let candidates = self.collect_switch_candidates();
        self.overlay = Some(Overlay::QuickSwitch(QuickSwitchState {
            query: Default::default(),
            all_candidates: candidates.clone(),
            candidates,
            selected: 0,
            preview_cache: std::cell::RefCell::new(None),
        }));
    }

    pub(crate) fn refresh_quick_switch(&mut self) {
        if let Some(Overlay::QuickSwitch(ref mut qs)) = self.overlay {
            // Filter from the immutable `all_candidates`, never from the
            // narrowed `candidates`, or deleting query characters could
            // not restore what a longer query dropped. One `String` per
            // keystroke, not one per candidate (invariant 15).
            let fuzzy = crate::fuzzy::FuzzyQuery::new(&qs.query.as_string());
            let mut filtered: Vec<SwitchCandidate> = qs
                .all_candidates
                .iter()
                .filter_map(|c| {
                    let names: Vec<&str> = [c.label.as_str(), c.key.as_str()]
                        .into_iter()
                        .chain(c.aliases.iter().map(String::as_str))
                        .collect();
                    let best = fuzzy.score(&names);
                    best.map(|s| SwitchCandidate {
                        score: s,
                        ..c.clone()
                    })
                })
                .collect();
            filtered.sort_by(|a, b| b.score.cmp(&a.score).then(a.label.cmp(&b.label)));
            qs.candidates = filtered;
            qs.selected = qs.selected.min(qs.candidates.len().saturating_sub(1));
        }
    }

    pub(crate) fn accept_quick_switch(&mut self) -> Result<()> {
        let pick = if let Some(Overlay::QuickSwitch(ref qs)) = self.overlay {
            qs.candidates.get(qs.selected).cloned()
        } else {
            None
        };
        self.overlay = None;
        let Some(c) = pick else {
            return Ok(());
        };
        match c.kind {
            // `key` is the literal on-disk file stem, not a user-typed
            // name — never re-slugify it (see `open_page_by_slug`).
            SwitchKind::Page => self.open_page_by_slug(&c.key)?,
            SwitchKind::Journal => {
                if let Ok(date) = chrono::NaiveDate::parse_from_str(&c.key, "%Y-%m-%d") {
                    self.view = View::Journal(date);
                    self.selected = 0;
                    self.cursor_col = 0;
                    self.ensure_view_file_exists()?;
                    self.load_current();
                }
            }
        }
        Ok(())
    }

    pub(crate) fn open_search(&mut self) {
        self.overlay = Some(Overlay::Search(SearchState {
            query: Default::default(),
            hits: Vec::new(),
            selected: 0,
        }));
    }

    /// Re-filter the workspace search from the block index.
    ///
    /// Reads `App::index`, which a background worker builds over the
    /// whole workspace (`spawn_index_rebuild`). It used to walk
    /// `pages/` and `journals/` with `max_depth(1)`, read every `.md`
    /// and re-parse it, on **every keystroke**
    /// ([#449](https://github.com/outlmd/outl/issues/449)) — thousands
    /// of reads and full parses per character on a real graph, on the
    /// event-loop thread.
    ///
    /// `BlockIndex::search_text` is deliberately not used: this box
    /// fuzzy-matches, while `search_text` (like the `((` autocomplete,
    /// which goes through `search_block_text`) matches every word in any
    /// order, not fuzzily. Reusing it would have traded the match
    /// quality for the speed. `iter_blocks` is the same source it
    /// reads, with the fuzzy score kept on top.
    pub(crate) fn refresh_search(&mut self) {
        let Some(Overlay::Search(ref state)) = self.overlay else {
            return;
        };
        let query = state.query.as_string();
        if query.trim().is_empty() {
            if let Some(Overlay::Search(ref mut s)) = self.overlay {
                s.hits.clear();
            }
            return;
        }

        let fuzzy = crate::fuzzy::FuzzyQuery::new(&query);
        let mut hits: Vec<SearchHit> = self
            .index
            .iter_blocks()
            .filter_map(|b| {
                let score = fuzzy.score(&[b.text.as_str()])?;
                let page = self.index.by_slug(&b.source_slug);
                Some(SearchHit {
                    page_label: page
                        .map(|p| p.title.clone())
                        .unwrap_or_else(|| b.source_slug.clone()),
                    page_icon: page.and_then(|p| p.icon.clone()),
                    md_path: b.source_path.clone(),
                    snippet: truncate_for_snippet(&b.text, 80),
                    block_path: b.source_block_path.clone(),
                    score,
                })
            })
            .collect();
        // Ties broken by path then position so the list is stable
        // across rebuilds; `iter_blocks` is explicitly unordered.
        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.md_path.cmp(&b.md_path))
                .then_with(|| a.block_path.cmp(&b.block_path))
        });
        hits.truncate(30);
        if let Some(Overlay::Search(ref mut s)) = self.overlay {
            s.hits = hits;
            s.selected = s.selected.min(s.hits.len().saturating_sub(1));
        }
    }

    pub(crate) fn accept_search(&mut self) -> Result<()> {
        // Snapshot the entire result list onto the App so `n`/`N`
        // can walk through them after the overlay closes.
        let (hits, selected) = if let Some(Overlay::Search(ref s)) = self.overlay {
            (s.hits.clone(), s.selected)
        } else {
            return Ok(());
        };
        self.overlay = None;
        self.last_search = Some(LastSearch::Workspace {
            hits: hits.clone(),
            cursor: selected,
        });
        let Some(h) = hits.get(selected).cloned() else {
            return Ok(());
        };
        self.jump_to_search_hit(&h).map(|_| ())
    }

    /// Pop a modal error/warning over everything. Use for failures
    /// the status line can't fit — compile errors, multi-line traps,
    /// "rustc not found" toolchain hints. Any key dismisses.
    pub(crate) fn show_error(&mut self, title: impl Into<String>, body: impl Into<String>) {
        self.overlay = Some(Overlay::Error(ErrorState {
            title: title.into(),
            body: body.into(),
        }));
    }

    /// Open the Notion-style slash command menu.
    ///
    /// Bound to `/` in Normal mode. Replaces the old `/` =
    /// workspace-search binding — search is now a *command* inside
    /// the menu (one extra keystroke, full discoverability and
    /// future plugin commands appear here automatically).
    pub(crate) fn open_slash(&mut self) {
        // Candidates stay in registry order; `visual_order` in the
        // renderer (and `slash_select_*` in the nav) applies
        // category-first grouping without duplicating sort logic here.
        let candidates = self.slash_candidates();
        // Start the highlight on the first item in visual (paint) order
        // so the initial selection matches what the user sees.
        let first_visual = crate::view::overlays::visual_order(&candidates)
            .into_iter()
            .next()
            .unwrap_or(0);
        self.overlay = Some(Overlay::Slash(SlashState {
            query: Default::default(),
            candidates,
            selected: first_visual,
        }));
    }

    /// The full slash-menu universe: every shipped command from the
    /// registry plus every command a loaded plugin contributes (whose
    /// `slash-command` capability this client grants). Both live in one
    /// filterable list so a plugin command is discoverable next to
    /// `/search` with no second surface to keep in sync.
    fn slash_candidates(&self) -> Vec<SlashCommand> {
        let mut out: Vec<SlashCommand> = self
            .command_registry
            .all()
            .map(|c| SlashCommand {
                name: c.name().to_string(),
                description: c.description().to_string(),
                needs_args: c.needs_args(),
                origin: SlashOrigin::Builtin,
            })
            .collect();
        if let Some(host) = &self.plugin_host {
            let mut seen = std::collections::HashSet::new();
            for cmd in host.commands() {
                seen.insert((cmd.plugin_id.clone(), cmd.command_id.clone()));
                // `name` is what the user types against and what shows in
                // the list, so it must be the command **id** (`stats`), not
                // the human title — that mirrors the CLI (`/stats`) and the
                // built-ins (`iso-date-today`), and a `/stats` query then
                // fuzzy-matches the id directly instead of ranking far below
                // the date built-ins (a title like "Workspace statistics"
                // scores ~42 on "sta" and falls off-screen; the id scores
                // ~150 and lands on top). The title moves to the description.
                out.push(SlashCommand {
                    name: cmd.command_id.clone(),
                    description: format!("{} · plugin", cmd.title),
                    needs_args: false,
                    origin: SlashOrigin::Plugin {
                        plugin_id: cmd.plugin_id,
                        command_id: cmd.command_id,
                    },
                });
            }
            // A toolbar button is a runnable command; the terminal has no chrome
            // bar, so it lands in the slash menu too. Skip ones already surfaced
            // as a slash command (a plugin can declare both for the same id).
            for tb in host.toolbar_buttons("tui") {
                if seen.insert((tb.plugin_id.clone(), tb.command_id.clone())) {
                    let label = tb.title.unwrap_or_else(|| tb.command_id.clone());
                    out.push(SlashCommand {
                        name: format!("{} {label}", tb.icon),
                        description: format!("plugin · {}", tb.plugin_id),
                        needs_args: false,
                        origin: SlashOrigin::Plugin {
                            plugin_id: tb.plugin_id,
                            command_id: tb.command_id,
                        },
                    });
                }
            }
        }
        out
    }

    /// Recompute the slash overlay's candidate list against the
    /// current query (fuzzy match on `name`).
    ///
    /// Query empty → registry order (no sort; `visual_order` handles
    /// grouping at render/nav time).
    /// Query non-empty → score desc, `name` as stable tiebreaker.
    /// Category grouping is always the renderer's job via `visual_order`;
    /// we never sort `candidates` by category here.
    pub(crate) fn refresh_slash(&mut self) {
        let Some(Overlay::Slash(ref state)) = self.overlay else {
            return;
        };
        let query = state.query.as_string();
        let mut filtered: Vec<(i32, SlashCommand)> = self
            .slash_candidates()
            .into_iter()
            .filter_map(|entry| {
                if query.is_empty() {
                    Some((0, entry))
                } else {
                    crate::fuzzy::fuzzy_score(&query, &entry.name).map(|score| (score, entry))
                }
            })
            .collect();
        // With a filter: sort by score desc so the most relevant result
        // leads within each category bucket. Name is the stable tiebreaker.
        // Without a filter: preserve registry order (score is 0 for all,
        // so sorting would be a no-op anyway — skip it).
        if !query.is_empty() {
            filtered.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.cmp(&b.1.name)));
        }
        if let Some(Overlay::Slash(ref mut s)) = self.overlay {
            s.candidates = filtered.into_iter().map(|(_, c)| c).collect();
            // Reset selection to the first item in visual order so the
            // highlight is always on the first visible row after a filter
            // change. (The old clamp kept the index if it was still in
            // range, which diverged from visual order when categories
            // shifted under the new filter.)
            let first = crate::view::overlays::visual_order(&s.candidates)
                .into_iter()
                .next()
                .unwrap_or(0);
            s.selected = first;
        }
    }

    /// Move the slash overlay selection one step **down** in visual order.
    ///
    /// Uses [`crate::view::overlays::visual_order`] as the authoritative
    /// traversal sequence so navigation always matches the rendered layout,
    /// regardless of how `s.candidates` happens to be sorted internally.
    pub(crate) fn slash_select_next(&mut self) {
        let Some(Overlay::Slash(ref mut s)) = self.overlay else {
            return;
        };
        let order = crate::view::overlays::visual_order(&s.candidates);
        if order.is_empty() {
            return;
        }
        // Find where the current selection sits in the visual sequence,
        // then advance to the next position (clamped at the end).
        let pos = order.iter().position(|&i| i == s.selected).unwrap_or(0);
        if pos + 1 < order.len() {
            s.selected = order[pos + 1];
        }
    }

    /// Move the slash overlay selection one step **up** in visual order.
    ///
    /// Mirror of [`Self::slash_select_next`].
    pub(crate) fn slash_select_prev(&mut self) {
        let Some(Overlay::Slash(ref mut s)) = self.overlay else {
            return;
        };
        let order = crate::view::overlays::visual_order(&s.candidates);
        if order.is_empty() {
            return;
        }
        let pos = order.iter().position(|&i| i == s.selected).unwrap_or(0);
        if pos > 0 {
            s.selected = order[pos - 1];
        }
    }

    /// Accept the highlighted slash command. Commands with `needs_args`
    /// hand off to the vim palette pre-filled for arg entry; the
    /// arg-less ones dispatch through the registry directly.
    pub(crate) fn accept_slash(&mut self) -> Result<bool> {
        let pick = match &self.overlay {
            Some(Overlay::Slash(s)) => s.candidates.get(s.selected).cloned(),
            _ => None,
        };
        self.overlay = None;
        let Some(cmd) = pick else {
            return Ok(false);
        };
        match cmd.origin {
            SlashOrigin::Plugin {
                plugin_id,
                command_id,
            } => {
                self.run_plugin_command(&plugin_id, &command_id);
                Ok(false)
            }
            SlashOrigin::Builtin => {
                if cmd.needs_args {
                    self.overlay = Some(Overlay::Command(CommandState {
                        buffer: format!("{} ", cmd.name).into(),
                    }));
                    return Ok(false);
                }
                let registry = self.command_registry.clone();
                registry.dispatch(self, &cmd.name)
            }
        }
    }

    pub(crate) fn open_command(&mut self) {
        self.overlay = Some(Overlay::Command(CommandState {
            buffer: Default::default(),
        }));
    }

    // --- template picker ------------------------------------------------

    /// Open the template picker overlay. Lists every template in the
    /// workspace with fuzzy filtering. On accept, structural templates
    /// are instantiated at the cursor; callable templates are executed
    /// and the output is inserted as a block.
    pub(crate) fn open_template_picker(&mut self) {
        let all = outl_actions::list_templates(&self.workspace);
        let filtered: Vec<usize> = (0..all.len()).collect();
        self.overlay = Some(Overlay::TemplatePicker(TemplatePickerState {
            query: Default::default(),
            all,
            filtered,
            selected: 0,
        }));
    }

    /// Refresh the filtered list as the user types.
    pub(crate) fn refresh_template_picker(&mut self) {
        let Some(Overlay::TemplatePicker(ref mut tp)) = self.overlay else {
            return;
        };
        match outl_md::search::SearchQuery::new(&tp.query.as_string()) {
            None => tp.filtered = (0..tp.all.len()).collect(),
            Some(q) => {
                tp.filtered = tp
                    .all
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| {
                        let (n, s) = (
                            outl_md::search::fold(&t.name),
                            outl_md::search::fold(&t.slug),
                        );
                        q.matches_any(&[n.as_ref(), s.as_ref()])
                    })
                    .map(|(i, _)| i)
                    .collect();
            }
        }
        tp.selected = 0;
    }

    /// Accept the highlighted template. Structural templates deep-copy
    /// under the cursor; callable templates execute and insert stdout.
    pub(crate) fn accept_template_picker(&mut self) -> Result<bool> {
        let pick = match &self.overlay {
            Some(Overlay::TemplatePicker(tp)) => tp
                .filtered
                .get(tp.selected)
                .and_then(|&i| tp.all.get(i).cloned()),
            _ => None,
        };
        self.overlay = None;
        let Some(tpl) = pick else {
            return Ok(false);
        };

        if tpl.params.is_empty() {
            self.instantiate_template_at_cursor(&tpl.name);
        } else {
            self.overlay = Some(Overlay::Command(CommandState {
                buffer: format!("template {} ", tpl.name).into(),
            }));
        }
        Ok(false)
    }

    // --- inline autocomplete --------------------------------------------
    // `maybe_update_autocomplete`, `accept_autocomplete`, the
    // `candidates_for_*` helpers, and the `detect_trigger` free
    // function live in the sibling `actions::autocomplete` module so
    // each file owns one concern. Search this crate for those names
    // when wiring a new trigger.
}

pub(crate) fn truncate_for_snippet(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

/// Best-effort read of `title::` from a `.md` file. Returns the
/// (possibly trimmed) value or `None` if the file is unreadable or has
/// no title.
pub(crate) fn read_page_title(md: &Path) -> Option<String> {
    let text = std::fs::read_to_string(md).ok()?;
    let parsed = outl_md::parse::parse(&text);
    parsed
        .properties
        .iter()
        .find(|(k, _)| k == "title")
        .map(|(_, v)| v.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests;
