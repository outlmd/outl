//! The rejected-write ledger behind `ctx.writes` (plugin API 1.2).
//!
//! The JS of a turn runs with no workspace lock, so the host skips a write
//! whose target the user changed meanwhile, and the plugin has already saved
//! state saying the write landed. Only the host knows which writes did not, so
//! it keeps them here: one entry per write that did not land, in
//! `.outl/plugins/<id>/writes.json`, separate from `storage.json` (it needs no
//! `storage:local`). The plugin reads them with `ctx.writes.rejected()`, and
//! forgets the ones it handled with `ctx.writes.ack(upToSeq)`.
//!
//! What the ledger promises:
//!
//! - **Opt in, per turn.** A turn records only when its plugin called a
//!   `ctx.writes` method in that same turn. A plugin that never does gets no
//!   file and behaves exactly as before.
//! - **Recorded:** `stale`, `denied`, `failed` (the action returned an error,
//!   or the intent did not parse) and `abandoned` (every intent of an abandoned
//!   turn, because [`PluginHost::abandon_turn`] discards them all).
//! - **Not recorded:** a turn that throws (all its writes are dropped, and it
//!   acks nothing), and a whole-batch flush failure, which stays a line in
//!   `PluginRun::errors`.
//! - **At apply, in this order:** the ops, the ledger append **without** the
//!   ack, `storage.json`, then the ack. A crash in between redelivers an
//!   entry; it never loses one.
//! - **`seq` only grows.** The file keeps `next_seq`, so an emptied ledger
//!   does not restart at 1 and let an old ack drop a new entry. A file that
//!   is corrupt is moved aside to `writes.json.bad`, logged and treated as
//!   empty, with `next_seq` set past any sequence number an earlier file could
//!   have reached. One that fails to read (a transient I/O error) is never
//!   written over: new entries wait in memory until it reads again.
//! - **Bounded.** At most [`MAX_ENTRIES`] per plugin; past it the oldest are
//!   dropped and one `overflow` entry takes their place. Every string a plugin
//!   supplied is clipped.
//!
//! A plugin is untrusted: bad tags, a `NaN` ack, a negative or absurd one, or
//! thousands of calls only ever cost that plugin its own reports.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::model::{clip, HostIntent, MalformedWrite, MoveTarget, PropTarget};
use crate::model::{TurnOutput, MAX_LEDGER_ENTRIES, MAX_LEDGER_FIELD_CHARS};

use super::applied::kind;
use super::stale::Step;
use super::PluginHost;

/// Most entries one plugin's ledger holds.
pub(super) const MAX_ENTRIES: usize = MAX_LEDGER_ENTRIES;

/// The `kind` of an entry that stands for no single write: an `overflow` entry,
/// or a malformed intent whose `op` is none of the ten write kinds.
const UNKNOWN_KIND: &str = "unknown";

/// Why a write did not land.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Reason {
    /// The user changed the target while the plugin ran.
    Stale,
    /// The approved permissions did not cover it.
    Denied,
    /// The action returned an error, or the intent was malformed.
    Failed,
    /// The turn was abandoned (its workspace went away); every intent is dropped.
    Abandoned,
    /// Older entries were dropped to keep the ledger bounded.
    Overflow,
}

/// What happened to one intent that did not land.
#[derive(Debug, Clone)]
pub(super) struct Rejection {
    reason: Reason,
    message: String,
}

impl Rejection {
    pub(super) fn new(reason: Reason, message: impl Into<String>) -> Self {
        Self {
            reason,
            message: message.into(),
        }
    }

    /// Why a step's intents did not land: its limit, or the run was given up.
    pub(super) fn abandoned(step: &Step) -> Self {
        let given_up = "the run was abandoned before its writes were applied";
        Self::new(
            Reason::Abandoned,
            step.abandoned.as_deref().unwrap_or(given_up),
        )
    }
}

/// One write that did not land, as the plugin reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct RejectedWrite {
    seq: u64,
    #[serde(default)]
    tag: Option<String>,
    kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    block: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    reason: Reason,
    message: String,
}

/// What an intent addresses, in the ledger's words.
#[derive(Default)]
struct Target {
    block: Option<String>,
    page: Option<String>,
    key: Option<String>,
}

impl Target {
    fn block(id: &str) -> Self {
        Self {
            block: Some(id.to_string()),
            ..Self::default()
        }
    }

    fn page(slug: &str) -> Self {
        Self {
            page: Some(slug.to_string()),
            ..Self::default()
        }
    }
}

