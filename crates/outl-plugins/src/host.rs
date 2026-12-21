//! `PluginHost` — loads plugins and drives them on behalf of a client.
//!
//! The host is the only thing that holds both a [`PluginEngine`] and (briefly,
//! per call) `&mut Workspace`. It:
//!
//! - loads a plugin (manifest + bundle), intersecting capabilities with the
//!   client and freezing the approved [`PermissionSet`];
//! - lists the commands a plugin contributes (for a palette / slash menu);
//! - runs a command, applying the emitted intents through `outl-actions`;
//! - dispatches applied ops to `onOp` hooks via [`PluginHost::sync_hooks`].
//!
//! Anti-loop: the host tracks how far into the op log it has dispatched
//! (`last_seen`), and which ops in that stretch are the plugins' own
//! (`own_ops`). The sweep skips the latter, so they never re-trigger hooks —
//! no plugin → op → plugin cycle.
//!
//! A turn never holds the workspace while the JS runs: it is a snapshot, the
//! run, then an apply (see `turn`). `run_command` and friends below are those
//! three back to back for the clients that can hold the workspace throughout.
//!
//! # Where the rest of it lives
//!
//! This file keeps the plugin's *lifetime* — load it, hand it what it needs for
//! a turn, run the turn, persist what it changed. Five jobs with their own
//! rules moved out to siblings:
//!
//! - `project` — `&Workspace` → the read-only shapes the JS side sees.
//! - `intents` — the only place the host mutates a workspace, permission-gated.
//! - `contributions` — `manifest.contributes` → client chrome, capability-gated.
//! - `turn` — the snapshot → run → apply split of one turn, and the own-op log.
//! - `stale` — which intents of a turn no longer match what the plugin saw.
//! - `sync` — the `sync-transport` trust boundary (non-negotiable 7).

mod applied;
mod contributions;
mod intents;
mod ledger;
mod project;
pub(crate) mod props;
mod stale;
mod sync;
mod turn;
mod views;

#[cfg(all(test, feature = "js"))]
mod health_tests;
#[cfg(all(test, feature = "js"))]
mod ledger_ack_tests;
#[cfg(all(test, feature = "js"))]
mod ledger_hardening_tests;
#[cfg(all(test, feature = "js"))]
mod ledger_tests;
#[cfg(all(test, feature = "js"))]
mod limits_tests;
#[cfg(all(test, feature = "js"))]
mod project_tests;
#[cfg(all(test, feature = "js"))]
mod turn_durability_tests;
#[cfg(all(test, feature = "js"))]
mod turn_sweep_tests;
#[cfg(all(test, feature = "js"))]
mod turn_tests;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde_json::Value;

use outl_core::hlc::{Hlc, HlcGenerator};
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use crate::capability::{self, Capability, CapabilityMatch, ClientCapabilities};
use crate::error::{PluginError, Result};
use crate::limits::TurnKind;
use crate::manifest::PluginManifest;
use crate::model::TransformResult;
use crate::permission::{Permission, PermissionSet};
use crate::runtime::{EngineError, PluginEngine};
use crate::secrets::{plugin_service, KeyringStore, SecretStore};

#[cfg(test)]
use self::project::build_read_model;

pub use self::contributions::{CommandEntry, PluginBinding, ToolbarButtonEntry, TransformerEntry};
pub use self::turn::{HookSweep, PageViewSnapshot, PendingTurn, TurnSnapshot};
pub use self::views::{BridgeOutcome, PageViewEntry, ReadLaterVerdict, MAX_BRIDGE_ARGS_BYTES};

/// One loaded, activated plugin.
/// What an engine needs wired before it runs a turn of plugin JS.
///
/// Carried as one value so the two halves cannot be wired separately — four
/// of six entry points once wired only the keychain, and `ctx.storage` throws
/// when it was never set up. See [`PluginHost::prepare_turn`].
struct TurnInputs {
    storage_enabled: bool,
    kv: serde_json::Map<String, Value>,
    secrets_enabled: bool,
    service: String,
    store: Option<Rc<dyn SecretStore>>,
    /// The workspace root when the plugin holds `read-page`, for `ctx.assets`.
    assets_root: Option<std::path::PathBuf>,
}

