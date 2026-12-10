//! A deep link proposes a block; these three commands are how the user's
//! answer reaches the workspace (`outl://daily/…?append=…&key=…`).
//!
//! **No command here accepts content.** The parsed proposal is parked in
//! the host's [`PendingLinkAppend`] when the URL arrives
//! (`outl_actions::deep_link_payload`), and the webview holds only a
//! one-time nonce. A compromised or confused frontend can therefore only
//! confirm the proposal the OS delivered, never hand this module markdown
//! of its own.
//!
//! - [`deep_link_append_status`]: ask first. The key that already landed
//!   (alive or deleted) answers without a question and without a write; a
//!   fresh one comes back as the text and day to put in front of the user.
//! - [`deep_link_append_confirm`]: the yes. Takes the slot **before** the
//!   write, so a double tap cannot write twice, and commits through
//!   [`finish_in_page_with`] like any other page mutation.
//! - [`deep_link_append_cancel`]: the no. Writes nothing.
//!
//! The write, the idempotency and the nonce rules are
//! `outl_actions::link_append`'s; this is the IPC adapter.

use outl_actions::dates::journal_slug;
use outl_actions::link_append::{
    append_to_daily, review, LinkAppendOutcome, LinkAppendReview, PendingLinkAppend,
};
use outl_actions::page::{page_id_from_slug, page_meta};
use outl_core::id::NodeId;
use serde::Serialize;

use crate::commit::finish_in_page_with;
use crate::helpers::{build_page_view, with_ws};
use crate::host::AppHost;
use crate::state::PageView;

/// What a client does with a deep link that proposed a block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum LinkAppendStatus {
    /// Nothing was written for this key: ask the user. `markdown` is the
    /// exact text to show, as plain text.
    Pending {
        /// Echo of the nonce to confirm or cancel with.
        nonce: String,
        /// The day it would land on, `YYYY-MM-DD`.
        date: String,
        /// Who sent it, when it said.
        source: Option<String>,
        /// What would be written, verbatim.
        markdown: String,
    },
    /// The key already landed and is alive: navigate, do not ask.
    Existing {
        /// Slug of the page the block sits on now.
        slug: String,
        /// The block to focus.
        block_id: String,
    },
    /// The key landed once and was deleted: say so, write nothing.
    Trashed {
        /// The day the link named, `YYYY-MM-DD`.
        date: String,
    },
}

/// What the confirm wrote, for the client to land on.
#[derive(Debug, Clone, Serialize)]
pub struct LinkAppendLanded {
    /// The page the block is on, ready to render.
    pub view: PageView,
    /// The first block the link created (or found), to focus.
    pub block_id: String,
}

const UNAVAILABLE: &str = "This client does not take links that add text.";

fn pending_of<S: AppHost>(state: &S) -> Result<&PendingLinkAppend, String> {
    state
        .pending_link_append()
        .ok_or_else(|| UNAVAILABLE.to_string())
}

/// Look at the proposal held under `nonce` and say what to do.
pub fn deep_link_append_status<S: AppHost>(
    state: &S,
    nonce: String,
) -> Result<LinkAppendStatus, String> {
    let pending = pending_of(state)?;
    let today = outl_actions::clock::today();
    let reviewed = with_ws(state, |ws| {
        review(ws, pending, &nonce, today)
            .map(|r| {
                let existing_slug = match &r {
                    LinkAppendReview::Existing { page, .. } => page_meta(ws, *page).map(|m| m.slug),
                    _ => None,
                };
                (r, existing_slug)
            })
            .map_err(|e| e.to_string())
    })?;
    Ok(match reviewed {
        (LinkAppendReview::Pending { date, append }, _) => LinkAppendStatus::Pending {
            nonce,
            date: date.format("%Y-%m-%d").to_string(),
            source: append.source,
            markdown: append.markdown,
        },
        (LinkAppendReview::Existing { block, .. }, Some(slug)) => LinkAppendStatus::Existing {
            slug,
            block_id: block.to_string(),
        },
        // A live block under something that is not a page: nothing to
        // navigate to, so say what a deleted one says.
        (LinkAppendReview::Existing { .. }, None) => LinkAppendStatus::Trashed {
            date: today.format("%Y-%m-%d").to_string(),
        },
        (LinkAppendReview::Trashed { date }, _) => LinkAppendStatus::Trashed {
            date: date.format("%Y-%m-%d").to_string(),
        },
    })
}

/// The user said yes: write the block and return the page to show.
pub fn deep_link_append_confirm<S: AppHost>(
    state: &S,
    nonce: String,
) -> Result<LinkAppendLanded, String> {
    let pending = pending_of(state)?;
    // Taken before the write: a second tap finds an empty slot.
    let append = pending
        .take(&nonce)
        .ok_or_else(|| outl_actions::link_append::Expired.to_string())?;
    let date = append.date.unwrap_or_else(outl_actions::clock::today);
    // Page ids derive from the slug, so the journal's id is known before
    // `append_to_daily` creates it: the same trick `open_with` uses.
    let journal = page_id_from_slug(&journal_slug(date));

    let (outcome, view) = finish_in_page_with(state, journal, |ws| {
        append_to_daily(
            ws,
            state.hlc(),
            date,
            append.source.as_deref(),
            &append.key,
            &append.markdown,
        )
    })?;
    match outcome {
        LinkAppendOutcome::Created { block, .. } => Ok(landed(view, block)),
        // Written by someone else between the question and the answer: the
        // block exists, on a page that may not be the journal.
        LinkAppendOutcome::Existing { page, block } if page == journal => Ok(landed(view, block)),
        LinkAppendOutcome::Existing { page, block } => {
            let root = state.storage_root()?;
            let view = with_ws(state, |ws| {
                build_page_view(ws, &root, page).map_err(|e| e.to_string())
            })?;
            Ok(landed(view, block))
        }
        LinkAppendOutcome::Trashed => {
            Err("This was added before and deleted since. Restore it from Trash.".to_string())
        }
    }
}

fn landed(view: PageView, block: NodeId) -> LinkAppendLanded {
    LinkAppendLanded {
        view,
        block_id: block.to_string(),
    }
}

/// The user said no: drop the proposal, write nothing.
pub fn deep_link_append_cancel<S: AppHost>(state: &S, nonce: String) -> Result<(), String> {
    pending_of(state)?.take(&nonce);
    Ok(())
}
