//! Plugin JS engine — the seam that lets the engine be swapped.
//!
//! `outl` already embeds Boa (pure-Rust, runs on every client including iOS)
//! for code-block execution in `outl-exec`. The plugin runtime reuses Boa, but
//! behind this [`PluginEngine`] trait so the engine can move to QuickJS later
//! **if** gas/perf/async ever becomes a measured blocker — not on a guess.
//!
//! The engine never touches the workspace. It runs the plugin's JS in turns:
//! `load` evaluates the bundle and activates it; `run_command` / `dispatch_op`
//! each take a fresh read-only [`ReadModel`] plus the plugin config and return
//! the [`TurnOutput`] (intents + logs + notifications) the host then applies.

use std::path::PathBuf;
use std::rc::Rc;

use serde_json::Value;

use crate::limits::{LimitHit, TurnKind};
use crate::model::{LogOpView, ReadModel, TurnOutput};
use crate::permission::NetGrant;
use crate::secrets::SecretStore;

/// Anything that can go wrong evaluating plugin source.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// The engine raised an uncaught error while evaluating.
    #[error("plugin script error: {0}")]
    Script(String),
    /// The engine was interrupted by the host (timeout / gas / depth guard).
    #[error("plugin interrupted: {0}")]
    Interrupted(String),
    /// Serializing to / from the JS boundary failed.
    #[error("host bridge: {0}")]
    Bridge(String),
    /// The turn reached a hard limit and was stopped (see [`crate::limits`]).
    /// Turns that return a [`TurnOutput`] report it there instead, so the
    /// writes the plugin asked for can still be recorded.
    #[error("plugin stopped: {0}")]
    Limit(LimitHit),
    /// The plugin is paused on this device, so the turn did not start. The
    /// text is the whole message.
    #[error("{0}")]
    Paused(String),
    /// The engine panicked. It is dropped, and every later call answers with
    /// this again: one plugin's crash must not take the others down.
    #[error("plugin crashed: {0}")]
    Crashed(String),
}

/// A JS engine able to load a plugin and run its commands / op hooks.
///
/// Not `Send`: a Boa `Context` is single-threaded. The host that owns the
/// engine is therefore single-threaded too (fine for TUI/CLI; GUI clients run
/// it on a dedicated plugin thread).
pub trait PluginEngine {
    /// Evaluate the bundle and activate the plugin (registers its commands and
    /// op hooks). Called once per plugin load.
    fn load(&mut self, source: &str) -> Result<(), EngineError>;