struct LoadedPlugin {
    manifest: PluginManifest,
    caps: CapabilityMatch,
    perms: PermissionSet,
    config: Value,
    engine: Box<dyn PluginEngine>,
}

impl LoadedPlugin {
    fn has(&self, cap: Capability) -> bool {
        self.caps.granted.contains(&cap)
    }
}

/// The result of running a command or a hook sweep.
#[derive(Debug, Clone, Default)]
pub struct PluginRun {
    /// Number of intents successfully applied.
    pub applied: usize,
    /// `console.log` / `ctx.log` lines.
    pub logs: Vec<String>,
    /// `ctx.ui.notify` messages.
    pub notifications: Vec<String>,
    /// `ctx.ui.render` payloads (author-written HTML/JS) — only populated for
    /// plugins granted the `ui-render` capability on this client.
    pub views: Vec<String>,
    /// Non-fatal errors (denied permission, bad node id, action failure, an
    /// intent skipped because the user changed its target during the run).
    pub errors: Vec<String>,
    /// Live pages whose content this run changed, without repeats: the page of
    /// every block that was moved or deleted (before) and the page of every op
    /// the plugin wrote (after, which covers created pages and move
    /// destinations). A client re-projects only these.
    pub touched_pages: Vec<NodeId>,
}

/// Loads plugins and runs them against a client's workspace.
pub struct PluginHost {
    client_caps: ClientCapabilities,
    plugins: Vec<LoadedPlugin>,
    last_seen: usize,
    last_pushed: usize,
    /// Timestamps of ops the plugins themselves wrote that the `onOp` sweep
    /// has not walked past yet. The sweep skips them (no plugin -> op ->
    /// plugin cycle) and forgets them as it passes. A set, not a cursor: the
    /// user's ops can land in the log between a plugin's snapshot and its
    /// apply, and moving `last_seen` over the plugin's ops would swallow them.
    own_ops: HashSet<Hlc>,
    /// `<root>/.outl/plugins` — where each plugin's `storage.json` lives. When
    /// unset (tests), `ctx.storage` stays in-memory and is not persisted.
    storage_dir: Option<std::path::PathBuf>,
    /// Backing keychain for `ctx.secrets`. Defaults to the OS keychain
    /// ([`KeyringStore`]); tests swap in an in-memory store via
    /// [`PluginHost::set_secret_store`].
    secret_store: Rc<dyn SecretStore>,
    /// The workspace root, for `ctx.assets.readText`. Unset in tests that do
    /// not touch assets; then the read throws.
    workspace_root: Option<std::path::PathBuf>,
    /// Built lazily by `due_timers`; reset when a plugin loads.
    schedule: Option<crate::schedule::TimerSchedule>,
    /// Each plugin's `ctx.writes` ledger, read from `writes.json` the first
    /// time the plugin runs a turn (see `ledger`).
    ledgers: HashMap<String, ledger::Ledger>,
    /// Time budgets a test replaced, handed to every engine the host builds.
    turn_budgets: Vec<(TurnKind, std::time::Duration)>,
    /// Where every plugin turn is published, for a client that waits on the
    /// thread the host runs on.
    turn_watch: Option<crate::watch::TurnWatch>,
    /// What this device remembers about each plugin's stops and crashes. Unset
    /// when the client keeps no record: nothing is ever paused then.
    health: Option<crate::health::HealthStore>,
}

impl PluginHost {
    /// Create a host for a client that implements `client_caps`.
    pub fn new(client_caps: ClientCapabilities) -> Self {
        Self {
            client_caps,
            plugins: Vec::new(),
            last_seen: 0,
            last_pushed: 0,
            own_ops: HashSet::new(),
            storage_dir: None,
            secret_store: Rc::new(KeyringStore::new()),
            workspace_root: None,
            schedule: None,
            ledgers: HashMap::new(),
            turn_budgets: Vec::new(),
            turn_watch: None,
            health: None,
        }
    }

