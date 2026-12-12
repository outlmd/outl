//! Per-peer retry backoff for the catch-up loop (issue #711).
//!
//! Before this, a failed catch-up dial dropped the peer's timestamp and let the
//! next tick dial it again, forever: a phone that was off for a week cost a
//! dial and a `WARN` every 8s for that week, and a peer that refused us (not
//! paired, different workspace) was asked again at the same rate although no
//! retry can succeed until a person acts. One real `tui.log` held 11,399
//! `WARN` lines, 6,110 of them this one, and the line that mattered was buried
//! under thousands of copies of itself.
//!
//! The state is local reachability, so it lives in memory and never becomes an
//! `Op` (root `CLAUDE.md` invariant 7 is about state that must converge; this
//! is per-device and per-session by definition).
//!
//! **What clears a peer's backoff**, and why each one:
//! - a clean sync ([`Backoff::record_success`]);
//! - the peer proving it syncs after the failure, from any path: an inbound
//!   dial `authz` approved, or a forced `sync_now` pass or gossip-triggered dial
//!   that completed (`PeerHealthMap::last_confirmed`). A bare connect does not
//!   count: a refusal arrives *after* the connection opens, so a forced pass
//!   against a peer that still refuses (mobile fires one every 3s) would
//!   otherwise undo the backoff on every timer tick;
//! - a different address for it in `peers.json` (re-paired, new relay, new LAN
//!   address): the old failure says nothing about the new route;
//! - a workspace id change ([`Backoff::clear`]): every peer is re-dialed under
//!   the adopted id, same as the `last_synced` dedup.
//!
//! The forced pass (`force_sync_all`) never consults this: "sync now" dials
//! every peer, which is the point of pressing it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use iroh::{EndpointAddr, EndpointId};

/// The longest a failing peer waits between catch-up dials.
pub(crate) const BACKOFF_CAP: Duration = Duration::from_secs(5 * 60);

/// Why a catch-up dial failed, as far as retrying is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureKind {
    /// Timed out, reset, relay down, broke mid-exchange: the peer may come
    /// back on its own, so retries back off exponentially.
    Unreachable,
    /// The peer answered and said no (this device is not paired with it, a
    /// different workspace, a build without the post-quantum exchange). No
    /// retry succeeds until someone acts, so it waits the full cap at once.
    Refused,
}

impl FailureKind {
    /// Classify a `delta_sync` error.
    ///
    /// A refusal arrives as `anyhow` context whose text is one of the
    /// sentences in [`REFUSALS`] (`read_failure_context` and the
    /// post-quantum gate put it there), so the chain is searched for an exact
    /// match rather than a substring a peer-supplied message could forge.
    pub(crate) fn classify(err: &anyhow::Error) -> Self {
        let refused = err
            .chain()
            .any(|cause| REFUSALS.contains(&cause.to_string().as_str()));
        if refused {
            Self::Refused
        } else {
            Self::Unreachable
        }
    }
}

/// Every error sentence that means "the peer refused, a person must act".
const REFUSALS: [&str; 3] = [
    crate::protocol::REFUSED_DIFFERENT_WORKSPACE,
    crate::protocol::REFUSED_NOT_PAIRED,
    crate::pq::PEER_NEEDS_UPDATE,
];

/// How loud a failure should be logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Report {
    /// First failure since the peer was last fine, or a different kind of
    /// failure than the last one: worth a `WARN`.
    New,
    /// Same failure again: `DEBUG`, so the first one stays readable.
    Repeat,
}

#[derive(Debug)]
struct Failing {
    fails: u32,
    kind: FailureKind,
    failed_at: Instant,
    next_try: Instant,
    addr: EndpointAddr,
}

/// Per-peer backoff state, owned by one catch-up loop.
#[derive(Debug, Default)]
pub(crate) struct Backoff {
    peers: HashMap<EndpointId, Failing>,
}

impl Backoff {
    /// Whether the catch-up loop may dial `addr` at `now`.
    ///
    /// `last_confirmed` is the newest moment the peer proved it syncs with us
    /// (the health map's `last_confirmed`). A confirmation after the recorded
    /// failure, or an address that differs from the one that failed, forgets
    /// the failure, so the peer is dialed right away.
    pub(crate) fn should_dial(
        &mut self,
        addr: &EndpointAddr,
        now: Instant,
        last_confirmed: Option<Instant>,
    ) -> bool {
        let Some(failing) = self.peers.get(&addr.id) else {
            return true;
        };
        let confirmed_since = last_confirmed.is_some_and(|t| t > failing.failed_at);
        if confirmed_since || failing.addr != *addr {
            self.peers.remove(&addr.id);
            return true;
        }
        now >= failing.next_try
    }

