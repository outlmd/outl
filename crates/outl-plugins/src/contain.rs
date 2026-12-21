//! A plugin engine that cannot take the others down with it.
//!
//! Every plugin runs on the one plugin thread, so a panic in Boa or in one of
//! the host's natives would unwind the thread and end every plugin with it.
//! [`Contained`] stops the unwind at the engine: the plugin whose call panicked
//! loses its engine for the rest of the session, answers
//! [`EngineError::Crashed`] to every later call, and the thread goes on with
//! the others. It does not restart the engine: running `activate` again would
//! repeat what crashed.
//!
//! It sits at the engine seam rather than in a client's thread, so the TUI and
//! the CLI get it too.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::health::{HealthLink, Outcome, Verdict};
use crate::limits::{self, LimitHit, TurnKind, NET_WAIT_SHARE_PERCENT, STRIKES_TO_PAUSE};
use crate::model::{LogOpView, ReadModel, TurnOutput};
use crate::permission::NetGrant;
use crate::runtime::{EngineError, PluginEngine};
use crate::secrets::SecretStore;
use crate::watch::TurnWatch;

/// See the module docs.
pub(crate) struct Contained {
    /// `None` once a call panicked.
    inner: Option<Box<dyn PluginEngine>>,
    /// What the panic said, for the lines that follow it.
    crashed: String,
    /// Where each turn is published, and the plugin's name there.
    watch: Option<(TurnWatch, String)>,
    /// The budgets a test replaced: the same ones the engine applies.
    budgets: HashMap<TurnKind, Duration>,
    /// The device's record of this plugin, when the client keeps one.
    health: Option<HealthLink>,
}

/// What a turn hands back, as far as its health is concerned: the limit that
/// stopped it, when it was stopped.
trait Turned {
    fn limit_hit(&mut self) -> Option<&mut LimitHit> {
        None
    }
}

impl Turned for () {}
impl Turned for Option<String> {}
impl Turned for TurnOutput {
    fn limit_hit(&mut self) -> Option<&mut LimitHit> {
        self.limit_hit.as_mut()
    }
}

impl Contained {
    /// Wrap `inner`.
    pub(crate) fn new(inner: Box<dyn PluginEngine>) -> Self {
        Self {
            inner: Some(inner),
            crashed: String::new(),
            watch: None,
            budgets: HashMap::new(),
            health: None,
        }
    }

    /// Run `f`, a turn of `kind`, on the engine, or report that it is gone. A
    /// panic in `f` drops the engine and is reported as the crash. The watch
    /// says the turn is running for exactly as long as `f` is, and the health
    /// record says so too, for as long as the process could die inside it.
    fn guarded<T: Turned>(
        &mut self,
        kind: TurnKind,
        f: impl FnOnce(&mut dyn PluginEngine) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        let Some(engine) = self.inner.as_mut() else {
            return Err(EngineError::Crashed(self.crashed.clone()));
        };
        if let Some(h) = &self.health {
            if let Some(paused) = h.store.is_paused(&h.id) {
                h.store.name_paused(&h.id, &h.name);
                return Err(EngineError::Paused(h.store.paused_line(&h.id, &paused)));
            }
            h.store.begin_turn(&h.id, kind);
        }
        if let Some((watch, plugin)) = &self.watch {
            let budget = self
                .budgets
                .get(&kind)
                .copied()
                .unwrap_or_else(|| limits::budget(kind));
            watch.begin(plugin, kind, budget);
        }
        let began = Instant::now();
        let mut ran = catch_unwind(AssertUnwindSafe(|| f(engine.as_mut())));
        let elapsed = began.elapsed();
        if let Some((watch, _)) = &self.watch {
            watch.end();
        }
        let net_wait = engine.net_wait();
        match &mut ran {
            Ok(result) => {
                self.settle(kind, result, elapsed, net_wait);
            }
            Err(_) => {
                if let Some(h) = &self.health {
                    h.store.end_turn(&h.id, kind, Outcome::Crashed);
                }
            }
        }
        match ran {
            Ok(result) => result,
            Err(payload) => {
                self.crash(payload.as_ref());
                Err(EngineError::Crashed(self.crashed.clone()))
            }
        }
    }

