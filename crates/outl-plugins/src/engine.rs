//! Boa-backed [`PluginEngine`].
//!
//! Boa is the same pure-Rust JS engine `outl-exec` uses for code blocks (runs
//! on iOS, no JIT). The plugin runtime layers a small bridge on top:
//!
//! - Four native functions capture a shared `Rc<RefCell<EngineShared>>`:
//!   `__outl_read` (read the [`ReadModel`]), `__outl_emit` (push a
//!   [`HostIntent`]), `__outl_log`, `__outl_notify`.
//! - A JS prelude (`PRELUDE`) builds the `ctx` object the plugin's
//!   `activate(ctx)` receives, and the `__outl_dispatch*` entry points the host
//!   calls each turn. Plugin handlers live in JS-land (on `globalThis.__OUTL`),
//!   so the engine never has to store a `JsFunction` in Rust.

// Boa's capturing native functions need `NativeFunction::from_closure`, which
// is `unsafe` (the closure must not let `!Send` captures escape the Context
// lifetime). Our closures capture an `Rc<RefCell<EngineShared>>` we own for the
// engine's whole life, so the invariant holds — same pattern as
// `outl-exec/src/runtimes/js.rs`.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use boa_engine::{js_string, Context, JsError, JsValue, NativeFunction, Source};
use serde_json::Value;

use outl_md::search::SearchQuery;

use crate::block_query::block_matches;
use crate::limits::{self, LimitHit, Meter, TurnKind};
use crate::model::{
    HostIntent, LogOpView, MalformedWrite, ReadModel, TurnOutput, MAX_LEDGER_ENTRIES,
};
use crate::runtime::{EngineError, PluginEngine};
use crate::secrets::SecretStore;

mod clock;
mod jobs;
#[cfg(test)]
mod limits_tests;
#[cfg(test)]
mod runtime_limits_tests;
mod writes;

use clock::{guard, guard_save, limit_error, ActiveTurn};

/// State the native bridge functions read and write. Lives behind an `Rc<
/// RefCell<>>` shared between the `Context` closures and the engine.
#[derive(Default)]
struct EngineShared {
    read_model: ReadModel,
    config: Value,
    out: TurnOutput,
    /// Who this plugin is + the domains it may `fetch` (approved permissions).
    net: crate::permission::NetGrant,
    /// Whether `storage:local` is granted. When false, `ctx.storage.*` throws.
    storage_enabled: bool,
    /// Per-plugin local KV, loaded by the host before the turn.
    storage: serde_json::Map<String, Value>,
    /// Set when the plugin mutated `storage` this turn, so the host persists it.
    storage_dirty: bool,
    /// Whether `secrets` is granted. When false, `ctx.secrets.*` throws.
    secrets_enabled: bool,
    /// Keychain service namespace for this plugin's secrets (`outl-plugin:<id>`).
    secret_service: String,
    /// Backing keychain store, injected by the host. `None` keeps `ctx.secrets`
    /// inert (returns null) even when a permission is somehow set — belt and
    /// suspenders against reading an unconfigured store.
    secret_store: Option<Rc<dyn SecretStore>>,
    /// Workspace root `ctx.assets.readText` reads under; `None` without `read-page`.
    assets_root: Option<PathBuf>,
    /// The `ctx.writes.tag` in force; resets every turn.
    write_tag: Option<String>,
    /// What `ctx.writes.rejected()` returns this turn: the ledger as the host
    /// handed it over before the turn, JSON array.
    rejected: Rc<str>,
    /// What the host set for the *next* turn; `begin_turn` moves it to `rejected`.
    rejected_next: Rc<str>,
    /// How many times this turn copied the ledger into JS (see `engine::writes`).
    rejected_reads: u32,
    /// The turn in progress: its kind and when it must end.
    turn: Option<ActiveTurn>,
    /// Budget overrides by kind, for tests (see [`PluginEngine::set_turn_budget`]).
    budgets: HashMap<TurnKind, Duration>,
    /// What this turn has used up.
    meter: Meter,
    /// How long this turn has waited on the host or the network: inside
    /// `ctx.net.fetch` and `ctx.secrets.get`.
    net_wait: Duration,
    /// The hard limit this turn reached. Sticky until the next turn starts, so
    /// a plugin that catches the error and keeps calling the host is stopped
    /// again by its next call.
    hit: Option<LimitHit>,
}

