//! One round of update checking: when to ask the registry, and what to apply.
//!
//! Pure, with no clock, thread or network: the client's watcher owns those and
//! passes them in, so the policy is tested without sleeping.

use super::{PluginUpdate, UpdateOutcome};

const HOUR_MS: u64 = 60 * 60 * 1000;

/// After a good answer, the next check waits this long.
pub const CHECK_EVERY_MS: u64 = 24 * HOUR_MS;
/// After a failed check, the next one waits this long.
pub const RETRY_AFTER_MS: u64 = HOUR_MS;

/// When the registry is next worth asking. In memory, per process: a restart
/// checks again, which is the point of "when the app starts".
///
/// Times are wall-clock milliseconds (`now`), so a laptop that slept through
/// the wait is simply due when it wakes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UpdateSchedule {
    /// When the last check ended and how long to leave the registry alone after it.
    last: Option<(u64, u64)>,
}

impl UpdateSchedule {
    /// A schedule that is due right away.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether to check at `now`. A clock that went back past the last check
    /// counts as due: the wait cannot be measured, and a check is cheap.
    pub fn due(&self, now: u64) -> bool {
        match self.last {
            None => true,
            Some((at, wait)) => now < at || now - at >= wait,
        }
    }

    /// A check at `now` got an answer: 24 h until the next.
    pub fn ok(&mut self, now: u64) {
        self.last = Some((now, CHECK_EVERY_MS));
    }

    /// A check at `now` failed: try again in 1 h.
    pub fn failed(&mut self, now: u64) {
        self.last = Some((now, RETRY_AFTER_MS));
    }

    /// Forget the last check (the workspace changed): due at once.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

/// What one round did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CycleReport {
    /// What is still waiting for the user.
    pub remaining: Vec<PluginUpdate>,
    /// `(name, version)` of each update that was applied.
    pub updated: Vec<(String, String)>,
    /// `(id, error)` of each update that failed.
    pub failed: Vec<(String, String)>,
}

/// Apply what may be applied without asking.
///
/// With `auto` off nothing is applied. With it on, only an update that asks for
/// no new permission goes through `apply`: one with `new_permissions` is never
/// handed to it, so the switch cannot grant anything. An answer of
/// [`UpdateOutcome::NeedsApproval`] (the downloaded manifest asked for more
/// than the index said) or an error leaves the update in `remaining`.
pub fn update_cycle(
    updates: Vec<PluginUpdate>,
    auto: bool,
    mut apply: impl FnMut(&PluginUpdate) -> Result<UpdateOutcome, String>,
) -> CycleReport {
    let mut report = CycleReport::default();
    for update in updates {
        if !auto || !update.new_permissions.is_empty() {
            report.remaining.push(update);
            continue;
        }
        match apply(&update) {
            Ok(UpdateOutcome::Updated { name, version }) => report.updated.push((name, version)),
            Ok(UpdateOutcome::NeedsApproval { .. }) => report.remaining.push(update),
            Err(e) => {
                report.failed.push((update.id.clone(), e));
                report.remaining.push(update);
            }
        }
    }
    report
}

#[cfg(test)]
#[path = "cycle_tests.rs"]
mod tests;
