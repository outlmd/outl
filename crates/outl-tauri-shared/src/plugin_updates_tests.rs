use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;

use super::*;

const H: u64 = 60 * 60 * 1000;
const PATIENCE: Duration = Duration::from_secs(5);

fn update(id: &str, new_permissions: &[&str]) -> PluginUpdate {
    PluginUpdate {
        id: id.into(),
        name: id.to_uppercase(),
        installed: "0.1.0".into(),
        latest: "0.2.0".into(),
        new_permissions: new_permissions.iter().map(|p| (*p).into()).collect(),
    }
}

/// Hooks over a fixed answer, counting what the round asked and applied.
struct Probe {
    fetched: Arc<AtomicUsize>,
    applied: Arc<Mutex<Vec<String>>>,
    auto: Arc<AtomicBool>,
    open: Arc<AtomicBool>,
}

fn probe(answer: Result<Vec<PluginUpdate>, String>) -> (Hooks, Probe) {
    let p = Probe {
        fetched: Arc::default(),
        applied: Arc::default(),
        auto: Arc::default(),
        open: Arc::new(AtomicBool::new(true)),
    };
    let (fetched, applied, auto, open) = (
        p.fetched.clone(),
        p.applied.clone(),
        p.auto.clone(),
        p.open.clone(),
    );
    let hooks = Hooks {
        workspace_open: Box::new(move || open.load(Ordering::SeqCst)),
        fetch: Box::new(move || {
            fetched.fetch_add(1, Ordering::SeqCst);
            answer.clone()
        }),
        auto_update: Box::new(move || auto.load(Ordering::SeqCst)),
        apply: Box::new(move |u| {
            applied.lock().push(u.id.clone());
            Ok(UpdateOutcome::Updated {
                name: u.name.clone(),
                version: u.latest.clone(),
            })
        }),
    };
    (hooks, p)
}

#[test]
fn a_round_asks_once_per_day_and_not_before() {
    let (hooks, p) = probe(Ok(vec![update("a", &[])]));
    let mut schedule = UpdateSchedule::new();

    assert!(round(&mut schedule, 0, &hooks).is_some());
    assert!(round(&mut schedule, 23 * H, &hooks).is_none());
    assert!(round(&mut schedule, 24 * H, &hooks).is_some());
    assert_eq!(p.fetched.load(Ordering::SeqCst), 2);
}

#[test]
fn a_failed_check_is_tried_again_in_an_hour() {
    let (hooks, p) = probe(Err("offline".into()));
    let mut schedule = UpdateSchedule::new();

    assert_eq!(
        round(&mut schedule, 0, &hooks).unwrap().unwrap_err(),
        "offline"
    );
    assert!(round(&mut schedule, H - 1, &hooks).is_none());
    assert!(round(&mut schedule, H, &hooks).is_some());
    assert_eq!(p.fetched.load(Ordering::SeqCst), 2);
}

#[test]
fn a_round_applies_nothing_while_auto_update_is_off() {
    let (hooks, p) = probe(Ok(vec![update("a", &[])]));
    let report = round(&mut UpdateSchedule::new(), 0, &hooks)
        .unwrap()
        .unwrap();
    assert_eq!(report.remaining, vec![update("a", &[])]);
    assert!(p.applied.lock().is_empty());
}

#[test]
fn a_round_never_applies_an_update_that_asks_for_permissions() {
    let (hooks, p) = probe(Ok(vec![update("a", &[]), update("b", &["secrets"])]));
    p.auto.store(true, Ordering::SeqCst);
    let report = round(&mut UpdateSchedule::new(), 0, &hooks)
        .unwrap()
        .unwrap();
    assert_eq!(*p.applied.lock(), vec!["a"]);
    assert_eq!(report.remaining, vec![update("b", &["secrets"])]);
}

fn next(rx: &Receiver<Emit>) -> Emit {
    rx.recv_timeout(PATIENCE).expect("the watcher emitted")
}

fn watch(hooks: Hooks) -> (PluginUpdateWatcher, Receiver<Emit>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let sink: Sink = Arc::new(move |e| {
        let _ = tx.lock().send(e);
    });
    // The hourly wake is far away: only a recheck starts a round here.
    let watcher = PluginUpdateWatcher::spawn_with(hooks, sink, Duration::from_secs(3600));
    (watcher, rx)
}

#[test]
fn the_watcher_checks_at_start_and_emits_the_list() {
    let (hooks, _p) = probe(Ok(vec![update("a", &["secrets"])]));
    let (_watcher, rx) = watch(hooks);
    assert_eq!(next(&rx), Emit::Updates(vec![update("a", &["secrets"])]));
}

