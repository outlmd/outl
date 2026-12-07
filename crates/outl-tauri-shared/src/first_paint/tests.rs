//! Tests for [`super::FirstPaintGate`]: the queue, the deadline and the
//! early release a background window asks for.

use super::*;
use std::sync::mpsc;

/// How long a test waits for the gate's worker thread. Generous: it
/// bounds a hang, it is not a measurement.
const WAIT: Duration = Duration::from_secs(5);

#[test]
fn a_queued_job_waits_for_the_painted_signal() {
    let gate = FirstPaintGate::new();
    let (tx, rx) = mpsc::channel();
    gate.on_open("test", move || {
        let _ = tx.send(());
    });
    assert!(
        rx.try_recv().is_err(),
        "the job ran before anything opened the gate"
    );
    gate.painted();
    assert!(rx.recv_timeout(WAIT).is_ok(), "the job never ran");
}

/// The property the whole module exists for: an unreported frame
/// must not be able to cancel sync, only delay it.
#[test]
fn the_deadline_opens_a_gate_the_client_never_signals() {
    let gate = FirstPaintGate::new();
    let (tx, rx) = mpsc::channel();
    gate.on_open("test", move || {
        let _ = tx.send(());
    });
    gate.arm_deadline(Duration::from_millis(10));
    assert!(
        rx.recv_timeout(WAIT).is_ok(),
        "the deadline did not open the gate"
    );
}

#[test]
fn a_job_queued_after_the_gate_opened_runs_immediately() {
    let gate = FirstPaintGate::new();
    gate.painted();
    let (tx, rx) = mpsc::channel();
    gate.on_open("late", move || {
        let _ = tx.send(());
    });
    assert!(
        rx.recv_timeout(WAIT).is_ok(),
        "a late job was queued onto an open gate and never ran"
    );
}

/// **The ordering the clients actually use.** Both register their
/// jobs after the workspace open returns, and on a workspace slow
/// enough to need the gate the deadline has already fired by then —
/// so every job lands on an open gate. They still have to run one
/// at a time, in order, or they contend for the workspace mutex,
/// which is the stall the gate exists to remove.
#[test]
fn jobs_registered_after_the_gate_opened_still_run_one_at_a_time() {
    let gate = FirstPaintGate::new();
    gate.painted();

    let live = Arc::new(AtomicBool::new(false));
    let overlapped = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();

    for label in ["a", "b", "c", "d"] {
        let live = Arc::clone(&live);
        let overlapped = Arc::clone(&overlapped);
        let done = tx.clone();
        gate.on_open(label, move || {
            if live.swap(true, Ordering::SeqCst) {
                overlapped.store(true, Ordering::SeqCst);
            }
            std::thread::sleep(Duration::from_millis(20));
            live.store(false, Ordering::SeqCst);
            let _ = done.send(label);
        });
    }
    drop(tx);

    let order: Vec<&str> = (0..4)
        .map(|_| rx.recv_timeout(WAIT).expect("every job runs"))
        .collect();
    assert_eq!(order, ["a", "b", "c", "d"], "registration order lost");
    assert!(
        !overlapped.load(Ordering::SeqCst),
        "two deferred jobs ran at once; they contend for the workspace lock"
    );
}

/// The mixed case: some queued before the open, some after. All of
/// them share the one worker, seeded-first.
#[test]
fn jobs_queued_before_and_after_the_open_share_one_order() {
    let gate = FirstPaintGate::new();
    let (tx, rx) = mpsc::channel();
    for label in ["early-1", "early-2"] {
        let done = tx.clone();
        gate.on_open(label, move || {
            let _ = done.send(label);
        });
    }
    gate.painted();
    for label in ["late-1", "late-2"] {
        let done = tx.clone();
        gate.on_open(label, move || {
            let _ = done.send(label);
        });
    }
    drop(tx);

    let order: Vec<&str> = (0..4)
        .map(|_| rx.recv_timeout(WAIT).expect("every job runs"))
        .collect();
    assert_eq!(order, ["early-1", "early-2", "late-1", "late-2"]);
}

#[test]
fn opening_twice_does_not_run_the_queue_twice() {
    let gate = FirstPaintGate::new();
    let (tx, rx) = mpsc::channel();
    gate.on_open("test", move || {
        let _ = tx.send(());
    });
    gate.painted();
    gate.painted();
    assert!(rx.recv_timeout(WAIT).is_ok());
    assert!(
        rx.recv_timeout(Duration::from_millis(200)).is_err(),
        "the queue ran a second time"
    );
}

#[test]
fn the_deadline_does_not_re_open_after_a_painted_frame() {
    let gate = FirstPaintGate::new();
    let (tx, rx) = mpsc::channel();
    gate.on_open("test", move || {
        let _ = tx.send(());
    });
    gate.arm_deadline(Duration::from_millis(10));
    gate.painted();
    assert!(rx.recv_timeout(WAIT).is_ok());
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "the deadline re-ran the queue after the client opened it"
    );
}

/// The three jobs the mobile client registers, in its order: the sync
/// start (expeditable), then the two that must wait for the paint.
/// Each reports its label on `done`.
fn register_the_boot_jobs(gate: &Arc<FirstPaintGate>, done: &mpsc::Sender<&'static str>) {
    let tx = done.clone();
    gate.on_open_or_expedite("iroh", move || {
        let _ = tx.send("iroh");
    });
    let tx = done.clone();
    gate.on_open("snapshot_refresh", move || {
        let _ = tx.send("snapshot_refresh");
    });
    let tx = done.clone();
    gate.on_open("orphan_reconcile", move || {
        let _ = tx.send("orphan_reconcile");
    });
}