    /// Record a failed dial and schedule the next one.
    ///
    /// `period` is the loop's cadence when the dial failed, so the first retry
    /// lands on the next tick exactly as it did before backoff existed, and
    /// each further failure doubles the wait up to [`BACKOFF_CAP`]. A refusal
    /// waits the cap at once.
    pub(crate) fn record_failure(
        &mut self,
        addr: &EndpointAddr,
        kind: FailureKind,
        period: Duration,
        now: Instant,
    ) -> Report {
        let prev = self.peers.remove(&addr.id);
        let report = match &prev {
            Some(p) if p.kind == kind => Report::Repeat,
            _ => Report::New,
        };
        let fails = prev.map_or(0, |p| p.fails).saturating_add(1);
        let delay = match kind {
            FailureKind::Refused => BACKOFF_CAP,
            FailureKind::Unreachable => {
                // 2^(fails-1), saturating well before the cap could overflow.
                let factor = 1u32 << (fails - 1).min(20);
                period.saturating_mul(factor).min(BACKOFF_CAP)
            }
        };
        self.peers.insert(
            addr.id,
            Failing {
                fails,
                kind,
                failed_at: now,
                next_try: now + delay,
                addr: addr.clone(),
            },
        );
        report
    }

    /// How long until `nid` is dialed again, if it is backing off.
    pub(crate) fn delay_of(&self, nid: &EndpointId, now: Instant) -> Option<Duration> {
        self.peers
            .get(nid)
            .map(|p| p.next_try.saturating_duration_since(now))
    }

    /// Forget `nid`'s failures after a clean sync.
    pub(crate) fn record_success(&mut self, nid: &EndpointId) {
        self.peers.remove(nid);
    }

