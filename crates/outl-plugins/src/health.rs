//! Which plugins have earned a pause on this device, and why.
//!
//! A plugin may only break itself, and it must not be able to do that over and
//! over. Every turn is bracketed here ([`HealthStore::begin_turn`] and
//! [`HealthStore::end_turn`]), and a plugin that keeps being stopped, keeps
//! crashing or keeps hanging is paused until the user resumes it. A paused
//! plugin is not loaded: no bootstrap, no timers, no hooks.
//!
//! What counts, and what does not:
//!
//! - A **stop** is a hard limit (the time budget or the job cap). Three stops
//!   of one kind of turn in a row pause the plugin; a clean turn *of that
//!   kind* starts the count over. A command that works never saves a hook that
//!   keeps failing. A stop that spent most of its time waiting on the network
//!   is the network's fault, not the plugin's: it is reported and not counted
//!   as a stop. It is not free either: each held the one plugin thread for a
//!   whole budget, so [`SPARED_STOPS_TO_PAUSE`] of them in a row pause it too.
//! - A **crash** is an engine panic, a turn that hung past its budget plus the
//!   slack ([`HealthStore::stuck`]), or a turn marker found at startup that
//!   nobody cleared: the app ended inside the plugin. Two crashes of one kind of
//!   turn with no clean turn of that kind in between pause it, which ends a
//!   crash loop. One crash is only a notice at the next launch.
//! - A normal quit must not look like a crash, so [`HealthStore::shutdown`]
//!   clears the markers, and a turn that was running when a mobile app went to
//!   the background is marked suspended ([`HealthStore::suspend`]): the OS
//!   may freeze or kill the process then, and that is no fault of the plugin.
//!
//! State is per device, never in the workspace (a synced folder would carry a
//! hang on one phone to every desktop): `<dir>/<plugin id>.json`, written
//! without an fsync (a killed process keeps the page cache). With no
//! directory the store lives in memory.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::limits::{TurnKind, CRASH_STRIKES_TO_PAUSE, SPARED_STOPS_TO_PAUSE, STRIKES_TO_PAUSE};

/// Why a plugin is paused, and since when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PauseInfo {
    /// The plugin's name when it was known, for the message.
    #[serde(default)]
    pub name: Option<String>,
    /// What happened, as a clause that follows "is paused:".
    pub reason: String,
    /// Unix seconds.
    pub since: i64,
    /// The turn that hung has not ended, so its thread is still spinning:
    /// resuming now would start another one. Only ever true inside the
    /// process that saw the hang, so a restart clears it.
    #[serde(skip)]
    pub needs_restart: bool,
}

impl PauseInfo {
    /// The line a person reads in an app: what happened and what to do. An
    /// app keeps its record in its own data directory, which `outl plugin
    /// resume` does not read, so the line does not offer it.
    pub fn message(&self, id: &str) -> String {
        format!("{} Resume it in Settings, Plugins.", self.what_happened(id))
    }

    /// [`message`](Self::message) for a terminal client, which has no Settings.
    pub fn terminal_message(&self, id: &str) -> String {
        format!(
            "{} Run `outl plugin resume {id}` to run it again.",
            self.what_happened(id)
        )
    }

    fn what_happened(&self, id: &str) -> String {
        let who = match &self.name {
            Some(name) => format!("{name} ({id})"),
            None => id.to_string(),
        };
        let restart = if self.needs_restart {
            " Restart outl first: its last run has not ended."
        } else {
            ""
        };
        format!("{who} is paused: {}.{restart}", self.reason)
    }
}

/// How a turn ended, as far as the plugin's health is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It ran to its end, or threw: the author's bug, not a limit.
    Clean,
    /// A hard limit stopped it. `mostly_net`: most of the turn was spent
    /// inside `ctx.net.fetch`.
    Stopped {
        /// See above.
        mostly_net: bool,
    },
    /// The engine panicked.
    Crashed,
}