/// A plugin engine backed by Boa.
pub struct BoaEngine {
    context: Context,
    shared: Rc<RefCell<EngineShared>>,
    /// Promise jobs a turn queued and did not run.
    jobs: Rc<jobs::BudgetedJobs>,
}

impl BoaEngine {
    /// Create an engine with the bridge natives and prelude installed.
    pub fn new() -> Result<Self, EngineError> {
        let shared = Rc::new(RefCell::new(EngineShared::default()));
        let jobs = Rc::new(jobs::BudgetedJobs::new(shared.clone()));
        let mut context = Context::builder()
            .job_executor(jobs.clone())
            .build()
            .map_err(|e| EngineError::Bridge(format!("context: {e}")))?;

        // Gas: cap loop iterations, recursion, and stack so a runaway plugin
        // (infinite loop, unbounded recursion) is interrupted with a JS error
        // instead of hanging the thread. Boa enforces these cooperatively; the
        // clock is `EngineShared::check`, read by every host call and between
        // promise jobs.
        let gas = context.runtime_limits_mut();
        gas.set_loop_iteration_limit(limits::LOOP_ITERATIONS_PER_FRAME);
        gas.set_recursion_limit(limits::RECURSION_DEPTH);
        gas.set_stack_size_limit(limits::VM_STACK_SLOTS);

        register_natives(&mut context, &shared)?;
        context
            .eval(Source::from_bytes(PRELUDE))
            .map_err(|e| EngineError::Bridge(format!("prelude: {e}")))?;

        Ok(Self {
            context,
            shared,
            jobs,
        })
    }

    /// Set the per-turn read model + config, clearing last turn's output.
    fn begin_turn(&mut self, kind: TurnKind, read_model: &ReadModel, config: &Value) {
        // A turn that threw, or ended without draining, leaves jobs behind;
        // they belong to that turn, not to this one's clock and read model.
        self.jobs.clear();
        let mut s = self.shared.borrow_mut();
        s.start_turn(kind);
        s.read_model = read_model.clone();
        s.config = config.clone();
        s.out = TurnOutput::default();
        s.write_tag = None;
        s.rejected = std::mem::take(&mut s.rejected_next);
        s.rejected_reads = 0;
    }

    /// Run a JS snippet, then flush the microtask queue (async handlers).
    fn eval_and_drain(&mut self, js: &str) -> Result<(), EngineError> {
        self.context
            .eval(Source::from_bytes(js))
            .map_err(|e| self.script_error(&e))?;
        // Async command/hook bodies park their continuation on the job queue;
        // run it so the intents actually get emitted before we read them back.
        // An error here is a rejected promise nobody awaited, except when the
        // turn ran out of budget, which `end_turn` reads from `hit`.
        let _ = self.context.run_jobs();
        Ok(())
    }

    /// An error the JS ended with, noted as a stop when it is one of Boa's caps.
    fn script_error(&self, e: &JsError) -> EngineError {
        self.shared.borrow_mut().note_runtime_limit(e);
        EngineError::Script(e.to_string())
    }

    /// Close a turn that returns its output. A limit hit wins over whatever
    /// the JS did next (the throw it saw was the hit): the output goes back
    /// with the hit on it, so the host can record the writes as abandoned.
    fn end_turn(&mut self, ran: Result<(), EngineError>) -> Result<TurnOutput, EngineError> {
        let hit = self.shared.borrow_mut().finish_turn();
        let mut out = self.take_output();
        match hit {
            Some(hit) => {
                out.limit_hit = Some(hit);
                Ok(out)
            }
            None => ran.map(|()| out),
        }
    }

    /// Close a turn that returns a value: a limit hit is an error.
    fn check_hit<T>(&mut self, ran: Result<T, EngineError>) -> Result<T, EngineError> {
        match self.shared.borrow_mut().finish_turn() {
            Some(hit) => Err(EngineError::Limit(hit)),
            None => ran,
        }
    }

    /// A JS value as the descriptor string a turn hands back, `None` for
    /// `null`/`undefined`.
    fn opt_string(&mut self, value: JsValue) -> Result<Option<String>, EngineError> {
        if value.is_null() || value.is_undefined() {
            return Ok(None);
        }
        let s = value
            .to_string(&mut self.context)
            .map_err(|e| self.script_error(&e))?
            .to_std_string_escaped();
        Ok(Some(s))
    }