    /// Keep this device's record of how each plugin behaves: every turn of a
    /// plugin loaded from now on is bracketed in it, a plugin that keeps being
    /// stopped is paused, and a paused plugin does not load. Call it before
    /// loading.
    pub fn set_health(&mut self, health: crate::health::HealthStore) {
        self.health = Some(health);
    }

    /// Why `plugin_id` is paused on this device, as the line to show, or
    /// `None` when it is not (or the client keeps no record).
    pub fn paused(&self, plugin_id: &str) -> Option<String> {
        let health = self.health.as_ref()?;
        health
            .is_paused(plugin_id)
            .map(|p| health.paused_line(plugin_id, &p))
    }

    /// [`paused`](Self::paused) for a manifest just read: the line names the
    /// plugin, and the record keeps the name for later lines.
    pub(crate) fn paused_manifest(&self, manifest: &PluginManifest) -> Option<String> {
        self.health
            .as_ref()?
            .name_paused(&manifest.id, &manifest.name);
        self.paused(&manifest.id)
    }

    /// Replace the time budget of turns of `kind`, for the plugins already
    /// loaded and the ones loaded later. A test hook: a test that wants to see
    /// a turn run out of time should not wait 30 s for it.
    pub fn set_turn_budget(&mut self, kind: TurnKind, budget: std::time::Duration) {
        self.turn_budgets.push((kind, budget));
        for p in &mut self.plugins {
            p.engine.set_turn_budget(kind, budget);
        }
    }

    /// Publish the turns of every plugin loaded from now on to `watch`. Call it
    /// before loading: a plugin already loaded keeps running unwatched.
    pub fn set_turn_watch(&mut self, watch: crate::watch::TurnWatch) {
        self.turn_watch = Some(watch);
    }

    /// What the user reads when plugin `idx`'s engine failed with `e`. A limit
    /// or a crash names the plugin and what happens next; any other engine
    /// error keeps its own text.
    fn engine_error(&self, idx: usize, e: &EngineError) -> PluginError {
        PluginError::Engine(self.engine_line(idx, e))
    }

    fn engine_line(&self, idx: usize, e: &EngineError) -> String {
        let m = &self.plugins[idx].manifest;
        match e {
            EngineError::Limit(hit) => hit.message(&m.id, &m.name),
            EngineError::Crashed(why) => crash_line(&m.id, &m.name, why),
            other => other.to_string(),
        }
    }

    /// [`engine_line`](Self::engine_line) for a hook, which has no caller to
    /// hand the error to: the plugin's id goes in front of what it threw.
    fn hook_error(&self, idx: usize, e: &EngineError) -> String {
        match e {
            EngineError::Limit(_) | EngineError::Crashed(_) | EngineError::Paused(_) => {
                self.engine_line(idx, e)
            }
            other => format!("{}: {other}", self.plugins[idx].manifest.id),
        }
    }

    /// Tell the host where the workspace lives, so a plugin holding
    /// `read-page` can read its read-later articles (`ctx.assets`). The
    /// loader sets this from the plugins directory.
    pub fn set_workspace_root(&mut self, root: std::path::PathBuf) {
        self.workspace_root = Some(root);
    }

    /// Swap the backing secret store (tests use an in-memory store so
    /// `ctx.secrets` never touches the OS keychain or prompts in CI).
    pub fn set_secret_store(&mut self, store: Rc<dyn SecretStore>) {
        self.secret_store = store;
    }

