//! The workspace's open tasks, as one list — the first [`TASK_LIMIT`]
//! of them, with the uncapped `total` beside them.
//!
//! "What do I still have to do" was answerable only by writing a
//! ` ```query ` block with `status: open` on some page.
//!
//! The marker vocabulary is [`crate::split_todo`]'s, so `TODO`,
//! `DOING` and the `[ ]` checkbox spelling all count, exactly as they
//! do for the checkbox a client draws. The list reads the projected
//! `.md` files the same way `search_blocks` does, which keeps trashed
//! blocks out by construction.
//!
//! **Why it lives here and not in `outl-tauri-shared`.** It was the
//! command behind mobile's Tasks tab, and the ordering below is a
//! product decision no client should re-derive — but the TUI cannot
//! depend on that crate (the dependency edge points the other way),
//! so `Capability::TaskList` was `Missing` there for a reason that was
//! about crate layout rather than about the terminal
//! ([#454](https://github.com/outlmd/outl/issues/454)).
//!
//! Third time this move was the answer: `take_due` came down for the
//! TUI's OSC 9 delivery, and `ProjectionRefusal` came down in #292
//! because the client with the hardest failure mode had no verdict at
//! all. The Tauri side keeps the `AppHost` wrapper and the offload.

use serde::Serialize;

use outl_md::block_index::BlockEntry;
use outl_md::index::WorkspaceIndex;

use crate::{split_todo, TodoState};

/// Rows sent to the client. The total is never capped, so a workspace
/// with more open tasks than this says so instead of looking complete.
pub const TASK_LIMIT: usize = 200;

/// Direct children shipped per task. Counts are never capped.
pub const SUBTASK_LIMIT: usize = 50;

/// One direct child of an open task, for the inline subtask list.
#[derive(Debug, Clone, Serialize)]
pub struct TaskChild {
    /// Node id of the child block, so the client can open it. The
    /// parent's id when the index has no entry for the child, which
    /// opens the page the child is on.
    pub id: String,
    /// `todo`, `doing` or `done`; `None` for a plain block.
    pub status: Option<String>,
    /// Child text with the marker stripped, on one line.
    pub text: String,
}

/// One open task on the wire.
#[derive(Debug, Clone, Serialize)]
pub struct TaskHit {
    /// Node id, so the client can zoom into the block once its page is open.
    pub id: String,
    /// Slug of the page hosting the task.
    pub source_slug: String,
    /// `todo` or `doing`.
    pub status: String,
    /// Block text with the task marker stripped, on one line.
    pub text: String,
    /// Direct children in outline order, at most [`SUBTASK_LIMIT`].
    pub children: Vec<TaskChild>,
    /// Every direct child, uncapped.
    pub children_total: usize,
    /// Direct children carrying a task marker, uncapped.
    pub subtasks_total: usize,
    /// Of those, the ones that are done.
    pub subtasks_done: usize,
}

/// The open tasks plus the count they were cut from.
#[derive(Debug, Clone, Serialize)]
pub struct OpenTasks {
    /// Every open task in the workspace, before the cap.
    pub total: usize,
    /// At most [`TASK_LIMIT`] rows: started tasks first, then the most
    /// recent journal days, then pages, each page in outline order.
    pub tasks: Vec<TaskHit>,
}