    /// Take the output accumulated this turn.
    fn take_output(&mut self) -> TurnOutput {
        std::mem::take(&mut self.shared.borrow_mut().out)
    }
}

impl PluginEngine for BoaEngine {
    fn load(&mut self, source: &str) -> Result<(), EngineError> {
        self.jobs.clear();
        self.shared.borrow_mut().start_turn(TurnKind::Activate);
        let ran = self
            .context
            .eval(Source::from_bytes(source))
            .map_err(|e| self.script_error(&e))
            // `definePlugin` stashed the def on `globalThis.__OUTL.def`; activate it.
            .and_then(|_| self.eval_and_drain("__outl_activate();"));
        self.check_hit(ran)
    }

    fn run_command(
        &mut self,
        id: &str,
        args: Option<&Value>,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<TurnOutput, EngineError> {
        self.begin_turn(TurnKind::Command, read_model, config);
        let id_json = serde_json::to_string(id).map_err(|e| EngineError::Bridge(e.to_string()))?;
        let args_json = match args {
            Some(a) => serde_json::to_string(a).map_err(|e| EngineError::Bridge(e.to_string()))?,
            None => "undefined".to_string(),
        };
        let ran = self.eval_and_drain(&format!("__outl_dispatchCommand({id_json}, {args_json});"));
        self.end_turn(ran)
    }

    fn render_page_view(
        &mut self,
        page_type: &str,
        page: &Value,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<Option<String>, EngineError> {
        self.begin_turn(TurnKind::View, read_model, config);
        let t = serde_json::to_string(page_type).map_err(|e| EngineError::Bridge(e.to_string()))?;
        let p = serde_json::to_string(page).map_err(|e| EngineError::Bridge(e.to_string()))?;
        let evaluated = self
            .context
            .eval(Source::from_bytes(&format!(
                "__outl_dispatchPageView({t}, {p})"
            )))
            .map_err(|e| self.script_error(&e));
        let ran = evaluated.and_then(|value| self.opt_string(value));
        self.check_hit(ran)
    }

    fn has_read_later_handler(&mut self) -> bool {
        self.context
            .eval(Source::from_bytes("__outl_hasReadLater()"))
            .map(|v| v.as_boolean().unwrap_or(false))
            .unwrap_or(false)
    }

    fn dispatch_read_later(
        &mut self,
        event: &Value,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<TurnOutput, EngineError> {
        self.begin_turn(TurnKind::Hook, read_model, config);
        let ev = serde_json::to_string(event).map_err(|e| EngineError::Bridge(e.to_string()))?;
        let mut ran = self.eval_and_drain(&format!("__outl_dispatchReadLater({ev});"));
        if ran.is_ok() {
            let rejected = self
                .context
                .eval(Source::from_bytes("__OUTL.rlErr"))
                .ok()
                .filter(|v| !v.is_null() && !v.is_undefined());
            if let Some(e) = rejected {
                let msg = e
                    .to_string(&mut self.context)
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                ran = Err(EngineError::Script(msg));
            }
        }
        self.end_turn(ran)
    }

    fn dispatch_op(
        &mut self,
        op: &LogOpView,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<TurnOutput, EngineError> {
        self.begin_turn(TurnKind::Hook, read_model, config);
        let op_json = serde_json::to_string(op).map_err(|e| EngineError::Bridge(e.to_string()))?;
        let ran = self.eval_and_drain(&format!("__outl_dispatchOp({op_json});"));
        self.end_turn(ran)
    }

    fn set_network(&mut self, grant: crate::permission::NetGrant) {
        self.shared.borrow_mut().net = grant;
    }

    fn set_storage(&mut self, enabled: bool, kv: serde_json::Map<String, Value>) {
        let mut s = self.shared.borrow_mut();
        s.storage_enabled = enabled;
        s.storage = kv;
        s.storage_dirty = false;
    }

    fn take_dirty_storage(&mut self) -> Option<serde_json::Map<String, Value>> {
        let mut s = self.shared.borrow_mut();
        if s.storage_dirty {
            s.storage_dirty = false;
            Some(s.storage.clone())
        } else {
            None
        }
    }

    fn set_secrets(&mut self, enabled: bool, service: String, store: Option<Rc<dyn SecretStore>>) {
        let mut s = self.shared.borrow_mut();
        s.secrets_enabled = enabled;
        s.secret_service = service;
        s.secret_store = store;
    }

    fn set_assets_root(&mut self, root: Option<PathBuf>) {
        self.shared.borrow_mut().assets_root = root;
    }

    fn net_wait(&self) -> Duration {
        self.shared.borrow().net_wait
    }

    fn set_turn_budget(&mut self, kind: TurnKind, budget: Duration) {
        self.shared.borrow_mut().budgets.insert(kind, budget);
    }

    fn set_rejected(&mut self, entries_json: Rc<str>) {
        self.shared.borrow_mut().rejected_next = entries_json;
    }

    fn sync_push(&mut self, ops_jsonl: &str, config: &Value) -> Result<(), EngineError> {
        self.begin_turn(TurnKind::Hook, &ReadModel::default(), config);
        let arg =
            serde_json::to_string(ops_jsonl).map_err(|e| EngineError::Bridge(e.to_string()))?;
        let ran = self.eval_and_drain(&format!("__outl_syncPush({arg});"));
        self.check_hit(ran)
    }

    fn sync_pull(&mut self, config: &Value) -> Result<Option<String>, EngineError> {
        self.begin_turn(TurnKind::Hook, &ReadModel::default(), config);
        let evaluated = self
            .context
            .eval(Source::from_bytes("__outl_syncPull()"))
            .map_err(|e| self.script_error(&e));
        if evaluated.is_ok() {
            let _ = self.context.run_jobs();
        }
        let ran = evaluated.and_then(|value| self.opt_string(value));
        self.check_hit(ran)
    }

    fn transform(
        &mut self,
        lang: &str,
        input: &str,
        config: &Value,
    ) -> Result<Option<String>, EngineError> {
        self.begin_turn(TurnKind::View, &ReadModel::default(), config);
        let lang_json =
            serde_json::to_string(lang).map_err(|e| EngineError::Bridge(e.to_string()))?;
        let input_json =
            serde_json::to_string(input).map_err(|e| EngineError::Bridge(e.to_string()))?;
        let js = format!("__outl_dispatchTransform({lang_json}, {input_json})");
        let evaluated = self
            .context
            .eval(Source::from_bytes(&js))
            .map_err(|e| self.script_error(&e));
        if evaluated.is_ok() {
            let _ = self.context.run_jobs();
        }
        let ran = evaluated.and_then(|value| self.opt_string(value));
        self.check_hit(ran)
    }
}

/// Register the four native bridge functions on the context.
fn register_natives(
    context: &mut Context,
    shared: &Rc<RefCell<EngineShared>>,
) -> Result<(), EngineError> {
    // __outl_read(queryJson) -> resultJson
    let read_shared = shared.clone();
    let read_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&read_shared)?;
            let query = arg_string(args, ctx);
            let result = read_query(&read_shared.borrow().read_model, &query);
            Ok(JsValue::from(js_string!(result)))
        })
    };
    reg(context, "__outl_read", 1, read_fn)?;