/// What a turn's end did to the plugin's record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing to say: the turn was clean.
    Clean,
    /// It was stopped but not counted against the plugin.
    Spared,
    /// Counted: this many in a row.
    Strike {
        /// How many stops (or crashes) are on the record now.
        n: u8,
    },
    /// This one paused the plugin.
    Paused,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct InTurn {
    kind: String,
    suspended: bool,
    /// A waiting caller already called this turn hung; counted once.
    #[serde(default)]
    counted_hung: bool,
    /// The app went to the background while this turn ran. The clock kept
    /// going while the process was frozen, so the turn is neither hung nor
    /// stopped by its own fault.
    #[serde(default)]
    was_suspended: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Health {
    /// Consecutive stops by kind of turn ([`TurnKind::key`]).
    #[serde(default)]
    strikes: BTreeMap<String, u8>,
    /// Consecutive crashes by kind of turn. A plugin that activates cleanly and
    /// dies in its bootstrap on every launch must not be saved by the clean
    /// activation, so only a clean turn of the kind that crashed clears one.
    #[serde(default)]
    crashes: BTreeMap<String, u8>,
    /// Consecutive stops spared for waiting on the network, by kind of turn.
    #[serde(default)]
    spared: BTreeMap<String, u8>,
    #[serde(default)]
    paused: Option<PauseInfo>,
    #[serde(default)]
    in_turn: Option<InTurn>,
}

#[derive(Default)]
struct Inner {
    dir: Option<PathBuf>,
    plugins: HashMap<String, Health>,
    notices: Vec<String>,
    /// The client is a terminal: its lines tell the user to run the CLI, not
    /// to open Settings.
    terminal: bool,
    /// The app is in the background: a turn that starts now may be frozen.
    suspended: bool,
    /// The app is quitting: a turn that starts now leaves no marker, because
    /// nothing will ever clear it.
    closing: bool,
}

/// Every plugin's health on this device. Cloning shares the state, so the
/// plugin thread, the engine seam and the clients' commands see one record.
#[derive(Clone)]
pub struct HealthStore(Arc<Mutex<Inner>>);

impl Default for HealthStore {
    /// A record that lives in memory only.
    fn default() -> Self {
        Self::open(None)
    }
}

impl std::fmt::Debug for HealthStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HealthStore")
    }
}

/// What the engine seam needs to bracket one plugin's turns.
#[derive(Clone)]
pub struct HealthLink {
    /// The shared record.
    pub store: HealthStore,
    /// The plugin's id.
    pub id: String,
    /// The plugin's name, for messages.
    pub name: String,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

impl Inner {
    fn path(&self, id: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(format!("{id}.json")))
    }

    /// The record of `id`, read from disk the first time it is asked for. A
    /// file that does not parse is a healthy plugin: losing a strike count is
    /// better than refusing to run.
    fn health(&mut self, id: &str) -> &mut Health {
        if !self.plugins.contains_key(id) {
            let loaded = self
                .path(id)
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|b| match serde_json::from_slice::<Health>(&b) {
                    Ok(h) => Some(h),
                    Err(e) => {
                        tracing::warn!("plugin health of {id} is unreadable, starting over: {e}");
                        None
                    }
                })
                .unwrap_or_default();
            self.plugins.insert(id.to_string(), loaded);
        }
        self.plugins.get_mut(id).expect("inserted above")
    }

    fn save(&self, id: &str) {
        let (Some(path), Some(health)) = (self.path(id), self.plugins.get(id)) else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match serde_json::to_vec(health) {
            Ok(json) => {
                if let Err(e) = std::fs::write(&path, json) {
                    tracing::warn!("plugin health of {id} was not saved: {e}");
                }
            }
            Err(e) => tracing::warn!("plugin health of {id} was not saved: {e}"),
        }
    }

    fn pause(&mut self, id: &str, reason: &str) {
        let h = self.health(id);
        h.paused = Some(PauseInfo {
            name: None,
            reason: reason.to_string(),
            since: now(),
            needs_restart: false,
        });
        tracing::warn!("plugin {id} paused: {reason}");
    }

    /// One crash of a turn of `kind` (its [`TurnKind::key`]) on the record;
    /// whether that paused the plugin.
    fn crash(&mut self, id: &str, kind: &str, reason: &str) -> Verdict {
        let n = self.health(id).crashes.entry(kind.to_string()).or_insert(0);
        *n = n.saturating_add(1);
        let n = *n;
        if n >= CRASH_STRIKES_TO_PAUSE {
            self.pause(id, reason);
            Verdict::Paused
        } else {
            Verdict::Strike { n }
        }
    }
}

const CRASH_REASON: &str = "it crashed, hung, or was running when outl ended, twice in a row";

impl HealthStore {
    /// A store that keeps `<dir>/<id>.json`, or lives in memory when `dir` is
    /// `None`. Reads nothing yet; the app that owns the device's record calls
    /// [`startup_scan`](Self::startup_scan) once per process.
    pub fn open(dir: Option<PathBuf>) -> Self {
        Self(Arc::new(Mutex::new(Inner {
            dir,
            ..Inner::default()
        })))
    }