/// The selection and ordering behind `list_open_tasks`, split out so
/// it can be tested without a workspace on disk.
///
/// `pages` is only read for `PageEntry::is_journal` — the one existing
/// owner of "is this slug a journal", so the ranking below cannot
/// disagree with the rest of the app about what a journal is.
pub fn collect_open_tasks<'a>(
    blocks: impl Iterator<Item = &'a BlockEntry>,
    pages: &WorkspaceIndex,
    limit: usize,
) -> OpenTasks {
    let mut open: Vec<(TodoState, &BlockEntry, &str)> = blocks
        .filter_map(|b| match split_todo(&b.text) {
            (Some(s @ (TodoState::Todo | TodoState::Doing)), body) => Some((s, b, body)),
            _ => None,
        })
        .collect();
    // Started tasks first, then journals, then named pages. Journal
    // slugs are ISO dates, so a *descending* slug puts the latest day
    // first; named pages are alphabetical, because nobody scans those by
    // recency and reverse alphabetical is not an order anyone asked for.
    //
    // The two need separate arms: one descending comparison for both
    // puts every letter-initial slug above every ISO date (`i` is 0x69,
    // `2` is 0x32), so journals landed last and named pages came back
    // Z-to-A.
    let journal = |slug: &str| pages.by_slug(slug).is_some_and(|p| p.is_journal);
    open.sort_by(|(sa, a, _), (sb, b, _)| {
        let started = |s: &TodoState| u8::from(*s != TodoState::Doing);
        let (ja, jb) = (journal(&a.source_slug), journal(&b.source_slug));
        started(sa)
            .cmp(&started(sb))
            .then_with(|| u8::from(!ja).cmp(&u8::from(!jb)))
            .then_with(|| {
                if ja && jb {
                    b.source_slug.cmp(&a.source_slug)
                } else {
                    a.source_slug.cmp(&b.source_slug)
                }
            })
            .then_with(|| a.source_block_path.cmp(&b.source_block_path))
    });
    let total = open.len();
    let tasks = open
        .into_iter()
        .take(limit)
        .map(|(s, b, body)| {
            // Only for the emitted rows: the uncapped set never pays
            // for its children (invariant 15).
            let subtasks = Subtasks::of(b, pages);
            TaskHit {
                id: b.id.to_string(),
                source_slug: b.source_slug.clone(),
                status: if s == TodoState::Doing {
                    "doing"
                } else {
                    "todo"
                }
                .into(),
                text: one_line(body),
                children: subtasks.children,
                children_total: b.children.len(),
                subtasks_total: subtasks.total,
                subtasks_done: subtasks.done,
            }
        })
        .collect();
    OpenTasks { total, tasks }
}

fn one_line(body: &str) -> String {
    body.replace('\n', " ").trim().to_string()
}

/// A task's direct children and the marker counts over all of them.
struct Subtasks {
    children: Vec<TaskChild>,
    total: usize,
    done: usize,
}