    /// Everything an engine needs wired before it runs plugin JS.
    ///
    /// A struct rather than two calls because the two halves must travel
    /// together: see [`PluginHost::prepare_turn`].
    fn turn_inputs(&self, id: &str, perms: &PermissionSet) -> TurnInputs {
        let storage_enabled = perms.check(&Permission::StorageLocal);
        let kv = if storage_enabled {
            self.storage_path(id)
                .and_then(|path| std::fs::read(path).ok())
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        } else {
            serde_json::Map::new()
        };

        let secrets_enabled = perms.check(&Permission::Secrets);
        TurnInputs {
            storage_enabled,
            kv,
            secrets_enabled,
            service: plugin_service(id),
            store: secrets_enabled.then(|| Rc::clone(&self.secret_store)),
            assets_root: perms
                .check(&Permission::ReadPage)
                .then(|| self.workspace_root.clone())
                .flatten(),
        }
    }

    /// Apply them. An associated function, so it can run against an engine
    /// that is not in `self.plugins` yet — which is the case during load.
    fn apply_inputs(engine: &mut Box<dyn PluginEngine>, inputs: TurnInputs) {
        engine.set_storage(inputs.storage_enabled, inputs.kv);
        engine.set_secrets(inputs.secrets_enabled, inputs.service, inputs.store);
        engine.set_assets_root(inputs.assets_root);
    }

    /// Hand the engine everything a turn needs before it runs plugin JS: the
    /// plugin's local KV and its keychain access, each gated by its own
    /// permission.
    ///
    /// **Every entry point that runs JS goes through this or `apply_inputs`**,
    /// and that is the point. The two halves used to be wired at each call
    /// site, so each new entry point had to remember both — and four of the
    /// six remembered only secrets. `ctx.storage.get` *throws* when it was
    /// never set up, with the same message it uses for a missing permission,
    /// so a plugin touching its own cache failed with "needs the
    /// `storage:local` permission" while holding that permission. One door,
    /// so the next entry point cannot half-arrive.
    ///
    /// Pair it with [`PluginHost::finish_turn`] on the way out.
    fn prepare_turn(&mut self, idx: usize) {
        let id = self.plugins[idx].manifest.id.clone();
        let perms = self.plugins[idx].perms.clone();
        let inputs = self.turn_inputs(&id, &perms);
        Self::apply_inputs(&mut self.plugins[idx].engine, inputs);
        let rejected = self.rejected_json(&id);
        self.plugins[idx].engine.set_rejected(rejected);
    }

    /// Persist whatever the turn changed. The counterpart to
    /// [`PluginHost::prepare_turn`]; a no-op when the plugin wrote nothing.
    fn finish_turn(&mut self, idx: usize) {
        self.flush_storage(idx);
    }

    /// Tell the host where to persist per-plugin `ctx.storage` KVs (the
    /// `.outl/plugins` directory). The loader sets this so `storage:local`
    /// survives restarts.
    pub fn set_storage_dir(&mut self, dir: std::path::PathBuf) {
        self.storage_dir = Some(dir);
    }

    /// Persist a plugin's KV if it changed this turn.
    fn flush_storage(&mut self, idx: usize) {
        if let Some(kv) = self.plugins[idx].engine.take_dirty_storage() {
            let id = self.plugins[idx].manifest.id.clone();
            self.write_storage(&id, &kv);
        }
    }