    // __outl_config() -> configJson
    let cfg_shared = shared.clone();
    let cfg_fn = unsafe {
        NativeFunction::from_closure(move |_, _args, _ctx| {
            guard(&cfg_shared)?;
            let json = serde_json::to_string(&cfg_shared.borrow().config)
                .unwrap_or_else(|_| "null".into());
            Ok(JsValue::from(js_string!(json)))
        })
    };
    reg(context, "__outl_config", 0, cfg_fn)?;

    // __outl_emit(intentJson) -> undefined
    let emit_shared = shared.clone();
    let emit_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&emit_shared)?;
            let json = arg_string(args, ctx);
            let mut s = emit_shared.borrow_mut();
            let tag = s.write_tag.clone();
            match serde_json::from_str::<HostIntent>(&json) {
                Ok(intent) => {
                    s.out.intents.push(intent);
                    s.out.tags.push(tag);
                }
                // Kept, not dropped: `ctx.writes` reports it as `failed`.
                Err(e) if s.out.malformed.len() < MAX_LEDGER_ENTRIES => {
                    let before = s.out.intents.len();
                    s.out.malformed.push(MalformedWrite::from_raw(
                        &json,
                        before,
                        tag,
                        &e.to_string(),
                    ));
                }
                // More than the ledger could hold anyway.
                Err(_) => {}
            }
            Ok(JsValue::undefined())
        })
    };
    reg(context, "__outl_emit", 1, emit_fn)?;

    writes::register(context, shared)?;

    // __outl_log(msg) and __outl_notify(msg)
    let log_shared = shared.clone();
    let log_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&log_shared)?;
            // Before the borrow: the arg's `toString` is plugin code and may
            // call this native again.
            let line = arg_string(args, ctx);
            log_shared.borrow_mut().out.logs.push(line);
            Ok(JsValue::undefined())
        })
    };
    reg(context, "__outl_log", 1, log_fn)?;

    let notify_shared = shared.clone();
    let notify_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&notify_shared)?;
            let text = arg_string(args, ctx);
            notify_shared.borrow_mut().out.notifications.push(text);
            Ok(JsValue::undefined())
        })
    };
    reg(context, "__outl_notify", 1, notify_fn)?;

    // __outl_render(html) -> undefined — author-written markup for the GUI
    // client to run in a sandboxed iframe. The engine only transports it.
    let render_shared = shared.clone();
    let render_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&render_shared)?;
            let html = arg_string(args, ctx);
            render_shared.borrow_mut().out.views.push(html);
            Ok(JsValue::undefined())
        })
    };
    reg(context, "__outl_render", 1, render_fn)?;

    // __outl_fetch(url, optsJson) -> resultJson. Blocking HTTP gated by the
    // plugin's approved network domains. Refused (not thrown) for an unapproved
    // host so the plugin gets a structured `{ ok: false, error }` it can handle.
    let fetch_shared = shared.clone();
    let fetch_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&fetch_shared)?;
            let url = arg_string(args, ctx);
            let opts = args
                .get(1)
                .and_then(|v| v.to_string(ctx).ok())
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            // The plugin's own `timeoutMs` is cut to what the turn has left,
            // so a fetch cannot outlive its turn.
            let (grant, left) = {
                let s = fetch_shared.borrow();
                (s.net.clone(), s.time_left())
            };
            let began = Instant::now();
            let result = crate::net::fetch_within(&grant, &url, &opts, left);
            let waited = began.elapsed();
            let mut s = fetch_shared.borrow_mut();
            s.net_wait = s.net_wait.saturating_add(waited);
            Ok(JsValue::from(js_string!(result)))
        })
    };
    reg(context, "__outl_fetch", 2, fetch_fn)?;

    // __outl_storage_get(key) -> valueJson | null. Throws if storage:local
    // is not granted.
    let get_shared = shared.clone();
    let storage_get = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&get_shared)?;
            let key = arg_string(args, ctx);
            let s = get_shared.borrow();
            storage_guard(&s)?;
            let v = s.storage.get(&key).cloned().unwrap_or(Value::Null);
            Ok(JsValue::from(js_string!(v.to_string())))
        })
    };
    reg(context, "__outl_storage_get", 1, storage_get)?;

    // __outl_storage_set(key, valueJson) -> undefined.
    let set_shared = shared.clone();
    let storage_set = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard_save(&set_shared)?;
            let key = arg_string(args, ctx);
            let raw = args
                .get(1)
                .and_then(|v| v.to_string(ctx).ok())
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_else(|| "null".into());
            let mut s = set_shared.borrow_mut();
            storage_guard(&s)?;
            let value: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
            s.storage.insert(key, value);
            s.storage_dirty = true;
            Ok(JsValue::undefined())
        })
    };
    reg(context, "__outl_storage_set", 2, storage_set)?;

    // __outl_storage_delete(key) -> undefined.
    let del_shared = shared.clone();
    let storage_del = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard_save(&del_shared)?;
            let key = arg_string(args, ctx);
            let mut s = del_shared.borrow_mut();
            storage_guard(&s)?;
            if s.storage.remove(&key).is_some() {
                s.storage_dirty = true;
            }
            Ok(JsValue::undefined())
        })
    };
    reg(context, "__outl_storage_delete", 1, storage_del)?;

    // __outl_secret_get(key) -> valueJson | null. Reads the plugin's own secret
    // from the OS keychain (namespaced by `secret_service`). Throws if the
    // `secrets` permission is not granted; returns null when the key is unset or
    // the keychain read fails (the plugin treats both as "not configured").
    let secret_shared = shared.clone();
    let secret_get = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&secret_shared)?;
            let key = arg_string(args, ctx);
            let store = {
                let s = secret_shared.borrow();
                secret_guard(&s)?;
                s.secret_store
                    .clone()
                    .map(|st| (st, s.secret_service.clone()))
            };
            // The keychain may wait on a prompt the user has not answered, so
            // it is time spent on the host, not on the plugin's own work.
            let began = Instant::now();
            let value = match store {
                Some((store, service)) => store.get(&service, &key).unwrap_or(None),
                None => None,
            };
            let waited = began.elapsed();
            let mut s = secret_shared.borrow_mut();
            s.net_wait = s.net_wait.saturating_add(waited);
            let json = match value {
                Some(v) => serde_json::to_string(&v).unwrap_or_else(|_| "null".into()),
                None => "null".into(),
            };
            Ok(JsValue::from(js_string!(json)))
        })
    };
    reg(context, "__outl_secret_get", 1, secret_get)?;

    // __outl_asset_read(path) -> json string | null. Throws without `read-page`.
    let asset_shared = shared.clone();
    let asset_read = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&asset_shared)?;
            let rel = arg_string(args, ctx);
            let root = asset_shared.borrow().assets_root.clone();
            crate::assets::read_asset_for_plugin(root.as_deref(), &rel)
                .map(|json| JsValue::from(js_string!(json)))
                .map_err(|m| boa_engine::JsError::from_opaque(JsValue::from(js_string!(m))))
        })
    };
    reg(context, "__outl_asset_read", 1, asset_read)?;

    // Fault injection for the containment test: a native that panics.
    #[cfg(test)]
    {
        let boom = unsafe {
            NativeFunction::from_closure(move |_, _, _| -> boa_engine::JsResult<JsValue> {
                panic!("injected native panic")
            })
        };
        reg(context, "__outl_test_panic", 0, boom)?;
    }

    Ok(())
}

