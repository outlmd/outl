//! Received ops that claim OUR actor: what they are, and how loudly to say so.
//!
//! The refusal itself stays in `oplog.rs`: `write_deduped_batch` never writes
//! `ops-<local>.jsonl`, whatever a peer sends. This module owns the question
//! that comes after the refusal, which is how to *report* it.
//!
//! Two different things arrive under our actor id and the old single WARN
//! could not tell them apart:
//!
//! - **An echo.** The op's HLC is already in our log. A peer on a build older
//!   than the `origin` fix resends our own actor's gap window on every
//!   exchange, so a converged device sees the same ops come back every few
//!   seconds. Nothing is wrong with them; they are refused because the rule
//!   is per actor, not because they are suspect. They are counted and logged
//!   at `debug`.
//! - **A claim.** The HLC is not in our log (after the self-heal of a holed
//!   sidecar had its look): a forged op, or our own history being short. That
//!   is what the guard exists for and what an operator has to see.
//!
//! Even claims are rate limited. One old peer resending a window we cannot
//! satisfy produces a refusal per exchange, forever, and a WARN per exchange
//! buries every other line. [`ClaimWarnLimiter`] gives the first batch from a
//! peer its WARN at once and folds the following ones into the next WARN after
//! [`OWN_CLAIM_WARN_INTERVAL`], with the totals since the last one.
//!
//! The limiter is a pure struct that takes `now`, so a test drives it without
//! sleeping. Its key is the peer's log label, so an alias rename starts a new
//! window, and the map holds one small entry per (ops dir, peer) that ever
//! claimed our actor, which is bounded by the number of paired devices.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use outl_core::hlc::Hlc;
use outl_core::id::ActorId;
use tracing::{debug, warn};

/// What one received batch did to the log.
///
/// `echoed_own` and `refused_own` count **distinct HLCs**: a batch that
/// repeats one of our ops twice reports it once, so the numbers say how many
/// ops the peer is talking about rather than how many times it said so.
/// Neither is ever written; both are refusals, split by whether we already
/// hold the op.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IngestOutcome {
    /// Ops appended to a peer's `ops-<actor>.jsonl`.
    pub applied: usize,
    /// Ops under our actor whose HLC our log already holds.
    pub echoed_own: usize,
    /// Ops under our actor whose HLC our log does not hold.
    pub refused_own: usize,
}

/// The ops of one batch that claim our actor, classified as they are seen.
#[derive(Default)]
pub(crate) struct OwnClaims {
    seen: HashSet<Hlc>,
    echoed: usize,
    unlisted: Vec<Hlc>,
}

impl OwnClaims {
    /// Note one op claiming our actor. A repeated HLC is ignored.
    ///
    /// `present` is the census: a hit is an echo, a miss is unlisted and has
    /// to be checked against our own log before it counts as a claim.
    pub(crate) fn record(&mut self, ts: Hlc, present: &HashSet<Hlc>) {
        if !self.seen.insert(ts) {
            return;
        }
        if present.contains(&ts) {
            self.echoed += 1;
        } else {
            self.unlisted.push(ts);
        }
    }

    /// The HLCs the census did not list, for the self-heal to look up.
    pub(crate) fn unlisted(&self) -> &[Hlc] {
        &self.unlisted
    }

    /// Final `(echoed, refused)` once the self-heal has answered.
    ///
    /// `healed` is how many unlisted HLCs the heal found in our own log, and
    /// those are echoes. `None` means the heal did not run (cooldown) or
    /// failed, and every unlisted HLC counts as refused: the conservative
    /// side, because saying "echo" about an op we could not verify would hide
    /// a forgery.
    pub(crate) fn settle(self, healed: Option<usize>) -> (usize, usize) {
        let found = healed.unwrap_or(0).min(self.unlisted.len());
        (self.echoed + found, self.unlisted.len() - found)
    }
}

/// Minimum time between two WARNs about the same peer.
///
/// The same value as `OWN_INDEX_CHECK_COOLDOWN` on purpose: one self-heal
/// pass and one WARN per directory and peer per interval.
pub(crate) const OWN_CLAIM_WARN_INTERVAL: Duration = Duration::from_secs(300);

/// Totals carried by a WARN: everything since the previous one, inclusive of
/// the batch that triggered it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ClaimReport {
    pub(crate) batches: usize,
    pub(crate) refused: usize,
    pub(crate) echoed: usize,
}

struct Window {
    last_warn: Instant,
    pending: ClaimReport,
}