    /// Write one plugin's KV to its `storage.json`. Best effort, like it
    /// always was: no storage dir (tests) or a failed write loses nothing the
    /// plugin cannot rebuild.
    fn write_storage(&self, id: &str, kv: &serde_json::Map<String, Value>) {
        if let Some(path) = self.storage_path(id) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_vec_pretty(kv) {
                let _ = std::fs::write(path, json);
            }
        }
    }

    fn storage_path(&self, id: &str) -> Option<std::path::PathBuf> {
        self.storage_dir
            .as_ref()
            .map(|d| d.join(id).join("storage.json"))
    }

    /// Load and activate a plugin from an already-read manifest + bundle.
    ///
    /// `approved` is the permission set the user approved (from the lockfile);
    /// `config` is the plugin's stored config. The bundle is evaluated and
    /// `activate(ctx)` runs, registering the plugin's commands and hooks.
    pub fn load_plugin(
        &mut self,
        manifest: PluginManifest,
        bundle: &str,
        approved: PermissionSet,
        config: Value,
    ) -> Result<()> {
        let caps = capability::intersect(&manifest.capabilities, &self.client_caps);
        let mut engine = new_engine()?;
        // Grant the engine the network domains the user approved, so a
        // `ctx.net.fetch` to anything else is refused inside the engine.
        let net_domains: Vec<crate::permission::NetworkDomain> = approved
            .as_slice()
            .iter()
            .filter_map(|p| match p {
                crate::permission::Permission::Network(d) => Some(d.clone()),
                _ => None,
            })
            .collect();
        for (kind, budget) in &self.turn_budgets {
            engine.set_turn_budget(*kind, *budget);
        }
        if let Some(watch) = &self.turn_watch {
            engine.watch_turns(
                watch.clone(),
                format!("{} ({})", manifest.name, manifest.id),
            );
        }
        if let Some(store) = &self.health {
            engine.set_health(crate::health::HealthLink {
                store: store.clone(),
                id: manifest.id.clone(),
                name: manifest.name.clone(),
            });
        }
        engine.set_network(crate::permission::NetGrant {
            plugin_id: manifest.id.clone(),
            domains: net_domains,
        });
        // `engine.load` evaluates the bundle *and* calls `activate(ctx)`, so
        // this is the sixth entry point that runs the author's JS — and the
        // harshest one to get wrong: a throw here fails the load outright, so
        // a plugin that reads its cache in `activate` would never register at
        // all, blaming a permission it holds.
        let inputs = self.turn_inputs(&manifest.id, &approved);
        Self::apply_inputs(&mut engine, inputs);

        engine.load(bundle).map_err(|e| {
            PluginError::Engine(match &e {
                EngineError::Limit(hit) => hit.message(&manifest.id, &manifest.name),
                EngineError::Crashed(why) => crash_line(&manifest.id, &manifest.name, why),
                other => other.to_string(),
            })
        })?;
        // A plugin loaded again starts from what is on disk.
        // The ledger is not the plugin's code: keep it, and flush it first if a
        // save failed earlier, or it would be lost with its entries.
        self.ledger_flush(&manifest.id);
        self.plugins.push(LoadedPlugin {
            manifest,
            caps,
            perms: approved,
            config,
            engine,
        });
        self.schedule = None;
        // `activate` may have written to storage; it is the last plugin now.
        self.finish_turn(self.plugins.len() - 1);
        Ok(())
    }

    /// Capabilities a plugin declared but this client can't honor — surface
    /// these to the user as warnings.
    pub fn missing_capabilities(&self, plugin_id: &str) -> Vec<Capability> {
        self.plugins
            .iter()
            .find(|p| p.manifest.id == plugin_id)
            .map(|p| p.caps.missing.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Run a plugin's content transformer for `lang` against `input`, returning
    /// the descriptor (`{kind, content}`) it produced, or `None` when it
    /// declined / has no transformer for that language.
    pub fn transform_block(
        &mut self,
        plugin_id: &str,
        lang: &str,
        input: &str,
    ) -> Result<Option<TransformResult>> {
        let idx = self
            .plugins
            .iter()
            .position(|p| p.manifest.id == plugin_id)
            .ok_or_else(|| PluginError::Manifest(format!("no such plugin `{plugin_id}`")))?;
        self.prepare_turn(idx);
        let config = self.plugins[idx].config.clone();
        let produced = self.plugins[idx].engine.transform(lang, input, &config);
        // Before the `?`: the next `prepare_turn` overwrites the engine's KV
        // from disk and clears the dirty flag, so a write the plugin made
        // before it threw would not merely go unsaved — it would be discarded.
        self.finish_turn(idx);
        let json = produced.map_err(|e| self.engine_error(idx, &e))?;
        match json {
            None => Ok(None),
            Some(s) => Ok(Some(serde_json::from_str::<TransformResult>(&s)?)),
        }
    }

    /// Mark the host as caught up with the current log — call after loading so
    /// pre-existing ops don't fire hooks on startup.
    pub fn mark_synced(&mut self, workspace: &Workspace) {
        self.last_seen = workspace.log().len();
        self.own_ops.clear();
    }

    /// Run a plugin command, applying whatever intents it emits.
    pub fn run_command(
        &mut self,
        workspace: &mut Workspace,
        hlc: &HlcGenerator,
        plugin_id: &str,
        command_id: &str,
    ) -> Result<PluginRun> {
        self.run_command_with_args(workspace, hlc, plugin_id, command_id, None)
    }

    /// [`run_command`](Self::run_command) with the optional JSON `args` a
    /// page-view bridge message carried. A handler that takes no parameter
    /// ignores them.
    ///
    /// Snapshot, run, apply back to back: a client that cannot hold the
    /// workspace for the whole call uses the pieces in `turn` instead.
    pub fn run_command_with_args(
        &mut self,
        workspace: &mut Workspace,
        hlc: &HlcGenerator,
        plugin_id: &str,
        command_id: &str,
        args: Option<&Value>,
    ) -> Result<PluginRun> {
        // Before the O(nodes) snapshot, so a typo'd id costs nothing.
        self.index_of(plugin_id)?;
        let snapshot = TurnSnapshot::capture(workspace);
        let pending = self.run_command_turn(snapshot, plugin_id, command_id, args)?;
        Ok(self.apply_turn(workspace, hlc, pending))
    }

    fn index_of(&self, plugin_id: &str) -> Result<usize> {
        self.plugins
            .iter()
            .position(|p| p.manifest.id == plugin_id)
            .ok_or_else(|| match self.paused(plugin_id) {
                Some(line) => PluginError::Engine(line),
                None => PluginError::Manifest(format!("no such plugin `{plugin_id}`")),
            })
    }

    /// Whether plugin `idx` was paused after it loaded: its hooks, timers and
    /// bootstrap stop being dispatched at once, not at the next load.
    fn is_paused(&self, idx: usize) -> bool {
        self.health
            .as_ref()
            .is_some_and(|h| h.is_paused(&self.plugins[idx].manifest.id).is_some())
    }

    /// Dispatch every op applied since the last sweep to plugins' `onOp` hooks,
    /// applying any intents they emit. Idempotent and loop-safe.
    pub fn sync_hooks(
        &mut self,
        workspace: &mut Workspace,
        hlc: &HlcGenerator,
    ) -> Result<PluginRun> {
        let Some(sweep) = self.snapshot_hooks(workspace) else {
            return Ok(PluginRun::default());
        };
        let pending = self.run_hooks_turn(sweep);
        Ok(self.apply_turn(workspace, hlc, pending))
    }
}

/// The line for a plugin whose engine panicked. It stays off for the session:
/// its engine is gone and the others keep running.
fn crash_line(id: &str, name: &str, why: &str) -> String {
    format!("{name} ({id}): crashed ({why}). It stays off until outl restarts.")
}

#[cfg(feature = "js")]
fn new_engine() -> Result<Box<dyn PluginEngine>> {
    let boa = crate::engine::BoaEngine::new().map_err(|e| PluginError::Engine(e.to_string()))?;
    Ok(Box::new(crate::contain::Contained::new(Box::new(boa))))
}

#[cfg(not(feature = "js"))]
fn new_engine() -> Result<Box<dyn PluginEngine>> {
    Err(PluginError::NoEngine)
}

#[cfg(all(test, feature = "js"))]
#[path = "host_tests.rs"]
mod tests;

#[cfg(all(test, feature = "js"))]
#[path = "host_tests_v11.rs"]
mod tests_v11;

#[cfg(all(test, feature = "js"))]
#[path = "host_tests_reader_api.rs"]
mod tests_reader_api;
