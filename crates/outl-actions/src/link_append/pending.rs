//! The one link waiting for the user's yes.
//!
//! A deep link can **propose** a block; only the user can approve it. The
//! parsed proposal never goes to the webview: the backend keeps it here,
//! under a one-time nonce, and the frontend gets the nonce plus whatever it
//! needs to ask the question. The commands that act ([`review`], confirm,
//! cancel) take only the nonce, so there is no command through which a
//! webview can hand arbitrary content to the write.
//!
//! ## Where this state lives now (root invariant 9)
//!
//! - **Who can write it**: [`PendingLinkAppend::stash`], called from
//!   [`crate::deeplink::deep_link_payload`] with a URL the OS delivered.
//! - **Who can read it**: the three commands, by nonce.
//! - **How a test gets its own copy**: it is a value
//!   (`PendingLinkAppend::default()`) owned by the host, not a global.
//! - **What cleans it up**: confirm, cancel and an already-landed key take
//!   the slot; a newer link replaces it; it dies with the process. A nonce
//!   that is not the one in the slot is [`Expired`], never a write.
//!
//! One slot on purpose: a second link while a question is open replaces the
//! first, and the first question's Add then answers "expired" (the same rule
//! as a second confirm dialog refusing the first).

use std::sync::{Mutex, MutexGuard, PoisonError};

use chrono::NaiveDate;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use super::{lookup, LinkAppendState};
use crate::deeplink::DailyAppend;

/// The nonce is not in the slot: the link was answered, replaced, or the
/// app restarted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("This link expired, open it again.")]
pub struct Expired;

/// One-slot holder of the parsed proposal and its nonce.
#[derive(Debug, Default)]
pub struct PendingLinkAppend {
    slot: Mutex<Option<(String, DailyAppend)>>,
}

impl PendingLinkAppend {
    fn slot(&self) -> MutexGuard<'_, Option<(String, DailyAppend)>> {
        // A poisoned slot only means a panic elsewhere while holding it;
        // the data is a plain value, so keep going.
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hold `append`, replacing any earlier proposal, and return its nonce.
    pub fn stash(&self, append: DailyAppend) -> String {
        let nonce = NodeId::new().to_string();
        *self.slot() = Some((nonce.clone(), append));
        nonce
    }

    /// A copy of the proposal for `nonce`, leaving the slot as it is.
    pub fn peek(&self, nonce: &str) -> Option<DailyAppend> {
        match &*self.slot() {
            Some((held, append)) if held == nonce => Some(append.clone()),
            _ => None,
        }
    }

    /// Remove and return the proposal for `nonce`. A second call with the
    /// same nonce finds nothing, which is what stops a double tap on Add
    /// from writing twice.
    pub fn take(&self, nonce: &str) -> Option<DailyAppend> {
        let mut slot = self.slot();
        match &*slot {
            Some((held, _)) if held == nonce => slot.take().map(|(_, append)| append),
            _ => None,
        }
    }

    /// Pin a `today` link to the day it was resolved to, so the question
    /// the user answered and the write that follows name the same day even
    /// if midnight passes between them.
    fn resolve_date(&self, nonce: &str, date: NaiveDate) {
        if let Some((held, append)) = &mut *self.slot() {
            if held == nonce {
                append.date = Some(date);
            }
        }
    }
}

/// What a client should do with a link, decided before any dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkAppendReview {
    /// Nothing was written for this key: ask the user. The slot keeps the
    /// proposal, with its day resolved.
    Pending {
        /// The day the block would land on.
        date: NaiveDate,
        /// What would be written.
        append: DailyAppend,
    },
    /// The key already landed and is alive: no question, no write. The slot
    /// is cleared.
    Existing {
        /// The page the block sits under now.
        page: NodeId,
        /// The block the earlier link created.
        block: NodeId,
    },
    /// The key landed and the block was deleted since. The slot is cleared.
    Trashed {
        /// The day the link named.
        date: NaiveDate,
    },
}

/// Look at the proposal held under `nonce` and say what to do, without
/// writing. `today` resolves a `daily/today` link.
pub fn review(
    workspace: &Workspace,
    pending: &PendingLinkAppend,
    nonce: &str,
    today: NaiveDate,
) -> Result<LinkAppendReview, Expired> {
    let append = pending.peek(nonce).ok_or(Expired)?;
    let date = append.date.unwrap_or(today);
    match lookup(workspace, append.source.as_deref(), &append.key) {
        LinkAppendState::Live { page, block } => {
            pending.take(nonce);
            Ok(LinkAppendReview::Existing { page, block })
        }
        LinkAppendState::Trashed => {
            pending.take(nonce);
            Ok(LinkAppendReview::Trashed { date })
        }
        LinkAppendState::Absent => {
            pending.resolve_date(nonce, date);
            Ok(LinkAppendReview::Pending {
                date,
                append: DailyAppend {
                    date: Some(date),
                    ..append
                },
            })
        }
    }
}