    /// Close the turn in the health record and put what it decided on the
    /// limit the turn hit, so the line the user reads says where the plugin
    /// stands.
    fn settle<T: Turned>(
        &self,
        kind: TurnKind,
        result: &mut Result<T, EngineError>,
        elapsed: Duration,
        net_wait: Duration,
    ) {
        let Some(h) = &self.health else {
            return;
        };
        let hit = match result {
            Ok(turn) => turn.limit_hit(),
            Err(EngineError::Limit(hit)) => Some(hit),
            Err(_) => None,
        };
        let Some(hit) = hit else {
            h.store.end_turn(&h.id, kind, Outcome::Clean);
            return;
        };
        let mostly_net = net_wait.as_millis() * 100
            >= elapsed.as_millis() * u128::from(NET_WAIT_SHARE_PERCENT)
            && !net_wait.is_zero();
        let verdict = h
            .store
            .end_turn(&h.id, kind, Outcome::Stopped { mostly_net });
        h.store.name_paused(&h.id, &h.name);
        hit.note = match verdict {
            Verdict::Spared => "It spent most of that time waiting on the network, so it \
                                does not count against the plugin. A run that cannot \
                                finish in the time limit is discarded each time."
                .to_string(),
            Verdict::Strike { n } => format!(
                "Stopped {n} of {STRIKES_TO_PAUSE} times in a row: after {STRIKES_TO_PAUSE} \
                 it is paused."
            ),
            Verdict::Paused => format!(
                "Stopped too many times in a row, so it is paused. {}",
                h.store.resume_hint(&h.id)
            ),
            Verdict::Clean => String::new(),
        };
    }

    /// Remember what the panic said and drop the engine.
    fn crash(&mut self, payload: &(dyn std::any::Any + Send)) {
        self.crashed = panic_text(payload);
        tracing::error!("plugin engine panicked: {}", self.crashed);
        // A second panic while dropping a half-run engine must not escape
        // either.
        let engine = self.inner.take();
        let _ = catch_unwind(AssertUnwindSafe(move || drop(engine)));
    }

    /// A call that is not a turn and cannot fail: a crashed engine answers
    /// with `fallback`. It is not published, it is not plugin work.
    fn quiet<T>(&mut self, fallback: T, f: impl FnOnce(&mut dyn PluginEngine) -> T) -> T {
        let Some(engine) = self.inner.as_mut() else {
            return fallback;
        };
        match catch_unwind(AssertUnwindSafe(|| f(engine.as_mut()))) {
            Ok(value) => value,
            Err(payload) => {
                self.crash(payload.as_ref());
                fallback
            }
        }
    }
}

/// The text of a panic payload.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".to_string())
}

impl PluginEngine for Contained {
    fn load(&mut self, source: &str) -> Result<(), EngineError> {
        self.guarded(TurnKind::Activate, |e| e.load(source))
    }

