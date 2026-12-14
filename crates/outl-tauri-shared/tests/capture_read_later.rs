//! The capture drain and read-later links: the drain never waits on a
//! fetch, a file goes only after `Handled` or `Fallback`, and every way a
//! worker can fail leaves the file where the next drain finds it.
//!
//! The plugin thread is replaced by a `ReadLaterHandler` the test steers,
//! which is the seam `outl_tauri_shared::read_later` exists to provide.

use std::fs;
use std::sync::mpsc;
use std::time::Duration;

use outl_actions::capture::{write_capture, write_read_later};
use outl_plugins::ReadLaterVerdict;

mod read_later_support;
use read_later_support::*;

#[test]
fn a_host_without_jobs_lands_the_link_as_the_line_it_is() {
    let (_tmp, host, _woke) = host(None);
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    let out = drain(&host);

    assert_eq!(out.landed, 1);
    assert_eq!(files_in(&inbox_of(&host)), 0);
    assert!(projected(&host.root, URL));
}

#[test]
fn no_handler_means_the_line_lands_in_the_same_drain() {
    let fake = Fake::new(Some(false), false, vec![]);
    let (_tmp, host, _woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    let out = drain(&host);

    assert_eq!(out.landed, 1, "exactly the drain as it was");
    assert_eq!(out.skipped, 0);
    assert_eq!(files_in(&inbox_of(&host)), 0);
    assert_eq!(fake.deliveries(), 0, "nothing was fetched or delivered");
}

#[test]
fn a_line_capture_never_asks_the_handler() {
    let fake = Fake::new(Some(true), true, vec![]);
    let (_tmp, host, _woke) = host(Some(fake.clone()));
    write_capture(&inbox_of(&host), "just a thought", "cli", now_ms()).unwrap();

    let out = drain(&host);

    assert_eq!(out.landed, 1);
    assert_eq!(fake.deliveries(), 0);
}

#[test]
fn the_drain_returns_while_the_fetch_is_still_running_and_the_file_stays() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::Verdict(ReadLaterVerdict::Handled)],
    );
    let (release, hold) = mpsc::channel();
    *fake.hold.lock() = Some(hold);
    let (_tmp, host, woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    let first = drain(&host);
    assert_eq!(
        (first.landed, first.skipped),
        (0, 1),
        "in flight is pending"
    );
    assert_eq!(files_in(&inbox_of(&host)), 1);

    wait_for("the worker to reach the handler", || fake.deliveries() == 1);
    let second = drain(&host);
    assert_eq!((second.landed, second.skipped), (0, 1));
    assert_eq!(
        fake.deliveries(),
        1,
        "one worker per capture, not per drain"
    );

    release.send(()).unwrap();
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    let third = drain(&host);
    assert_eq!((third.landed, third.skipped), (1, 0));
    assert_eq!(files_in(&inbox_of(&host)), 0, "deleted after Handled");
    assert!(
        !projected(&host.root, URL),
        "a handled link lands no journal line"
    );
    let event = fake.delivered.lock()[0].clone();
    assert_eq!(event.url, URL);
    assert!(
        event.error.is_some(),
        "the refused fetch is reported to the plugin"
    );
    assert!(!event.capture_id.is_empty());
}

#[test]
fn a_fallback_verdict_lands_the_line_then_deletes_the_file() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::Verdict(ReadLaterVerdict::Fallback)],
    );
    let (_tmp, host, woke) = host(Some(fake));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    assert_eq!(drain(&host).landed, 0);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    let out = drain(&host);

    assert_eq!(out.landed, 1);
    assert_eq!(out.page_ids.len(), 1);
    assert_eq!(files_in(&inbox_of(&host)), 0);
    assert!(projected(&host.root, URL));
}