impl Subtasks {
    /// Counts come from the cloned subtree on the entry, so they never
    /// depend on the id lookup. A child the index has no entry for is
    /// shipped under the parent's id: tapping it opens the parent, where
    /// the child is on screen. Dropping it instead made
    /// `children_total - children.len()` read as "more beyond the cap"
    /// for a child that was not beyond it, and a parent whose children
    /// all missed expanded into an empty list.
    fn of(parent: &BlockEntry, pages: &WorkspaceIndex) -> Self {
        let (mut total, mut done) = (0, 0);
        let mut children = Vec::new();
        for (i, child) in parent.children.iter().enumerate() {
            let (state, body) = split_todo(&child.text);
            if let Some(state) = state {
                total += 1;
                done += usize::from(state == TodoState::Done);
            }
            if children.len() == SUBTASK_LIMIT {
                continue;
            }
            let mut path = parent.source_block_path.clone();
            path.push(i);
            let id = pages
                .block_at_location(&parent.source_slug, &path)
                .map_or(parent.id, |entry| entry.id);
            children.push(TaskChild {
                id: id.to_string(),
                status: state.map(|s| {
                    match s {
                        TodoState::Todo => "todo",
                        TodoState::Doing => "doing",
                        TodoState::Done => "done",
                    }
                    .to_string()
                }),
                text: one_line(body),
            });
        }
        Self {
            children,
            total,
            done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use outl_core::id::NodeId;
    use outl_md::index::PageEntry;
    use outl_md::IdentifiedNode;

    /// The page-kind signal the ordering reads, built by hand so the
    /// test needs no workspace on disk. `is_journal` is the only field
    /// `collect_open_tasks` looks at.
    fn pages(entries: &[(&str, bool)]) -> WorkspaceIndex {
        let mut idx = WorkspaceIndex::default();
        for (slug, is_journal) in entries {
            idx.insert_page(PageEntry {
                path: format!("{slug}.md").into(),
                slug: (*slug).to_string(),
                title: (*slug).to_string(),
                icon: None,
                is_journal: *is_journal,
                is_template: false,
                pinned: false,
                page_type: None,
                aliases: Vec::new(),
            });
        }
        idx
    }

    fn block(slug: &str, path: &[usize], text: &str) -> BlockEntry {
        BlockEntry {
            id: NodeId::new(),
            ref_handle: "blk-000000".into(),
            source_slug: slug.into(),
            source_path: format!("{slug}.md").into(),
            source_block_path: path.to_vec(),
            text: text.into(),
            text_fold: text.to_lowercase(),
            properties: Vec::new(),
            children: Vec::new(),
        }
    }

    /// **`1on1-with-mario` is load-bearing, not decoration.** `slugify`
    /// keeps digits, so a page called "1on1 with Mario" really slugs to
    /// that — and `'1'` (0x31) sorts *below* `'2'` (0x32), which every
    /// ISO journal slug starts with. A named page whose slug begins with
    /// a letter would be ordered correctly by the ascending tiebreak
    /// alone, so the journal-first arm could be deleted with every test
    /// still green. Replacing this slug with `archive` re-opens that
    /// hole: on a journal-first product, every `1on1`, `2026-review` and
    /// `0-inbox` page would outrank today.
    #[test]
    fn keeps_open_tasks_and_orders_started_then_latest_day_then_pages() {
        let blocks = [
            block("2026-10-10", &[0], "TODO older day"),
            block("2026-10-12", &[1], "TODO second on today"),
            block("2026-10-12", &[0], "[ ] first on today"),
            block("2026-10-11", &[0], "DONE finished"),
            block("2026-10-09", &[2], "DOING started a while ago"),
            block("inbox", &[0], "plain text, not a task"),
            block("inbox", &[1], "TODO on a named page"),
            block("1on1-with-mario", &[0], "TODO on 1on1"),
        ];
        let index = pages(&[
            ("2026-10-09", true),
            ("2026-10-10", true),
            ("2026-10-11", true),
            ("2026-10-12", true),
            ("inbox", false),
            ("1on1-with-mario", false),
        ]);
        let out = collect_open_tasks(blocks.iter(), &index, 10);
        let texts: Vec<_> = out.tasks.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "started a while ago",
                "first on today",
                "second on today",
                "older day",
                "on 1on1",
                "on a named page",
            ]
        );
        assert_eq!(out.total, 6);
        assert_eq!(out.tasks[0].status, "doing");
        assert_eq!(out.tasks[1].status, "todo");
    }

    /// A page whose first top-level block is `parent_text` with the
    /// given children (each `(text, grandchildren)`), indexed for real
    /// so `block_at_location` resolves the ids.
    fn indexed_page(
        parent_text: &str,
        kids: &[(&str, &[&str])],
    ) -> (WorkspaceIndex, BlockEntry, Vec<NodeId>) {
        let node = |text: &str, children: Vec<IdentifiedNode>| IdentifiedNode {
            id: NodeId::new(),
            text: text.into(),
            properties: Vec::new(),
            children,
        };
        let children: Vec<_> = kids
            .iter()
            .map(|(t, gs)| node(t, gs.iter().map(|g| node(g, Vec::new())).collect()))
            .collect();
        let ids = children.iter().map(|c| c.id).collect();
        let parent = node(parent_text, children);
        let mut idx = pages(&[("inbox", false)]);
        idx.collect_page_blocks_from_tree(
            "inbox",
            "inbox.md".as_ref(),
            std::slice::from_ref(&parent),
        );
        let entry = idx.block_by_id(parent.id).expect("indexed").clone();
        (idx, entry, ids)
    }

    #[test]
    fn counts_direct_children_and_resolves_their_ids() {
        let (idx, parent, ids) = indexed_page(
            "TODO ship",
            &[
                ("DONE write", &[]),
                ("TODO review", &["TODO grandchild", "DONE grandchild"]),
                ("DOING test", &[]),
                ("just a note", &[]),
            ],
        );
        let out = collect_open_tasks([&parent].into_iter(), &idx, 10);
        let t = &out.tasks[0];
        assert_eq!(t.children_total, 4);
        assert_eq!(
            t.subtasks_total, 3,
            "plain block and grandchildren excluded"
        );
        assert_eq!(t.subtasks_done, 1);
        let got: Vec<_> = t
            .children
            .iter()
            .map(|c| (c.id.clone(), c.status.as_deref(), c.text.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (ids[0].to_string(), Some("done"), "write"),
                (ids[1].to_string(), Some("todo"), "review"),
                (ids[2].to_string(), Some("doing"), "test"),
                (ids[3].to_string(), None, "just a note"),
            ]
        );
    }