    fn run_command(
        &mut self,
        id: &str,
        args: Option<&Value>,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<TurnOutput, EngineError> {
        self.guarded(TurnKind::Command, |e| {
            e.run_command(id, args, read_model, config)
        })
    }

    fn render_page_view(
        &mut self,
        page_type: &str,
        page: &Value,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<Option<String>, EngineError> {
        self.guarded(TurnKind::View, |e| {
            e.render_page_view(page_type, page, read_model, config)
        })
    }

    fn has_read_later_handler(&mut self) -> bool {
        self.quiet(false, |e| e.has_read_later_handler())
    }

    fn dispatch_read_later(
        &mut self,
        event: &Value,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<TurnOutput, EngineError> {
        self.guarded(TurnKind::Hook, |e| {
            e.dispatch_read_later(event, read_model, config)
        })
    }

    fn dispatch_op(
        &mut self,
        op: &LogOpView,
        read_model: &ReadModel,
        config: &Value,
    ) -> Result<TurnOutput, EngineError> {
        self.guarded(TurnKind::Hook, |e| e.dispatch_op(op, read_model, config))
    }

    fn set_network(&mut self, grant: NetGrant) {
        self.quiet((), |e| e.set_network(grant));
    }

    fn set_storage(&mut self, enabled: bool, kv: serde_json::Map<String, Value>) {
        self.quiet((), |e| e.set_storage(enabled, kv));
    }

    fn take_dirty_storage(&mut self) -> Option<serde_json::Map<String, Value>> {
        self.quiet(None, |e| e.take_dirty_storage())
    }

    fn set_secrets(&mut self, enabled: bool, service: String, store: Option<Rc<dyn SecretStore>>) {
        self.quiet((), |e| e.set_secrets(enabled, service, store));
    }

    fn set_assets_root(&mut self, root: Option<PathBuf>) {
        self.quiet((), |e| e.set_assets_root(root));
    }

    fn set_turn_budget(&mut self, kind: TurnKind, budget: Duration) {
        self.budgets.insert(kind, budget);
        self.quiet((), |e| e.set_turn_budget(kind, budget));
    }

    fn watch_turns(&mut self, watch: TurnWatch, plugin: String) {
        self.watch = Some((watch, plugin));
    }

    fn set_health(&mut self, link: HealthLink) {
        self.health = Some(link);
    }

    fn set_rejected(&mut self, entries_json: Rc<str>) {
        self.quiet((), |e| e.set_rejected(entries_json));
    }

    fn transform(
        &mut self,
        lang: &str,
        input: &str,
        config: &Value,
    ) -> Result<Option<String>, EngineError> {
        self.guarded(TurnKind::View, |e| e.transform(lang, input, config))
    }

    fn sync_push(&mut self, ops_jsonl: &str, config: &Value) -> Result<(), EngineError> {
        self.guarded(TurnKind::Hook, |e| e.sync_push(ops_jsonl, config))
    }

    fn sync_pull(&mut self, config: &Value) -> Result<Option<String>, EngineError> {
        self.guarded(TurnKind::Hook, |e| e.sync_pull(config))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::watch::{RunningTurn, TurnWatch};

    /// An engine that records what the watch said while its call ran, and can
    /// panic in it.
    struct Probe {
        watch: TurnWatch,
        seen: Rc<RefCell<Vec<Option<RunningTurn>>>>,
        panics: bool,
        /// The health file of the plugin, read while the call runs.
        marker: Option<(std::path::PathBuf, Rc<RefCell<Vec<String>>>)>,
    }

    impl Probe {
        fn look(&self) {
            self.seen.borrow_mut().push(self.watch.running());
            if let Some((path, saw)) = &self.marker {
                saw.borrow_mut()
                    .push(std::fs::read_to_string(path).unwrap_or_default());
            }
            if self.panics {
                panic!("probe panic");
            }
        }
    }

    impl PluginEngine for Probe {
        fn load(&mut self, _: &str) -> Result<(), EngineError> {
            self.look();
            Ok(())
        }
        fn run_command(
            &mut self,
            _: &str,
            _: Option<&Value>,
            _: &ReadModel,
            _: &Value,
        ) -> Result<TurnOutput, EngineError> {
            self.look();
            Ok(TurnOutput::default())
        }
        fn render_page_view(
            &mut self,
            _: &str,
            _: &Value,
            _: &ReadModel,
            _: &Value,
        ) -> Result<Option<String>, EngineError> {
            self.look();
            Ok(None)
        }
        fn has_read_later_handler(&mut self) -> bool {
            false
        }
        fn dispatch_read_later(
            &mut self,
            _: &Value,
            _: &ReadModel,
            _: &Value,
        ) -> Result<TurnOutput, EngineError> {
            self.look();
            Ok(TurnOutput::default())
        }
        fn dispatch_op(
            &mut self,
            _: &LogOpView,
            _: &ReadModel,
            _: &Value,
        ) -> Result<TurnOutput, EngineError> {
            self.look();
            Ok(TurnOutput::default())
        }
        fn set_network(&mut self, _: NetGrant) {}
        fn set_storage(&mut self, _: bool, _: serde_json::Map<String, Value>) {}
        fn take_dirty_storage(&mut self) -> Option<serde_json::Map<String, Value>> {
            None
        }
        fn set_secrets(&mut self, _: bool, _: String, _: Option<Rc<dyn SecretStore>>) {}
        fn transform(
            &mut self,
            _: &str,
            _: &str,
            _: &Value,
        ) -> Result<Option<String>, EngineError> {
            self.look();
            Ok(None)
        }
        fn sync_push(&mut self, _: &str, _: &Value) -> Result<(), EngineError> {
            self.look();
            Ok(())
        }
        fn sync_pull(&mut self, _: &Value) -> Result<Option<String>, EngineError> {
            self.look();
            Ok(None)
        }
    }

    fn contained(panics: bool) -> (Contained, TurnWatch, Rc<RefCell<Vec<Option<RunningTurn>>>>) {
        let watch = TurnWatch::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut c = Contained::new(Box::new(Probe {
            watch: watch.clone(),
            seen: seen.clone(),
            panics,
            marker: None,
        }));
        c.watch_turns(watch.clone(), "Probe (run.probe)".into());
        (c, watch, seen)
    }

    fn command(c: &mut Contained) -> Result<TurnOutput, EngineError> {
        c.run_command("go", None, &ReadModel::default(), &Value::Null)
    }

    #[test]
    fn a_turn_is_published_while_the_engine_runs_and_cleared_after() {
        let (mut c, watch, seen) = contained(false);
        c.set_turn_budget(TurnKind::Command, Duration::from_secs(7));

        command(&mut c).unwrap();

        let during = seen.borrow()[0].clone().expect("running during the call");
        assert_eq!(during.plugin, "Probe (run.probe)");
        assert_eq!(during.kind, TurnKind::Command);
        assert_eq!(
            during.budget,
            Duration::from_secs(7),
            "the budget the engine applies"
        );
        assert_eq!(watch.running(), None, "cleared after");
    }

    #[test]
    fn a_turn_without_an_override_publishes_the_default_budget() {
        let (mut c, _watch, seen) = contained(false);

        c.transform("x", "y", &Value::Null).unwrap();

        let during = seen.borrow()[0].clone().unwrap();
        assert_eq!(during.kind, TurnKind::View);
        assert_eq!(during.budget, crate::limits::budget(TurnKind::View));
    }

    #[test]
    fn each_entry_point_publishes_its_own_kind() {
        let (mut c, _watch, seen) = contained(false);
        let model = ReadModel::default();
        let op = LogOpView {
            kind: "Edit".into(),
            node: "n".into(),
            text: None,
            todo: None,
        };

        c.load("").unwrap();
        c.render_page_view("t", &Value::Null, &model, &Value::Null)
            .unwrap();
        c.dispatch_read_later(&Value::Null, &model, &Value::Null)
            .unwrap();
        c.dispatch_op(&op, &model, &Value::Null).unwrap();
        c.sync_push("", &Value::Null).unwrap();
        c.sync_pull(&Value::Null).unwrap();

        let kinds: Vec<_> = seen
            .borrow()
            .iter()
            .map(|r| r.clone().unwrap().kind)
            .collect();
        assert_eq!(
            kinds,
            [
                TurnKind::Activate,
                TurnKind::View,
                TurnKind::Hook,
                TurnKind::Hook,
                TurnKind::Hook,
                TurnKind::Hook
            ]
        );
    }

    #[test]
    fn the_turn_marker_is_on_disk_while_the_engine_runs_and_gone_after() {
        use crate::health::{HealthLink, HealthStore};
        let tmp = tempfile::tempdir().unwrap();
        let store = HealthStore::open(Some(tmp.path().to_path_buf()));
        let saw = Rc::new(RefCell::new(Vec::new()));
        let mut c = Contained::new(Box::new(Probe {
            watch: TurnWatch::new(),
            seen: Rc::new(RefCell::new(Vec::new())),
            panics: false,
            marker: Some((tmp.path().join("run.probe.json"), saw.clone())),
        }));
        c.set_health(HealthLink {
            store,
            id: "run.probe".into(),
            name: "Probe".into(),
        });

        command(&mut c).unwrap();

        let during = saw.borrow()[0].clone();
        assert!(
            during.contains("\"in_turn\":{\"kind\":\"command\""),
            "{during}"
        );
        let after = std::fs::read_to_string(tmp.path().join("run.probe.json")).unwrap();
        assert!(after.contains("\"in_turn\":null"), "{after}");
    }

    #[test]
    fn a_panicking_turn_still_clears_the_watch() {
        let (mut c, watch, _seen) = contained(true);

        let err = command(&mut c).unwrap_err();

        assert!(matches!(err, EngineError::Crashed(_)));
        assert_eq!(watch.running(), None, "a crashed turn is not running");
        assert!(watch.last_end().is_some());
    }
}