#[test]
fn a_handler_that_is_not_known_yet_is_asked_on_the_worker_not_the_drain() {
    // `handles_cached` is `None` (the plugin host has not loaded): the
    // drain cannot say no, so it queues, and the worker finds out.
    let fake = Fake::new(None, false, vec![]);
    let (_tmp, host, woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    assert_eq!(drain(&host).skipped, 1);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    let out = drain(&host);

    assert_eq!(out.landed, 1, "no handler after all: the line lands");
    assert_eq!(files_in(&inbox_of(&host)), 0);
    assert_eq!(fake.deliveries(), 0, "and nothing was fetched for it");
}

#[test]
fn a_failed_delivery_keeps_the_file_and_the_next_drain_retries() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::Fail, Step::Verdict(ReadLaterVerdict::Handled)],
    );
    let (_tmp, host, woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    drain(&host);
    wait_for("the first attempt", || fake.deliveries() == 1);
    // A failure records nothing, so it must not wake the webview into a loop.
    assert!(woke.recv_timeout(Duration::from_millis(100)).is_err());
    assert_eq!(files_in(&inbox_of(&host)), 1);

    // Any of these drains may be the one that consumes the verdict, so
    // count what they land rather than assuming which one did.
    let mut landed = 0;
    wait_for("the retry to start", || {
        landed += drain(&host).landed;
        fake.deliveries() == 2
    });
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    landed += drain(&host).landed;
    assert_eq!(landed, 1);
    assert_eq!(files_in(&inbox_of(&host)), 0);
}

#[test]
fn a_panicking_worker_keeps_the_file_and_does_not_strand_the_job() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::Panic, Step::Verdict(ReadLaterVerdict::Fallback)],
    );
    let (_tmp, host, woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    drain(&host);
    wait_for("the panicking attempt", || fake.deliveries() == 1);
    assert_eq!(files_in(&inbox_of(&host)), 1, "never lost");

    // Any of these drains may be the one that consumes the verdict, so
    // count what they land rather than assuming which one did.
    let mut landed = 0;
    wait_for("the retry to start", || {
        landed += drain(&host).landed;
        fake.deliveries() == 2
    });
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    landed += drain(&host).landed;
    assert_eq!(landed, 1);
    assert!(projected(&host.root, URL));
}

#[test]
fn a_verdict_for_a_file_that_vanished_is_forgotten() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![
            Step::Verdict(ReadLaterVerdict::Handled),
            Step::Verdict(ReadLaterVerdict::Fallback),
        ],
    );
    let (_tmp, host, woke) = host(Some(fake.clone()));
    let first = write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    drain(&host);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    fs::remove_file(&first).unwrap(); // deleted by hand before the drain consumed it
    assert_eq!(drain(&host).landed, 0);

    // A new capture is a new file with its own verdict, not the stale one.
    write_read_later(&inbox_of(&host), URL, "share", now_ms() + 1).unwrap();
    drain(&host);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    assert_eq!(drain(&host).landed, 1);
    assert!(projected(&host.root, URL), "the second capture fell back");
}

#[cfg(unix)]
#[test]
fn a_handled_capture_whose_delete_failed_is_not_delivered_again() {
    use std::os::unix::fs::PermissionsExt;

    let fake = Fake::new(
        Some(true),
        true,
        vec![
            Step::Verdict(ReadLaterVerdict::Handled),
            Step::Verdict(ReadLaterVerdict::Handled),
        ],
    );
    let (_tmp, host, woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();
    drain(&host);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");

    // A read-only inbox makes the delete after `Handled` fail.
    let inbox = inbox_of(&host);
    fs::set_permissions(&inbox, fs::Permissions::from_mode(0o555)).unwrap();
    drain(&host);
    let kept = files_in(&inbox);
    fs::set_permissions(&inbox, fs::Permissions::from_mode(0o755)).unwrap();
    if kept == 0 {
        return; // running as a user the mode does not bind: nothing to observe
    }

    drain(&host);
    assert_eq!(files_in(&inbox), 0, "the next drain deletes it");
    assert_eq!(fake.deliveries(), 1, "the capture was delivered once");
}