#[test]
fn an_auto_update_leaves_the_list_and_says_so() {
    let (hooks, p) = probe(Ok(vec![update("a", &[])]));
    p.auto.store(true, Ordering::SeqCst);
    let (_watcher, rx) = watch(hooks);

    assert_eq!(next(&rx), Emit::Updates(vec![]));
    let Emit::Notice(notice) = next(&rx) else {
        panic!("a notice follows the list");
    };
    assert_eq!(notice.notifications, vec!["A updated to 0.2.0"]);
    assert!(notice.errors.is_empty());
}

#[test]
fn nothing_is_asked_while_no_workspace_is_open_and_a_recheck_finds_it_open() {
    let (hooks, p) = probe(Ok(vec![update("a", &[])]));
    p.open.store(false, Ordering::SeqCst);
    let (watcher, rx) = watch(hooks);

    // Let the start-up round go by with no workspace.
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(p.fetched.load(Ordering::SeqCst), 0);
    assert!(rx.try_recv().is_err());

    p.open.store(true, Ordering::SeqCst);
    watcher.recheck();
    assert_eq!(next(&rx), Emit::Updates(vec![update("a", &[])]));
}

#[test]
fn a_recheck_asks_again_before_the_day_is_over() {
    let (hooks, p) = probe(Ok(vec![]));
    let (watcher, rx) = watch(hooks);
    assert_eq!(next(&rx), Emit::Updates(vec![]));

    watcher.recheck();
    assert_eq!(next(&rx), Emit::Updates(vec![]));
    assert_eq!(p.fetched.load(Ordering::SeqCst), 2);
}

#[test]
fn record_stores_and_emits_and_forget_drops_one_id() {
    let (hooks, p) = probe(Ok(vec![]));
    let (watcher, rx) = watch(hooks);
    assert_eq!(next(&rx), Emit::Updates(vec![]));
    let _ = p;

    watcher.record(vec![update("a", &[]), update("b", &[])]);
    assert_eq!(
        next(&rx),
        Emit::Updates(vec![update("a", &[]), update("b", &[])])
    );
    watcher.forget("a");
    assert_eq!(next(&rx), Emit::Updates(vec![update("b", &[])]));
}

#[test]
fn a_failed_apply_is_tried_again_in_an_hour() {
    let (mut hooks, p) = probe(Ok(vec![update("a", &[])]));
    p.auto.store(true, Ordering::SeqCst);
    hooks.apply = Box::new(|_| Err("disk full".into()));
    let mut schedule = UpdateSchedule::new();

    assert!(round(&mut schedule, 0, &hooks).is_some());
    assert!(round(&mut schedule, H - 1, &hooks).is_none());
    assert!(round(&mut schedule, H, &hooks).is_some());
}

#[test]
fn a_round_that_fetched_before_a_manual_update_does_not_bring_it_back() {
    let state: Shared = Arc::default();
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let sink: Sink = Arc::new(move |e| {
        let _ = tx.lock().send(e);
    });
    let started = state.lock().generation;
    // The manual update lands while the round is still asking the registry.
    {
        let mut s = state.lock();
        s.generation += 1;
        let g = s.generation;
        s.forgotten.push((g, "a".into()));
    }
    let report = CycleReport {
        remaining: vec![update("a", &[]), update("b", &[])],
        updated: vec![],
        failed: vec![],
    };
    publish(&state, &sink, started, Ok(report));
    assert_eq!(next(&rx), Emit::Updates(vec![update("b", &[])]));
    assert_eq!(state.lock().list, vec![update("b", &[])]);
}

#[test]
fn the_list_is_cleared_when_the_workspace_closes() {
    let (hooks, p) = probe(Ok(vec![update("a", &[])]));
    let (watcher, rx) = watch(hooks);
    assert_eq!(next(&rx), Emit::Updates(vec![update("a", &[])]));

    p.open.store(false, Ordering::SeqCst);
    watcher.recheck();
    assert_eq!(next(&rx), Emit::Updates(vec![]));
}

#[test]
fn dropping_the_last_handle_stops_the_thread() {
    let (mut hooks, _p) = probe(Ok(vec![]));
    let alive = Arc::new(());
    let held = Arc::clone(&alive);
    hooks.workspace_open = Box::new(move || Arc::strong_count(&held) > 0);
    let (watcher, rx) = watch(hooks);
    assert_eq!(next(&rx), Emit::Updates(vec![]));
    assert_eq!(Arc::strong_count(&alive), 2);

    drop(watcher);
    let deadline = std::time::Instant::now() + PATIENCE;
    while Arc::strong_count(&alive) > 1 {
        assert!(
            std::time::Instant::now() < deadline,
            "the thread kept running"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