    /// Forget every failure (the workspace id changed).
    pub(crate) fn clear(&mut self) {
        self.peers.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERIOD: Duration = Duration::from_secs(8);

    fn addr() -> EndpointAddr {
        EndpointAddr::new(iroh::SecretKey::generate().public())
    }

    /// The instants at which a peer that fails every time gets dialed, polling
    /// once per `PERIOD` for `ticks` ticks.
    fn dial_times(ticks: u32) -> Vec<Duration> {
        let mut b = Backoff::default();
        let peer = addr();
        let t0 = Instant::now();
        let mut dialed = Vec::new();
        for tick in 0..ticks {
            let now = t0 + PERIOD * tick;
            if b.should_dial(&peer, now, None) {
                dialed.push(now - t0);
                b.record_failure(&peer, FailureKind::Unreachable, PERIOD, now);
            }
        }
        dialed
    }

    #[test]
    fn a_peer_that_never_failed_is_dialed() {
        let mut b = Backoff::default();
        assert!(b.should_dial(&addr(), Instant::now(), None));
    }

    #[test]
    fn the_first_retry_lands_on_the_next_tick_then_the_wait_doubles() {
        let secs: Vec<u64> = dial_times(16).iter().map(Duration::as_secs).collect();
        // 0, +8, +16, +32, +64: the gaps double.
        assert_eq!(secs, vec![0, 8, 24, 56, 120]);
    }

    #[test]
    fn the_wait_stops_growing_at_the_cap() {
        let mut b = Backoff::default();
        let peer = addr();
        let now = Instant::now();
        for _ in 0..40 {
            b.record_failure(&peer, FailureKind::Unreachable, PERIOD, now);
        }
        assert_eq!(b.delay_of(&peer.id, now), Some(BACKOFF_CAP));
    }

    /// The structural bound: a peer that fails every time is dialed
    /// O(log N) times over N ticks, not N times.
    #[test]
    fn a_week_of_failures_costs_a_few_thousand_dials_not_seventy_five_thousand() {
        let week_of_ticks = (7 * 24 * 3600 / PERIOD.as_secs()) as u32;
        let dials = dial_times(week_of_ticks).len();
        // Once at the cap, one dial per 5 min: 2016 a week, plus the ramp.
        let at_cap = (7 * 24 * 3600 / BACKOFF_CAP.as_secs()) as usize;
        assert!(
            dials <= at_cap + 10,
            "{dials} dials in {week_of_ticks} ticks; expected about {at_cap}"
        );
    }

    #[test]
    fn a_refusal_waits_the_cap_at_once() {
        let mut b = Backoff::default();
        let peer = addr();
        let now = Instant::now();
        b.record_failure(&peer, FailureKind::Refused, PERIOD, now);
        assert_eq!(b.delay_of(&peer.id, now), Some(BACKOFF_CAP));
        assert!(!b.should_dial(&peer, now + BACKOFF_CAP - PERIOD, None));
        assert!(b.should_dial(&peer, now + BACKOFF_CAP, None));
    }

    #[test]
    fn success_forgets_the_failures() {
        let mut b = Backoff::default();
        let peer = addr();
        let now = Instant::now();
        b.record_failure(&peer, FailureKind::Unreachable, PERIOD, now);
        b.record_failure(&peer, FailureKind::Unreachable, PERIOD, now);
        b.record_success(&peer.id);
        assert!(b.should_dial(&peer, now, None));
        // And the next failure starts the ramp over, loudly.
        assert_eq!(
            b.record_failure(&peer, FailureKind::Unreachable, PERIOD, now),
            Report::New
        );
        assert_eq!(b.delay_of(&peer.id, now), Some(PERIOD));
    }

    #[test]
    fn clear_forgets_every_peer() {
        let mut b = Backoff::default();
        let (p1, p2) = (addr(), addr());
        let now = Instant::now();
        b.record_failure(&p1, FailureKind::Refused, PERIOD, now);
        b.record_failure(&p2, FailureKind::Unreachable, PERIOD, now);
        b.clear();
        assert!(b.should_dial(&p1, now, None));
        assert!(b.should_dial(&p2, now, None));
    }

    #[test]
    fn a_confirmation_after_the_failure_forgets_it() {
        let mut b = Backoff::default();
        let peer = addr();
        let now = Instant::now();
        b.record_failure(&peer, FailureKind::Refused, PERIOD, now);
        assert!(b.should_dial(&peer, now + PERIOD, Some(now + PERIOD)));
        assert_eq!(b.delay_of(&peer.id, now), None);
    }

    /// A sync that completed before the peer started failing says nothing
    /// about whether it is back: only a confirmation newer than the failure
    /// counts.
    #[test]
    fn a_confirmation_from_before_the_failure_does_not_forget_it() {
        let mut b = Backoff::default();
        let peer = addr();
        let now = Instant::now();
        let contact = now;
        b.record_failure(
            &peer,
            FailureKind::Refused,
            PERIOD,
            now + Duration::from_millis(1),
        );
        assert!(!b.should_dial(&peer, now + PERIOD, Some(contact)));
    }

    #[test]
    fn a_new_address_for_the_peer_forgets_the_failure() {
        let mut b = Backoff::default();
        let peer = addr();
        let now = Instant::now();
        b.record_failure(&peer, FailureKind::Refused, PERIOD, now);
        let moved = peer
            .clone()
            .with_relay_url("https://relay.example.org".parse().expect("relay url"));
        assert!(b.should_dial(&moved, now, None));
    }

    #[test]
    fn only_the_first_of_a_run_of_identical_failures_is_loud() {
        let mut b = Backoff::default();
        let peer = addr();
        let now = Instant::now();
        let unreachable = FailureKind::Unreachable;
        assert_eq!(
            b.record_failure(&peer, unreachable, PERIOD, now),
            Report::New
        );
        assert_eq!(
            b.record_failure(&peer, unreachable, PERIOD, now),
            Report::Repeat
        );
        // A change of kind is news: the peer that was off now refuses us.
        assert_eq!(
            b.record_failure(&peer, FailureKind::Refused, PERIOD, now),
            Report::New
        );
        assert_eq!(
            b.record_failure(&peer, FailureKind::Refused, PERIOD, now),
            Report::Repeat
        );
    }

    #[test]
    fn refusal_sentences_classify_as_refused_wherever_they_sit_in_the_chain() {
        for sentence in REFUSALS {
            let err = anyhow::anyhow!("connection lost").context(sentence);
            assert_eq!(
                FailureKind::classify(&err),
                FailureKind::Refused,
                "{sentence}"
            );
            let wrapped = err.context("catch-up dial");
            assert_eq!(
                FailureKind::classify(&wrapped),
                FailureKind::Refused,
                "{sentence} under outer context"
            );
        }
    }

    #[test]
    fn transport_failures_classify_as_unreachable() {
        for msg in [
            "relay/discovery connect timed out",
            "read sync response",
            "Connecting to ourself is not supported",
            // Containing a refusal sentence is not being one.
            "remote said: peer refused: this device is not paired with it!",
        ] {
            let err = anyhow::anyhow!("{msg}");
            assert_eq!(
                FailureKind::classify(&err),
                FailureKind::Unreachable,
                "{msg}"
            );
        }
    }
}