/// Reject a storage call when `storage:local` was not granted.
fn storage_guard(s: &EngineShared) -> boa_engine::JsResult<()> {
    if s.storage_enabled {
        Ok(())
    } else {
        Err(boa_engine::JsError::from_opaque(JsValue::from(js_string!(
            "ctx.storage needs the `storage:local` permission"
        ))))
    }
}

/// Reject a secrets call when the `secrets` permission was not granted.
fn secret_guard(s: &EngineShared) -> boa_engine::JsResult<()> {
    if s.secrets_enabled {
        Ok(())
    } else {
        Err(boa_engine::JsError::from_opaque(JsValue::from(js_string!(
            "ctx.secrets needs the `secrets` permission"
        ))))
    }
}

fn reg(
    context: &mut Context,
    name: &str,
    arity: usize,
    f: NativeFunction,
) -> Result<(), EngineError> {
    context
        .register_global_callable(js_string!(name), arity, f)
        .map_err(|e| EngineError::Bridge(format!("register {name}: {e}")))
}

/// Pull the first arg as a Rust `String` (defaults to empty).
fn arg_string(args: &[JsValue], ctx: &mut Context) -> String {
    args.first()
        .and_then(|v| v.to_string(ctx).ok())
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default()
}

/// Run a `{kind, ...}` read query against the model, returning JSON.
fn read_query(model: &ReadModel, query_json: &str) -> String {
    let q: Value = serde_json::from_str(query_json).unwrap_or(Value::Null);
    let kind = q.get("kind").and_then(Value::as_str).unwrap_or("");
    let result: Value = match kind {
        "blocks" => {
            let filter = q.get("filter").cloned().unwrap_or(Value::Null);
            let text = filter
                .get("textContains")
                .and_then(Value::as_str)
                .and_then(SearchQuery::new);
            let matched: Vec<_> = model
                .blocks
                .iter()
                .filter(|b| block_matches(b, &filter, text.as_ref()))
                .collect();
            serde_json::to_value(matched).unwrap_or(Value::Null)
        }
        "block" => {
            let id = q.get("id").and_then(Value::as_str).unwrap_or("");
            serde_json::to_value(model.blocks.iter().find(|b| b.id == id)).unwrap_or(Value::Null)
        }
        "pages" => serde_json::to_value(&model.pages).unwrap_or(Value::Null),
        "templates" => serde_json::to_value(&model.templates).unwrap_or(Value::Null),
        "today" => Value::String(model.today.clone()),
        _ => Value::Null,
    };
    serde_json::to_string(&result).unwrap_or_else(|_| "null".into())
}

/// JS glue the host controls: builds the `ctx` object and the dispatch entry
/// points. Plugin handlers register onto `globalThis.__OUTL`.
const PRELUDE: &str = include_str!("engine/prelude.js");

#[cfg(test)]
mod tests;