fn drain(rx: &mpsc::Receiver<&'static str>, n: usize) -> Vec<&'static str> {
    (0..n)
        .map(|_| rx.recv_timeout(WAIT).expect("every job runs"))
        .collect()
}

/// **The foreground launch is unchanged.** With nobody asking early,
/// the expeditable job is an ordinary `on_open` job: it waits for the
/// paint, runs once, and keeps its place in registration order.
#[test]
fn foreground_ordering_is_unchanged() {
    let gate = FirstPaintGate::new();
    let (tx, rx) = mpsc::channel();
    register_the_boot_jobs(&gate, &tx);

    std::thread::sleep(Duration::from_millis(50));
    assert!(
        rx.try_recv().is_err(),
        "a job ran with no paint, no deadline and no request"
    );

    gate.painted();
    assert_eq!(
        drain(&rx, 3),
        ["iroh", "snapshot_refresh", "orphan_reconcile"]
    );
    assert!(
        rx.recv_timeout(Duration::from_millis(200)).is_err(),
        "a job ran twice"
    );
}

/// Same ordering when the deadline, not the paint, opens the gate.
#[test]
fn foreground_ordering_is_unchanged_on_the_deadline() {
    let gate = FirstPaintGate::new();
    let (tx, rx) = mpsc::channel();
    register_the_boot_jobs(&gate, &tx);
    gate.arm_deadline(Duration::from_millis(10));
    assert_eq!(
        drain(&rx, 3),
        ["iroh", "snapshot_refresh", "orphan_reconcile"]
    );
}

/// A background window may release the sync start and nothing else:
/// the snapshot refresh and the orphan sweep are not needed to sync,
/// and both would contend with the open for memory and the workspace
/// lock.
#[test]
fn expedite_releases_only_the_expeditable_job() {
    let gate = FirstPaintGate::new();
    let (tx, rx) = mpsc::channel();
    register_the_boot_jobs(&gate, &tx);

    assert_eq!(gate.expedite(), Expedite::Released);
    // Inline: it has run by the time `expedite` returned.
    assert_eq!(rx.try_recv(), Ok("iroh"));
    assert!(
        rx.recv_timeout(Duration::from_millis(200)).is_err(),
        "expedite released a job that waits for the paint"
    );

    gate.painted();
    assert_eq!(drain(&rx, 2), ["snapshot_refresh", "orphan_reconcile"]);
    assert!(
        rx.recv_timeout(Duration::from_millis(200)).is_err(),
        "the paint ran the expedited job a second time"
    );
}

/// The case a cold background launch is in: the request lands while
/// the workspace is still opening, so the job is not registered yet.
/// It must run when it registers (after the open, never during it),
/// and without a paint.
#[test]
fn an_expedite_before_registration_runs_at_registration() {
    let gate = FirstPaintGate::new();
    assert_eq!(gate.expedite(), Expedite::Pending);

    let (tx, rx) = mpsc::channel();
    register_the_boot_jobs(&gate, &tx);
    assert_eq!(rx.try_recv(), Ok("iroh"), "the remembered request was lost");
    assert!(
        rx.recv_timeout(Duration::from_millis(200)).is_err(),
        "a remembered request released a job that waits for the paint"
    );

    gate.painted();
    assert_eq!(drain(&rx, 2), ["snapshot_refresh", "orphan_reconcile"]);
    assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
}

/// Exactly once, in every order the three triggers can arrive in.
#[test]
fn exactly_once_across_expedite_paint_and_deadline() {
    // Request first, then the paint and the deadline.
    let gate = FirstPaintGate::new();
    let (tx, rx) = mpsc::channel();
    gate.on_open_or_expedite("iroh", move || {
        let _ = tx.send("iroh");
    });
    assert_eq!(gate.expedite(), Expedite::Released);
    assert_eq!(gate.expedite(), Expedite::AlreadyRan);
    gate.arm_deadline(Duration::from_millis(10));
    gate.painted();
    assert_eq!(rx.recv_timeout(WAIT), Ok("iroh"));
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "the job ran again after the request"
    );

    // Paint first: a later request has nothing to release.
    let gate = FirstPaintGate::new();
    let (tx, rx) = mpsc::channel();
    gate.on_open_or_expedite("iroh", move || {
        let _ = tx.send("iroh");
    });
    gate.painted();
    assert_eq!(rx.recv_timeout(WAIT), Ok("iroh"));
    assert_eq!(gate.expedite(), Expedite::AlreadyRan);
    assert!(
        rx.recv_timeout(Duration::from_millis(200)).is_err(),
        "the request re-ran a job the paint had run"
    );
}

/// A request racing the paint from several threads still runs the job
/// once. This is the `take()` on the shared slot being the guarantee.
#[test]
fn racing_requests_and_the_paint_run_the_job_once() {
    let gate = FirstPaintGate::new();
    let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = Arc::clone(&runs);
    gate.on_open_or_expedite("iroh", move || {
        counted.fetch_add(1, Ordering::SeqCst);
    });

    let threads: Vec<_> = (0..8)
        .map(|i| {
            let gate = Arc::clone(&gate);
            std::thread::spawn(move || {
                if i == 0 {
                    gate.painted();
                } else {
                    let _ = gate.expedite();
                }
            })
        })
        .collect();
    for t in threads {
        t.join().expect("thread");
    }
    // Let the gate's worker drain the wrapper that lost the race.
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

/// A job that panics inline must not unwind into whoever asked: that
/// caller can be a C entry point.
#[test]
fn a_panicking_expedited_job_does_not_unwind_into_the_caller() {
    let gate = FirstPaintGate::new();
    gate.on_open_or_expedite("boom", || panic!("expected by this test"));
    assert_eq!(gate.expedite(), Expedite::Released);
}
