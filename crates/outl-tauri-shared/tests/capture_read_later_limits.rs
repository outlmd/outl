//! What bounds a read-later capture: three failed deliveries turn the link
//! into its line (and the count outlives a restart), and a declined capture
//! removes the article `prepare` stored unless something still holds it.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use outl_actions::capture::{read_later_attempts, write_read_later, MAX_READ_LATER_ATTEMPTS};
use outl_plugins::ReadLaterVerdict;
use outl_tauri_shared::capture_inbox::drain_capture_dir;

mod read_later_support;
use read_later_support::*;

/// Drain until `deliveries` reached `n` and the failure behind the last one
/// is on disk as a count. Any drain may be the one that starts the next
/// attempt, and the counter is written after the delivery returns. Stops
/// draining the moment the count is there: one more drain past the cap is
/// the one that lands the line.
fn fail_until(host: &TestHost, fake: &Fake, capture: &Path, n: u32) {
    wait_for("the failed attempts", || {
        if fake.deliveries() == n as usize && read_later_attempts(capture) == n {
            return true;
        }
        drain(host);
        false
    });
}

/// Drain until exactly one capture has landed as a line.
fn drain_until_landed(state: &TestHost, dir: &Path) {
    let mut landed = 0;
    wait_for("the line to land", || {
        landed += drain_capture_dir(state, dir).expect("drain").landed;
        landed >= 1
    });
    assert_eq!(landed, 1);
}

#[test]
fn three_failed_deliveries_turn_the_link_into_its_line() {
    let fake = Fake::new(Some(true), true, vec![]);
    let (_tmp, host, _woke) = host(Some(fake.clone()));
    let capture = write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();
    for n in 1..=MAX_READ_LATER_ATTEMPTS {
        fail_until(&host, &fake, &capture, n);
    }
    assert_eq!(files_in(&inbox_of(&host)), 1, "still there, never lost");

    drain_until_landed(&host, &inbox_of(&host));

    assert_eq!(
        fake.deliveries(),
        MAX_READ_LATER_ATTEMPTS as usize,
        "the cap stops the fetching"
    );
    assert!(projected(&host.root, URL));
    assert_eq!(
        all_files_in(&inbox_of(&host)),
        0,
        "the counter goes with the capture"
    );
}

#[test]
fn the_attempt_count_survives_a_restart() {
    let fake = Fake::new(Some(true), true, vec![]);
    let (_tmp, first, _woke) = host(Some(fake.clone()));
    let capture = write_read_later(&inbox_of(&first), URL, "share", now_ms()).unwrap();
    fail_until(&first, &fake, &capture, 1);
    fail_until(&first, &fake, &capture, 2);

    // A fresh `ReadLaterJobs` over the same inbox is what a restart is.
    let again = Fake::new(Some(true), true, vec![]);
    let (_tmp2, restarted, _woke2) = host(Some(again.clone()));
    wait_for("the third and last attempt", || {
        if again.deliveries() == 1 && read_later_attempts(&capture) == MAX_READ_LATER_ATTEMPTS {
            return true;
        }
        drain_capture_dir(&restarted, &inbox_of(&first)).expect("drain");
        false
    });
    drain_until_landed(&restarted, &inbox_of(&first));

    assert_eq!(
        again.deliveries(),
        1,
        "two earlier failures were remembered"
    );
}

fn asset_rel() -> String {
    format!("assets/{}.md", "ab".repeat(32))
}

#[test]
fn a_declined_capture_removes_the_article_it_stored() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::Verdict(ReadLaterVerdict::Fallback)],
    );
    *fake.asset.lock() = Some(asset_rel());
    let (_tmp, host, woke) = host(Some(fake));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    drain(&host);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");

    assert!(
        !host.root.join(asset_rel()).exists(),
        "an orphan the plugin never used"
    );
    assert_eq!(drain(&host).landed, 1);
}

#[test]
fn an_article_the_workspace_references_is_kept_on_fallback() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::InUse(ReadLaterVerdict::Fallback)],
    );
    *fake.asset.lock() = Some(asset_rel());
    let (_tmp, host, woke) = host(Some(fake));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    drain(&host);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");

    assert!(host.root.join(asset_rel()).exists());
}

#[test]
fn an_article_a_handled_capture_stored_is_kept() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::Verdict(ReadLaterVerdict::Handled)],
    );
    *fake.asset.lock() = Some(asset_rel());
    let (_tmp, host, woke) = host(Some(fake));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    drain(&host);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");

    assert!(host.root.join(asset_rel()).exists());
}

#[test]
fn an_article_another_running_capture_stored_is_kept() {
    // Two captures of one link share one content-addressed file. B declines
    // while A is still inside its delivery, so B must leave the file for A.
    let fake = Fake::new(
        Some(true),
        true,
        vec![
            Step::Verdict(ReadLaterVerdict::Fallback),
            Step::Verdict(ReadLaterVerdict::Fallback),
        ],
    );
    *fake.asset.lock() = Some(asset_rel());
    let (release, hold) = mpsc::channel();
    *fake.hold.lock() = Some(hold);
    let (_tmp, host, woke) = host(Some(fake.clone()));
    let inbox = inbox_of(&host);

    write_read_later(&inbox, URL, "share", now_ms()).unwrap();
    drain(&host);
    wait_for("A to park in its delivery", || {
        fake.deliveries() == 1 && fake.hold.lock().is_none()
    });

    write_read_later(&inbox, URL, "share", now_ms() + 1).unwrap();
    drain(&host);
    woke.recv_timeout(Duration::from_secs(10))
        .expect("B decided");
    assert_eq!(fake.deliveries(), 2);
    assert!(
        host.root.join(asset_rel()).exists(),
        "A is still running with the same article"
    );

    release.send(()).unwrap();
    woke.recv_timeout(Duration::from_secs(10))
        .expect("A decided");
    assert!(
        !host.root.join(asset_rel()).exists(),
        "nobody holds it any more, so the last decline removes it"
    );
}
