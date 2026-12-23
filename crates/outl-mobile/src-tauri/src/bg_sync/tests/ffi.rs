//! The helpers behind the exported symbols, and the Android entry.
//!
//! Each `outl_ios_*` / `Java_..._NativeSync_*` export is one call into a
//! function tested here.

use super::super::resume::sync_resumed;
use super::*;

#[test]
fn guarded_answers_the_failure_value_instead_of_unwinding() {
    assert_eq!(guarded(-1, || panic!("boom")), -1);
    assert_eq!(guarded(-1, || 7), 7);
}

/// A panic inside the run is a failure code and a closed record, never an
/// unwind and never a success.
#[test]
fn a_panicking_window_is_a_failure_code_and_a_closed_record() {
    let fake = Fake::default();
    fake.0.panics.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let dir = tempfile::tempdir().expect("tempdir");
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    bg.log().set_dir(dir.path().to_path_buf());

    let window = ffi_window_begin(&bg, 0);
    let code = ffi_window_run(&bg, window, 1);
    assert_eq!(code, BgOutcome::TransportNotReady.code());
    let recorded = window_log::read(dir.path());
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].outcome, BgOutcome::TransportNotReady);
    assert_eq!(recorded[0].peers_reached, None);
}

/// An id Rust never issued still runs the pass, and records nothing.
#[test]
fn an_unknown_window_id_runs_the_pass_and_records_nothing() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(0);
    let dir = tempfile::tempdir().expect("tempdir");
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    bg.log().set_dir(dir.path().to_path_buf());

    for window in [0, 9_999] {
        let code = ffi_window_run(&bg, window, 1);
        assert_eq!(code, BgOutcome::NothingPending.code());
    }
    ffi_window_expired(&bg, 9_999);
    assert!(window_log::read(dir.path()).is_empty());
}

/// begin, run and the file, end to end through the helpers the C ABI wraps.
#[test]
fn a_window_is_recorded_from_begin_to_run() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let dir = tempfile::tempdir().expect("tempdir");
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    bg.log().set_dir(dir.path().to_path_buf());

    let window = ffi_window_begin(&bg, 1);
    assert_ne!(window, 0);
    assert_eq!(ffi_window_run(&bg, window, 5), BgOutcome::Synced.code());
    let recorded = window_log::read(dir.path());
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].kind, WindowKind::Processing);
    assert_eq!(recorded[0].outcome, BgOutcome::Synced);
    assert_eq!(recorded[0].ops_received, Some(12));
    assert!(!recorded[0].started_transport);
}

/// An expiry that lands while the run is still going records the transport
/// start the run had already asked for.
#[test]
fn an_expired_window_still_says_it_started_the_transport() {
    let fake = Fake::default();
    let root = workspace_with_peers(1);
    let dir = tempfile::tempdir().expect("tempdir");
    // Registered, asked to start, and never comes up.
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    bg.log().set_dir(dir.path().to_path_buf());
    let window = ffi_window_begin(&bg, 0);

    std::thread::scope(|scope| {
        let run = scope.spawn(|| ffi_window_run(&bg, window, 1));
        std::thread::sleep(Duration::from_millis(400));
        ffi_window_expired(&bg, window);
        assert_eq!(
            run.join().expect("run"),
            BgOutcome::TransportNotReady.code()
        );
    });
    let recorded = window_log::read(dir.path());
    assert_eq!(recorded.len(), 1, "the late return adds nothing");
    assert_eq!(recorded[0].outcome, BgOutcome::Expired);
    assert!(recorded[0].started_transport);
    assert_eq!(recorded[0].ops_received, None);
}

/// Android's whole entry: no wait, kind `android`, true only for success.
#[test]
fn android_reports_true_only_for_an_up_to_date_outcome() {
    let cold = BgSync::new();
    let started = Instant::now();
    assert!(
        !android_background_sync(&cold),
        "a cold process: no transport"
    );
    assert!(started.elapsed() < Duration::from_millis(500));

    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let dir = tempfile::tempdir().expect("tempdir");
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    bg.log().set_dir(dir.path().to_path_buf());
    assert!(android_background_sync(&bg));
    assert_eq!(window_log::read(dir.path())[0].kind, WindowKind::Android);
    assert_eq!(android_peer_count(&bg), 1);
}

/// The foreground return reaches the transport once, and is not a window: it
/// asks for no start and records nothing.
#[test]
fn sync_resumed_signals_a_registered_transport_once() {
    let fake = Fake::default();
    let root = workspace_with_peers(1);
    let dir = tempfile::tempdir().expect("tempdir");
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&asked);
    let bg = registered(
        &fake,
        root.path(),
        Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            true
        }),
    );
    bg.log().set_dir(dir.path().to_path_buf());

    sync_resumed(&bg);

    assert_eq!(fake.0.resumes.load(Ordering::SeqCst), 1);
    assert_eq!(asked.load(Ordering::SeqCst), 0, "no start request");
    assert!(window_log::read(dir.path()).is_empty(), "no window record");
}

#[test]
fn sync_resumed_does_nothing_while_pending_or_disabled() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bg = BgSync::new();
    bg.log().set_dir(dir.path().to_path_buf());
    sync_resumed(&bg);
    assert!(bg.is_pending());

    // A slot that was filled and then disabled: the old handle is not used.
    let fake = Fake::default();
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    bg.log().set_dir(dir.path().to_path_buf());
    bg.mark_disabled(DisableReason::Config);
    sync_resumed(&bg);

    assert_eq!(fake.0.resumes.load(Ordering::SeqCst), 0);
    assert!(window_log::read(dir.path()).is_empty());
}

#[test]
fn sync_resumed_survives_a_panicking_transport() {
    let fake = Fake::default();
    fake.0.panics.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));

    sync_resumed(&bg);

    assert_eq!(
        fake.0.resumes.load(Ordering::SeqCst),
        1,
        "the call was made"
    );
}