fn target_of(intent: &HostIntent) -> Target {
    match intent {
        HostIntent::EditText { node, .. }
        | HostIntent::Move { node, .. }
        | HostIntent::ToggleTodo { node }
        | HostIntent::Delete { node } => Target::block(node),
        HostIntent::CreateUnder { parent, .. } => Target::block(parent),
        HostIntent::CreateAfter { after, .. } => Target::block(after),
        HostIntent::InstantiateTemplate { under, .. } => Target::block(under),
        HostIntent::EnsurePage { slug } => Target::page(slug),
        HostIntent::AppendTree { target, .. } => match target {
            MoveTarget::ToParent { to_parent } => Target::block(to_parent),
            MoveTarget::ToPage { to_page } => Target::page(to_page),
        },
        HostIntent::SetProp { target, key, .. } => {
            let mut t = match target {
                PropTarget::Block { block } => Target::block(block),
                PropTarget::Page { page } => Target::page(page),
            };
            t.key = Some(key.clone());
            t
        }
    }
}

impl RejectedWrite {
    /// A draft: `seq` is the ledger's to assign.
    fn draft(tag: Option<String>, kind: &str, target: Target, rej: Rejection) -> Self {
        let field = |s: String| clip(&s, MAX_LEDGER_FIELD_CHARS);
        Self {
            seq: 0,
            tag: tag.map(field),
            kind: kind.to_string(),
            block: target.block.map(field),
            page: target.page.map(field),
            key: target.key.map(field),
            reason: rej.reason,
            message: clip(&rej.message, MAX_LEDGER_FIELD_CHARS * 2),
        }
    }

    fn of_intent(tag: Option<String>, intent: &HostIntent, rej: Rejection) -> Self {
        Self::draft(tag, kind(intent), target_of(intent), rej)
    }

    fn of_malformed(m: &MalformedWrite) -> Self {
        let known = m.op.as_deref().and_then(known_kind).unwrap_or(UNKNOWN_KIND);
        let target = Target {
            block: m.block.clone(),
            page: m.page.clone(),
            key: m.key.clone(),
        };
        Self::draft(
            m.tag.clone(),
            known,
            target,
            Rejection::new(Reason::Failed, format!("malformed intent: {}", m.message)),
        )
    }
}

/// The wire name of a write kind, when `op` is one of the ten.
fn known_kind(op: &str) -> Option<&'static str> {
    [
        "edit-text",
        "create-under",
        "create-after",
        "move",
        "toggle-todo",
        "delete",
        "ensure-page",
        "instantiate-template",
        "append-tree",
        "set-prop",
    ]
    .into_iter()
    .find(|k| *k == op)
}

/// What a step of a turn did with `ctx.writes`, taken from its [`TurnOutput`].
#[derive(Default)]
pub(super) struct StepWrites {
    /// The plugin called a `ctx.writes` method this turn.
    used: bool,
    /// The tag of each intent, parallel to the step's intents.
    tags: Vec<Option<String>>,
    malformed: Vec<MalformedWrite>,
    /// What the plugin asked to forget, clamped to `visible` at apply.
    ack: Option<u64>,
    /// The highest `seq` the plugin could see when the step ran.
    visible: u64,
}

impl StepWrites {
    /// The step's writes were dropped and already reported; only its ack stays.
    pub(super) fn written_off(&mut self) {
        self.tags.clear();
        self.malformed.clear();
    }

    pub(super) fn from_turn(turn: &mut TurnOutput, visible: u64) -> Self {
        Self {
            used: turn.writes_used,
            tags: std::mem::take(&mut turn.tags),
            malformed: std::mem::take(&mut turn.malformed),
            ack: turn.ack,
            visible,
        }
    }
}

/// Every entry the steps' writes earned, in intent order, with the plugin that
/// owns it. `rows` has one [`Rejection`] slot per intent of each step; `None`
/// means the turn was abandoned and every intent counts as abandoned. Steps
/// whose plugin did not use `ctx.writes` earn nothing.
pub(super) fn drafts(
    steps: &[Step],
    rows: Option<&[Vec<Option<Rejection>>]>,
) -> Vec<(String, RejectedWrite)> {
    let mut out = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let w = &step.writes;
        if !w.used {
            continue;
        }
        let id = &step.plugin_id;
        let start = out.len();
        let mut late = w.malformed.iter().peekable();
        for (j, intent) in step.intents.iter().enumerate() {
            while let Some(m) = late.next_if(|m| m.before <= j) {
                out.push((id.clone(), RejectedWrite::of_malformed(m)));
            }
            let rejection = match rows {
                None => Some(Rejection::abandoned(step)),
                Some(rows) => rows.get(i).and_then(|r| r.get(j)).cloned().flatten(),
            };
            if let Some(rej) = rejection {
                let tag = w.tags.get(j).cloned().flatten();
                out.push((id.clone(), RejectedWrite::of_intent(tag, intent, rej)));
                keep_newest(&mut out, start);
            }
        }
        for m in late {
            out.push((id.clone(), RejectedWrite::of_malformed(m)));
        }
    }
    out
}