    #[test]
    fn a_task_without_children_reports_zeroes() {
        let blocks = [block("inbox", &[0], "TODO alone")];
        let out = collect_open_tasks(blocks.iter(), &pages(&[("inbox", false)]), 10);
        let t = &out.tasks[0];
        assert!(t.children.is_empty());
        assert_eq!(
            (t.children_total, t.subtasks_total, t.subtasks_done),
            (0, 0, 0)
        );
    }

    #[test]
    fn the_subtask_cap_keeps_the_totals() {
        let texts: Vec<String> = (0..SUBTASK_LIMIT + 5)
            .map(|i| format!("{} item {i}", if i % 2 == 0 { "DONE" } else { "TODO" }))
            .collect();
        let kids: Vec<(&str, &[&str])> = texts.iter().map(|t| (t.as_str(), &[][..])).collect();
        let (idx, parent, _) = indexed_page("TODO big", &kids);
        let out = collect_open_tasks([&parent].into_iter(), &idx, 10);
        let t = &out.tasks[0];
        assert_eq!(t.children.len(), SUBTASK_LIMIT);
        assert_eq!(t.children_total, SUBTASK_LIMIT + 5);
        assert_eq!(t.subtasks_total, SUBTASK_LIMIT + 5);
        assert_eq!(t.subtasks_done, (SUBTASK_LIMIT + 5).div_ceil(2));
    }

    /// A child the index cannot resolve is still shipped, under the
    /// parent's id, so `children_total - children.len()` only ever
    /// means "past the cap".
    #[test]
    fn an_unresolvable_child_opens_its_parent() {
        let (_, parent, _) = indexed_page("TODO ship", &[("DONE a", &[]), ("TODO b", &[])]);
        let empty = pages(&[("inbox", false)]);
        let out = collect_open_tasks([&parent].into_iter(), &empty, 10);
        let t = &out.tasks[0];
        let parent_id = parent.id.to_string();
        assert_eq!(
            t.children.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            [parent_id.as_str(), parent_id.as_str()]
        );
        assert_eq!(t.children[0].status.as_deref(), Some("done"));
        assert_eq!(t.children[1].text, "b");
        assert_eq!(
            (t.children_total, t.subtasks_total, t.subtasks_done),
            (2, 2, 1)
        );
    }

    /// The cap cuts rows before their children are built. This pins the
    /// shape (a cut-off row is not on the wire, children and all); that
    /// it is never *visited* rests on `.take(limit)` running before
    /// `.map`, which no count here can observe.
    #[test]
    fn only_emitted_rows_carry_children() {
        let (idx, parent, _) = indexed_page("TODO ship", &[("TODO a", &[])]);
        let plain = block("inbox", &[5], "TODO later");
        let out = collect_open_tasks([&parent, &plain].into_iter(), &idx, 1);
        assert_eq!(out.total, 2);
        assert_eq!(out.tasks.len(), 1);
        assert_eq!(out.tasks[0].children.len(), 1);
    }

    #[test]
    fn the_total_survives_the_cap() {
        let blocks: Vec<_> = (0..5).map(|i| block("inbox", &[i], "TODO x")).collect();
        let index = pages(&[("inbox", false)]);
        let out = collect_open_tasks(blocks.iter(), &index, 2);
        assert_eq!(out.tasks.len(), 2);
        assert_eq!(out.total, 5);
    }

    /// Being started crosses the journal / named-page split: a `DOING`
    /// on a named page is still the thing the user is in the middle of.
    #[test]
    fn started_outranks_the_journal_first_rule() {
        let blocks = [
            block("2026-10-12", &[0], "TODO today"),
            block("inbox", &[0], "DOING started on a named page"),
        ];
        let index = pages(&[("2026-10-12", true), ("inbox", false)]);
        let out = collect_open_tasks(blocks.iter(), &index, 10);
        let texts: Vec<_> = out.tasks.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(texts, ["started on a named page", "today"]);
    }
}