    /// [`open`](Self::open) for the TUI and the CLI: the lines it writes tell
    /// the user to run `outl plugin resume`, not to open Settings.
    pub fn open_terminal(dir: Option<PathBuf>) -> Self {
        let store = Self::open(dir);
        store.inner().terminal = true;
        store
    }

    /// How a person resumes a paused plugin, in this client's words.
    pub fn resume_hint(&self, id: &str) -> String {
        if self.inner().terminal {
            format!("Run `outl plugin resume {id}` to run it again.")
        } else {
            "Resume it in Settings, Plugins.".to_string()
        }
    }

    /// The line to show for a pause, in this client's words.
    pub fn paused_line(&self, id: &str, pause: &PauseInfo) -> String {
        if self.inner().terminal {
            pause.terminal_message(id)
        } else {
            pause.message(id)
        }
    }

    // A poisoned lock only means a holder panicked while editing plain data.
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Settle what the last process left behind: a turn marker nobody cleared
    /// is a crash (unless it was suspended, which is the OS's doing). Call it
    /// once, before the first plugin loads.
    pub fn startup_scan(&self) {
        let mut inner = self.inner();
        let Some(dir) = inner.dir.clone() else {
            return;
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        let ids: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".json").map(str::to_string)
            })
            .collect();
        for id in ids {
            let Some(marker) = inner.health(&id).in_turn.take() else {
                continue;
            };
            // A hang a caller already counted was told to the user, and the
            // restart it asked for is what ended the process: not a second
            // crash.
            if !marker.suspended && !marker.counted_hung {
                let verdict = inner.crash(&id, &marker.kind, CRASH_REASON);
                let notice = if verdict == Verdict::Paused {
                    let hint = if inner.terminal {
                        format!("Run `outl plugin resume {id}` to run it again.")
                    } else {
                        "Resume it in Settings, Plugins.".to_string()
                    };
                    format!(
                        "{id} was running when outl ended, twice in a row, so it is paused. \
                         {hint}"
                    )
                } else {
                    format!(
                        "{id} was running when outl last ended. If that happens again it \
                         will be paused."
                    )
                };
                inner.notices.push(notice);
            }
            inner.save(&id);
        }
    }

    /// The notices the startup scan left for the user, once.
    pub fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut self.inner().notices)
    }

    /// A turn of `kind` of plugin `id` starts. Writes the marker a dead process
    /// would leave behind.
    pub fn begin_turn(&self, id: &str, kind: TurnKind) {
        let mut inner = self.inner();
        if inner.closing {
            return;
        }
        let suspended = inner.suspended;
        inner.health(id).in_turn = Some(InTurn {
            kind: kind.key().to_string(),
            suspended,
            was_suspended: suspended,
            ..InTurn::default()
        });
        inner.save(id);
    }

    /// The turn is over, however it ended. Clears the marker and settles the
    /// record.
    pub fn end_turn(&self, id: &str, kind: TurnKind, outcome: Outcome) -> Verdict {
        let mut inner = self.inner();
        let h = inner.health(id);
        let frozen = h.in_turn.take().is_some_and(|t| t.was_suspended);
        // The thread is free again, so a hang that ended can be resumed.
        if let Some(p) = &mut h.paused {
            p.needs_restart = false;
        }
        let verdict = match outcome {
            Outcome::Clean => {
                h.strikes.remove(kind.key());
                h.crashes.remove(kind.key());
                h.spared.remove(kind.key());
                Verdict::Clean
            }
            // The process was frozen under it: the clock ran, the plugin did not.
            Outcome::Stopped { .. } if frozen => Verdict::Spared,
            Outcome::Stopped { mostly_net: true } => {
                let n = h.spared.entry(kind.key().to_string()).or_insert(0);
                *n = n.saturating_add(1);
                if *n >= SPARED_STOPS_TO_PAUSE {
                    inner.pause(
                        id,
                        &format!(
                            "its {} ran out of time {SPARED_STOPS_TO_PAUSE} times in a row, \
                             waiting on the network each time",
                            kind.label()
                        ),
                    );
                    Verdict::Paused
                } else {
                    Verdict::Spared
                }
            }
            Outcome::Stopped { mostly_net: false } => {
                let n = h.strikes.entry(kind.key().to_string()).or_insert(0);
                *n = n.saturating_add(1);
                let n = *n;
                if n >= STRIKES_TO_PAUSE {
                    inner.pause(
                        id,
                        &format!(
                            "its {} was stopped {STRIKES_TO_PAUSE} times in a row for running \
                             past its limits",
                            kind.label()
                        ),
                    );
                    Verdict::Paused
                } else {
                    Verdict::Strike { n }
                }
            }
            Outcome::Crashed => inner.crash(id, kind.key(), CRASH_REASON),
        };
        inner.save(id);
        verdict
    }

    /// A caller waited on a turn that is past its budget plus the slack: it is
    /// hung. Counts one crash for each turn in flight, once. A second hang
    /// pauses the plugin, and the pause cannot be lifted until the process
    /// restarts or the turn ends, because its thread is still spinning.
    pub fn stuck(&self) {
        let mut inner = self.inner();
        let hung: Vec<(String, String)> = inner
            .plugins
            .iter()
            .filter_map(|(id, h)| {
                let t = h.in_turn.as_ref()?;
                (!t.suspended && !t.counted_hung && !t.was_suspended)
                    .then(|| (id.clone(), t.kind.clone()))
            })
            .collect();
        for (id, kind) in hung {
            if let Some(t) = inner.health(&id).in_turn.as_mut() {
                t.counted_hung = true;
            }
            if inner.crash(&id, &kind, CRASH_REASON) == Verdict::Paused {
                if let Some(p) = &mut inner.health(&id).paused {
                    p.needs_restart = true;
                }
            }
            inner.save(&id);
        }
    }

    /// The app goes to the background: a turn running now may be frozen or
    /// killed by the OS, which is not the plugin's fault.
    pub fn suspend(&self) {
        self.mark_suspended(true);
    }

    /// The app is back in the foreground: a turn still running counts again.
    pub fn unsuspend(&self) {
        self.mark_suspended(false);
    }

    fn mark_suspended(&self, suspended: bool) {
        let mut inner = self.inner();
        inner.suspended = suspended;
        let ids: Vec<String> = inner.plugins.keys().cloned().collect();
        for id in ids {
            if let Some(t) = inner.health(&id).in_turn.as_mut() {
                t.suspended = suspended;
                t.was_suspended |= suspended;
                inner.save(&id);
            }
        }
    }

    /// The app is quitting on purpose: whatever is running ends with it, and
    /// that is not a crash. Clears every marker.
    pub fn shutdown(&self) {
        let mut inner = self.inner();
        inner.closing = true;
        let ids: Vec<String> = inner.plugins.keys().cloned().collect();
        for id in ids {
            if inner.health(&id).in_turn.take().is_some() {
                inner.save(&id);
            }
        }
    }

    /// Why `id` is paused, if it is.
    pub fn is_paused(&self, id: &str) -> Option<PauseInfo> {
        self.inner().health(id).paused.clone()
    }

    /// Remember the plugin's name for the messages that name it.
    pub fn name_paused(&self, id: &str, name: &str) {
        let mut inner = self.inner();
        if let Some(p) = &mut inner.health(id).paused {
            if p.name.is_none() {
                p.name = Some(name.to_string());
                inner.save(id);
            }
        }
    }

    /// Lift the pause and start the count over. Refused while the turn that
    /// hung is still running.
    pub fn resume(&self, id: &str) -> Result<(), String> {
        let mut inner = self.inner();
        let h = inner.health(id);
        if h.paused.as_ref().is_some_and(|p| p.needs_restart) {
            return Err(format!(
                "{id} is still inside a run that has not ended. Restart outl, then resume it."
            ));
        }
        h.paused = None;
        h.strikes.clear();
        h.crashes.clear();
        h.spared.clear();
        inner.save(id);
        Ok(())
    }

    /// Put a pause back that [`resume`](Self::resume) lifted before the plugin
    /// could be loaded again: the user still has to be able to resume it.
    pub fn restore_pause(&self, id: &str, pause: PauseInfo) {
        let mut inner = self.inner();
        inner.health(id).paused = Some(pause);
        inner.save(id);
    }

    /// Drop everything this device remembers about `id`: its strikes, its
    /// pause, its marker. A plugin that was installed again, or replaced by
    /// another version, is a fresh start, not the old one's record.
    pub fn forget(&self, id: &str) {
        let mut inner = self.inner();
        inner.plugins.insert(id.to_string(), Health::default());
        if let Some(path) = inner.path(id) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
#[path = "health_tests.rs"]
mod tests;