/// Only the newest [`MAX_ENTRIES`] of a step's entries can outlive the ledger's
/// cap, so a step that rejects millions of intents must not hold millions of
/// drafts first. One more than the cap stays, so the ledger still sees it
/// overflow and files its `overflow` entry.
fn keep_newest(out: &mut Vec<(String, RejectedWrite)>, start: usize) {
    if out.len() - start > MAX_ENTRIES * 2 {
        let cut = out.len() - (MAX_ENTRIES + 1);
        out.drain(start..cut);
    }
}

/// What the file holds.
#[derive(Serialize, Deserialize)]
struct LedgerFile {
    next_seq: u64,
    entries: Vec<RejectedWrite>,
}

/// One plugin's ledger.
pub(super) struct Ledger {
    next_seq: u64,
    entries: Vec<RejectedWrite>,
    /// Changed since it was last written.
    dirty: bool,
    /// `entries` as the JSON array `ctx.writes.rejected()` parses; shared with
    /// the engine so a sweep of many ops does not copy a big ledger each time.
    json: Option<Rc<str>>,
    /// The file is there and could not be read (a transient I/O error, not a
    /// corrupt one). It may hold entries, so it is never written over: new
    /// entries wait in `held` until a read works.
    blocked: bool,
    held: Vec<RejectedWrite>,
}

impl Ledger {
    fn empty() -> Self {
        Self {
            next_seq: 1,
            entries: Vec::new(),
            dirty: false,
            json: None,
            blocked: false,
            held: Vec::new(),
        }
    }

    fn blocked() -> Self {
        Self {
            blocked: true,
            ..Self::empty()
        }
    }

    /// A file that exists and cannot be read. Empty, but `next_seq` starts at
    /// the clock in milliseconds: no earlier file got there, so an ack the
    /// plugin remembered from before cannot reach an entry written now.
    fn unreadable() -> Self {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.as_millis() as u64);
        Self {
            next_seq: ms.max(1),
            dirty: true,
            ..Self::empty()
        }
    }

    fn from_file(file: LedgerFile) -> Self {
        let mut entries = file.entries;
        entries.sort_by_key(|e| e.seq);
        let after_last = entries.last().map_or(1, |e| e.seq.saturating_add(1));
        let mut ledger = Self {
            next_seq: file.next_seq.max(after_last).max(1),
            entries,
            ..Self::empty()
        };
        ledger.enforce_cap();
        ledger
    }

    /// Read the file at `path`. A missing file is a new ledger. Content that
    /// does not parse is moved aside to `writes.json.bad` and starts a new
    /// one. A read that fails is logged and blocks the ledger, so the file is
    /// left as it is. Never a panic.
    fn load(path: Option<&Path>) -> Self {
        let Some(path) = path else {
            return Self::empty();
        };
        match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<LedgerFile>(&bytes) {
                Ok(file) => Self::from_file(file),
                Err(e) => {
                    tracing::warn!(path = %path.display(), "plugin writes ledger corrupt: {e}");
                    let _ = std::fs::rename(path, path.with_extension("json.bad"));
                    Self::unreadable()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::empty(),
            Err(e) => {
                tracing::warn!(path = %path.display(), "plugin writes ledger unreadable: {e}");
                Self::blocked()
            }
        }
    }

    /// The highest `seq` handed out so far.
    pub(super) fn visible(&self) -> u64 {
        self.next_seq - 1
    }

    /// The entries as a JSON array.
    pub(super) fn json(&mut self) -> Rc<str> {
        let entries = &self.entries;
        Rc::clone(self.json.get_or_insert_with(|| {
            serde_json::to_string(entries)
                .unwrap_or_else(|_| "[]".into())
                .into()
        }))
    }

    fn append(&mut self, drafts: Vec<RejectedWrite>) {
        if drafts.is_empty() {
            return;
        }
        if self.blocked {
            self.held.extend(drafts);
            let extra = self.held.len().saturating_sub(MAX_ENTRIES);
            self.held.drain(..extra);
            return;
        }
        for mut entry in drafts {
            entry.seq = self.next_seq;
            self.next_seq = self.next_seq.saturating_add(1);
            self.entries.push(entry);
            // A turn that rejects without end must not grow without bound
            // before the cap is looked at.
            if self.entries.len() > MAX_ENTRIES * 2 {
                self.enforce_cap();
            }
        }
        self.enforce_cap();
        self.touch();
    }

    /// Keep at most [`MAX_ENTRIES`], the newest, with exactly one `overflow`
    /// entry standing for every one that was dropped. It carries the highest
    /// dropped `seq`, so it keeps its place in the order and an ack of that
    /// `seq` clears it.
    fn enforce_cap(&mut self) {
        if self.entries.len() <= MAX_ENTRIES {
            return;
        }
        let dropped = self.entries.len() - MAX_ENTRIES + 1;
        let seq = self.entries[dropped - 1].seq;
        self.entries.drain(..dropped);
        self.entries.insert(
            0,
            RejectedWrite {
                seq,
                tag: None,
                kind: UNKNOWN_KIND.to_string(),
                block: None,
                page: None,
                key: None,
                reason: Reason::Overflow,
                message: "older rejected writes were dropped to keep the ledger bounded; \
                          treat every write of an earlier run as rejected"
                    .to_string(),
            },
        );
        self.touch();
    }

    /// Forget every entry up to `up_to`. The caller clamps it to what the
    /// plugin's turn could see.
    fn ack(&mut self, up_to: u64) {
        let before = self.entries.len();
        self.entries.retain(|e| e.seq > up_to);
        if self.entries.len() != before {
            self.touch();
        }
    }

    fn touch(&mut self) {
        self.dirty = true;
        self.json = None;
    }

    /// Write the file if it changed: to a temp file first, so a crash leaves
    /// the old one whole. A failed write keeps the ledger dirty for the next
    /// turn; the entries are still served from memory.
    fn save(&mut self, path: Option<&Path>) {
        if !self.dirty || self.blocked {
            return;
        }
        let Some(path) = path else {
            self.dirty = false;
            return;
        };
        let file = LedgerFile {
            next_seq: self.next_seq,
            entries: std::mem::take(&mut self.entries),
        };
        let written = write_atomic(path, &file);
        self.entries = file.entries;
        match written {
            Ok(()) => self.dirty = false,
            Err(e) => tracing::warn!(path = %path.display(), "plugin writes ledger not saved: {e}"),
        }
    }
}