    /// Invoke a registered command by id, against a fresh read model + config.
    /// `args` is the optional JSON object a page-view bridge message carried;
    /// a handler that declares no parameter simply ignores it.
    fn run_command(
        &mut self,
        id: &str,
        args: Option<&Value>,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<TurnOutput, EngineError>;

    /// Render the page view registered for `page_type` against `page` (slug,
    /// title, props, blocks), returning the descriptor JSON (`{kind, ...}`), or
    /// `None` when the plugin has no view for that type or declined. It runs
    /// against the same read model a command turn gets, so `ctx.page.today()`
    /// and `ctx.blocks.*` answer inside a view.
    fn render_page_view(
        &mut self,
        page_type: &str,
        page: &Value,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<Option<String>, EngineError>;

    /// Whether the plugin registered a `ctx.capture.onReadLater` hook.
    fn has_read_later_handler(&mut self) -> bool;

    /// Deliver one read-later capture (a serialized
    /// [`ReadLaterEvent`](crate::model::ReadLaterEvent)) to the plugin's hooks.
    /// An uncaught throw, or a rejected promise from an async hook, is an
    /// `Err`, which the drain turns into the journal-line fallback.
    fn dispatch_read_later(
        &mut self,
        event: &Value,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<TurnOutput, EngineError>;

    /// Dispatch one applied op to the plugin's `onOp` hooks.
    fn dispatch_op(
        &mut self,
        op: &LogOpView,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<TurnOutput, EngineError>;

    /// Grant the plugin the network domains it may `fetch` (derived from its
    /// approved `network:<domain>` permissions). Called once at load; a fetch
    /// to a host outside this set is refused inside the engine.
    ///
    /// The grant carries the plugin id too, so a refusal can name who
    /// attempted it — the host log is the only witness a plugin cannot
    /// `catch (e) {}` away, and "some plugin tried to exfiltrate" is not
    /// actionable.
    fn set_network(&mut self, grant: NetGrant);

    /// Load the plugin's local KV for this turn. `enabled` mirrors the
    /// `storage:local` permission — when false, `ctx.storage.*` throws.
    fn set_storage(&mut self, enabled: bool, kv: serde_json::Map<String, Value>);

    /// If the plugin mutated `ctx.storage` this turn, return the new KV for the
    /// host to persist; `None` when nothing changed.
    fn take_dirty_storage(&mut self) -> Option<serde_json::Map<String, Value>>;

    /// Configure `ctx.secrets` for the turn. `enabled` mirrors the `secrets`
    /// permission (when false, `ctx.secrets.*` throws); `service` is the
    /// keychain namespace for this plugin (`outl-plugin:<id>`); `store` is the
    /// backing keychain (`None` keeps secrets inert). The host calls this before
    /// each turn, same as `set_storage`.
    fn set_secrets(&mut self, enabled: bool, service: String, store: Option<Rc<dyn SecretStore>>);

    /// Where `ctx.assets.readText` may read: the workspace root, or `None`
    /// when the plugin lacks `read-page` (the read then throws). Called before
    /// each turn, like `set_storage`. An engine without assets ignores it.
    fn set_assets_root(&mut self, _root: Option<PathBuf>) {}

    /// Replace the time budget of turns of `kind`. A test hook: production
    /// budgets are [`crate::limits::budget`]. An engine without a clock ignores it.
    fn set_turn_budget(&mut self, _kind: TurnKind, _budget: std::time::Duration) {}

    /// How long the turn that ran last spent inside `ctx.net.fetch`. A turn
    /// stopped by its budget that spent most of it here is the network's
    /// doing, not the plugin's. An engine that cannot tell says zero.
    fn net_wait(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }

    /// Bracket every turn of this plugin in the device's health record, and
    /// refuse the turns of a plugin that is paused. An engine that is not
    /// wrapped by `Contained` ignores it.
    fn set_health(&mut self, _link: crate::health::HealthLink) {}

    /// Publish every turn of this plugin to `watch`, under the name `plugin`
    /// (`"{name} ({id})"`). A client that waits on the plugin thread reads it to
    /// tell a busy plugin from a stuck one. An engine that cannot say when its
    /// JS runs ignores it.
    fn watch_turns(&mut self, _watch: crate::watch::TurnWatch, _plugin: String) {}

    /// The plugin's rejected writes (`ctx.writes.rejected()`) as a JSON array,
    /// for the next turn. Called before each turn, like `set_storage`; an
    /// engine without `ctx.writes` ignores it.
    fn set_rejected(&mut self, _entries_json: Rc<str>) {}

    /// Run a content transformer registered for `lang` against `input`,
    /// returning the descriptor JSON it produced (`{kind, content}`), or `None`
    /// when the plugin has no transformer for that language. Unlike the other
    /// turns this is a pure function — it returns a value instead of buffering
    /// intents.
    fn transform(
        &mut self,
        lang: &str,
        input: &str,
        config: &Value,
    ) -> Result<Option<String>, EngineError>;

    /// Hand the plugin's sync transport the JSONL of locally-produced ops to
    /// ship to its backend. No-op if the plugin registered no transport.
    fn sync_push(&mut self, ops_jsonl: &str, config: &Value) -> Result<(), EngineError>;

    /// Ask the plugin's sync transport for remote ops to apply, returning the
    /// JSONL it fetched (`None` if it registered no transport or has nothing).
    /// The host parses each line into a `LogOp` and routes it through
    /// `Workspace::apply` — the plugin only transports bytes, it never injects
    /// into the tree directly.
    fn sync_pull(&mut self, config: &Value) -> Result<Option<String>, EngineError>;
}