/// Decides when a refused-claims batch earns a WARN. Pure: no clock, no I/O.
#[derive(Default)]
pub(crate) struct ClaimWarnLimiter {
    windows: HashMap<(PathBuf, String), Window>,
}

impl ClaimWarnLimiter {
    /// Record one batch with `refused > 0` from `peer` at `now`.
    ///
    /// The first batch from a peer reports at once. Later ones inside
    /// [`OWN_CLAIM_WARN_INTERVAL`] are accumulated and return `None`. The
    /// first one at or after the interval returns the totals since the last
    /// report, itself included, and starts a new window.
    pub(crate) fn observe(
        &mut self,
        ops_dir: &Path,
        peer: &str,
        refused: usize,
        echoed: usize,
        now: Instant,
    ) -> Option<ClaimReport> {
        let batch = ClaimReport {
            batches: 1,
            refused,
            echoed,
        };
        let key = (ops_dir.to_path_buf(), peer.to_string());
        match self.windows.entry(key) {
            Entry::Vacant(slot) => {
                slot.insert(Window {
                    last_warn: now,
                    pending: ClaimReport::default(),
                });
                Some(batch)
            }
            Entry::Occupied(mut slot) => {
                let window = slot.get_mut();
                window.pending.batches += batch.batches;
                window.pending.refused += batch.refused;
                window.pending.echoed += batch.echoed;
                if now.saturating_duration_since(window.last_warn) < OWN_CLAIM_WARN_INTERVAL {
                    return None;
                }
                window.last_warn = now;
                Some(std::mem::take(&mut window.pending))
            }
        }
    }
}

/// What a batch's own-actor numbers call for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum OwnClaimVerdict {
    /// No op claimed our actor.
    Quiet,
    /// Only echoes of ops we hold: a `debug` line, never a WARN.
    EchoOnly(usize),
    /// A refused claim, and the limiter lets this one speak.
    Warn(ClaimReport),
    /// A refused claim, folded into the next WARN.
    Suppressed,
}

/// Pure decision for one batch. Never touches the limiter without a claim.
pub(crate) fn own_claim_verdict(
    limiter: &mut ClaimWarnLimiter,
    ops_dir: &Path,
    peer: &str,
    outcome: &IngestOutcome,
    now: Instant,
) -> OwnClaimVerdict {
    if outcome.refused_own == 0 {
        return match outcome.echoed_own {
            0 => OwnClaimVerdict::Quiet,
            n => OwnClaimVerdict::EchoOnly(n),
        };
    }
    match limiter.observe(ops_dir, peer, outcome.refused_own, outcome.echoed_own, now) {
        Some(report) => OwnClaimVerdict::Warn(report),
        None => OwnClaimVerdict::Suppressed,
    }
}

/// Log what `outcome` says about ops claiming our actor.
///
/// `peer` is the lazy log label. It is rendered (one `peers.json` read) only
/// when something was refused, so the ordinary batch and the echo-only batch
/// cost nothing here.
pub(crate) fn report_own_claims(
    ops_dir: &Path,
    peer: &(dyn Display + Sync),
    local_actor: ActorId,
    outcome: &IngestOutcome,
) {
    static LIMITER: OnceLock<Mutex<ClaimWarnLimiter>> = OnceLock::new();

    if outcome.refused_own == 0 && outcome.echoed_own == 0 {
        return;
    }
    let label = if outcome.refused_own > 0 {
        peer.to_string()
    } else {
        String::new()
    };
    let verdict = {
        let mut limiter = LIMITER
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        own_claim_verdict(&mut limiter, ops_dir, &label, outcome, Instant::now())
    };
    match verdict {
        OwnClaimVerdict::EchoOnly(echoed) => debug!(
            echoed,
            actor = %local_actor,
            "{echoed} received op(s) under this device's actor id are echoes of ops we hold"
        ),
        OwnClaimVerdict::Warn(report) => {
            let ClaimReport {
                batches,
                refused,
                echoed,
            } = report;
            warn!(
                peer = %label,
                refused,
                echoed,
                batches,
                actor = %local_actor,
                "refused {refused} op(s) from {label} claiming this device's actor id \
                 ({echoed} more were echoes of ops we hold, {batches} batch(es) since the \
                 last warning); usually a peer on a build older than the origin fix \
                 resending our log, otherwise our own history is short or the op is forged"
            );
        }
        OwnClaimVerdict::Quiet | OwnClaimVerdict::Suppressed => {}
    }
}

#[cfg(test)]
mod tests;