fn write_atomic(path: &Path, file: &LedgerFile) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec(file).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    // Synced before the rename, or a crash could leave the new name on empty data.
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)
}

impl PluginHost {
    fn ledger_path(&self, id: &str) -> Option<PathBuf> {
        self.storage_dir
            .as_ref()
            .map(|d| d.join(id).join("writes.json"))
    }

    /// The plugin's ledger, read from disk the first time it is asked for,
    /// and again for as long as the file could not be read.
    fn ledger_mut(&mut self, id: &str) -> &mut Ledger {
        if self.ledgers.get(id).is_none_or(|l| l.blocked) {
            let path = self.ledger_path(id);
            let mut ledger = Ledger::load(path.as_deref());
            if let Some(old) = self.ledgers.remove(id) {
                if ledger.blocked {
                    ledger.held = old.held;
                } else {
                    ledger.append(old.held);
                    ledger.save(path.as_deref());
                }
            }
            self.ledgers.insert(id.to_string(), ledger);
        }
        self.ledgers
            .entry(id.to_string())
            .or_insert_with(Ledger::empty)
    }

    /// Write a ledger whose last save failed. A ledger not yet read has nothing to write.
    pub(super) fn ledger_flush(&mut self, id: &str) {
        let path = self.ledger_path(id);
        if let Some(ledger) = self.ledgers.get_mut(id) {
            ledger.save(path.as_deref());
        }
    }

    /// What `ctx.writes.rejected()` returns for the plugin's next turn.
    pub(super) fn rejected_json(&mut self, id: &str) -> Rc<str> {
        self.ledger_mut(id).json()
    }

    /// The highest `seq` the plugin can see now.
    pub(super) fn ledger_visible(&self, id: &str) -> u64 {
        self.ledgers.get(id).map_or(0, Ledger::visible)
    }

    /// Append the entries of a turn, without any ack, and write the files.
    pub(super) fn ledger_append(&mut self, drafts: Vec<(String, RejectedWrite)>) {
        let mut by_plugin: HashMap<String, Vec<RejectedWrite>> = HashMap::new();
        for (id, entry) in drafts {
            by_plugin.entry(id).or_default().push(entry);
        }
        for (id, entries) in by_plugin {
            let path = self.ledger_path(&id);
            let ledger = self.ledger_mut(&id);
            ledger.append(entries);
            ledger.save(path.as_deref());
        }
    }

    /// Commit the acks of a turn's steps. Each is clamped to what its own step
    /// could see, so a step never drops what another step of the turn appended;
    /// the largest of a plugin's steps wins.
    pub(super) fn ledger_ack(&mut self, steps: &[Step]) {
        let mut acks: HashMap<&str, u64> = HashMap::new();
        for step in steps {
            let w = &step.writes;
            let Some(ack) = w.ack.filter(|_| w.used) else {
                continue;
            };
            let slot = acks.entry(step.plugin_id.as_str()).or_insert(0);
            *slot = (*slot).max(ack.min(w.visible));
        }
        for (id, up_to) in acks {
            let path = self.ledger_path(id);
            let ledger = self.ledger_mut(id);
            ledger.ack(up_to);
            ledger.save(path.as_deref());
        }
    }
}

#[cfg(test)]
mod tests;
