use std::time::Instant;

use super::*;
use crate::limits::{TurnKind, SPARED_STOPS_TO_PAUSE};

const ID: &str = "run.x.demo";

fn stopped() -> Outcome {
    Outcome::Stopped { mostly_net: false }
}

fn turn(store: &HealthStore, kind: TurnKind, outcome: Outcome) -> Verdict {
    store.begin_turn(ID, kind);
    store.end_turn(ID, kind, outcome)
}

#[test]
fn three_stops_in_a_row_pause_and_the_verdicts_count_up() {
    let store = HealthStore::open(None);
    assert_eq!(
        turn(&store, TurnKind::Command, stopped()),
        Verdict::Strike { n: 1 }
    );
    assert_eq!(
        turn(&store, TurnKind::Command, stopped()),
        Verdict::Strike { n: 2 }
    );
    assert!(store.is_paused(ID).is_none());
    assert_eq!(turn(&store, TurnKind::Command, stopped()), Verdict::Paused);
    assert!(store.is_paused(ID).is_some());
}

#[test]
fn a_clean_turn_of_the_same_kind_resets_the_count() {
    let store = HealthStore::open(None);
    turn(&store, TurnKind::Command, stopped());
    turn(&store, TurnKind::Command, stopped());
    assert_eq!(
        turn(&store, TurnKind::Command, Outcome::Clean),
        Verdict::Clean
    );
    assert_eq!(
        turn(&store, TurnKind::Command, stopped()),
        Verdict::Strike { n: 1 }
    );
    assert!(store.is_paused(ID).is_none());
}

#[test]
fn a_command_that_works_does_not_save_a_hook_that_keeps_stopping() {
    let store = HealthStore::open(None);
    turn(&store, TurnKind::Hook, stopped());
    turn(&store, TurnKind::Command, Outcome::Clean);
    turn(&store, TurnKind::Hook, stopped());
    turn(&store, TurnKind::Command, Outcome::Clean);
    assert_eq!(turn(&store, TurnKind::Hook, stopped()), Verdict::Paused);
}

#[test]
fn a_stop_spent_mostly_on_the_network_is_never_a_strike() {
    let store = HealthStore::open(None);
    for _ in 0..SPARED_STOPS_TO_PAUSE - 1 {
        assert_eq!(
            turn(
                &store,
                TurnKind::Command,
                Outcome::Stopped { mostly_net: true }
            ),
            Verdict::Spared
        );
    }
    assert!(store.is_paused(ID).is_none());
    // And it did not count as a clean turn either: earlier strikes stand.
    turn(&store, TurnKind::Command, stopped());
    turn(&store, TurnKind::Command, stopped());
    turn(
        &store,
        TurnKind::Command,
        Outcome::Stopped { mostly_net: true },
    );
    assert_eq!(turn(&store, TurnKind::Command, stopped()), Verdict::Paused);
}

#[test]
fn a_plugin_that_is_spared_again_and_again_is_still_paused() {
    // Being offline is not misbehaving, but a plugin that holds the one plugin
    // thread for a whole budget on every run is not saved by the network.
    let store = HealthStore::open(None);
    let net = Outcome::Stopped { mostly_net: true };
    for _ in 0..SPARED_STOPS_TO_PAUSE - 1 {
        assert_eq!(turn(&store, TurnKind::Timer, net), Verdict::Spared);
    }
    assert_eq!(turn(&store, TurnKind::Timer, net), Verdict::Paused);
    assert!(store.is_paused(ID).unwrap().reason.contains("network"));
}

#[test]
fn a_clean_turn_starts_the_spared_count_over() {
    let store = HealthStore::open(None);
    let net = Outcome::Stopped { mostly_net: true };
    for _ in 0..SPARED_STOPS_TO_PAUSE - 1 {
        turn(&store, TurnKind::Timer, net);
    }
    turn(&store, TurnKind::Timer, Outcome::Clean);
    assert_eq!(turn(&store, TurnKind::Timer, net), Verdict::Spared);
}

fn in_a_dir() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("plugin-health");
    (tmp, dir)
}

#[test]
fn a_marker_left_by_a_dead_process_is_one_crash_strike_and_names_the_plugin() {
    let (_tmp, dir) = in_a_dir();
    let first = HealthStore::open(Some(dir.clone()));
    first.begin_turn(ID, TurnKind::Command);
    drop(first); // the app died inside the turn: no end_turn

    let second = HealthStore::open(Some(dir.clone()));
    second.startup_scan();
    assert!(second.is_paused(ID).is_none(), "one crash does not pause");
    let notices = second.take_notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains(ID), "{notices:?}");
    assert!(second.take_notices().is_empty(), "drained");
}

#[test]
fn the_second_crash_in_a_row_pauses_at_the_launch_that_finds_it() {
    let (_tmp, dir) = in_a_dir();
    for launch in 0..2 {
        let s = HealthStore::open(Some(dir.clone()));
        s.startup_scan();
        assert!(s.is_paused(ID).is_none(), "launch {launch}");
        s.begin_turn(ID, TurnKind::Bootstrap);
    }
    let s = HealthStore::open(Some(dir));
    s.startup_scan();
    let paused = s.is_paused(ID).expect("paused");
    assert!(
        paused.message(ID).contains("paused"),
        "{}",
        paused.message(ID)
    );
}

#[test]
fn a_clean_turn_between_two_crashes_resets_the_crash_count() {
    let (_tmp, dir) = in_a_dir();
    let a = HealthStore::open(Some(dir.clone()));
    a.begin_turn(ID, TurnKind::Command);
    drop(a);
    let b = HealthStore::open(Some(dir.clone()));
    b.startup_scan();
    turn(&b, TurnKind::Command, Outcome::Clean);
    b.begin_turn(ID, TurnKind::Command);
    drop(b);
    let c = HealthStore::open(Some(dir));
    c.startup_scan();
    assert!(c.is_paused(ID).is_none());
}

#[test]
fn a_clean_activation_does_not_hide_a_crash_loop_in_a_later_turn() {
    // Launch after launch the plugin activates fine and dies in its bootstrap.
    let (_tmp, dir) = in_a_dir();
    for _ in 0..2 {
        let s = HealthStore::open(Some(dir.clone()));
        s.startup_scan();
        turn(&s, TurnKind::Activate, Outcome::Clean);
        s.begin_turn(ID, TurnKind::Bootstrap);
    }
    let s = HealthStore::open(Some(dir));
    s.startup_scan();
    assert!(s.is_paused(ID).is_some());
}

#[test]
fn a_suspended_marker_is_never_counted_and_counts_again_in_the_foreground() {
    let (_tmp, dir) = in_a_dir();
    let a = HealthStore::open(Some(dir.clone()));
    a.begin_turn(ID, TurnKind::Command);
    a.suspend();
    drop(a); // iOS killed the backgrounded app mid-turn
    let b = HealthStore::open(Some(dir.clone()));
    b.startup_scan();
    assert!(
        b.take_notices().is_empty(),
        "a suspended turn is not a crash"
    );

    b.begin_turn(ID, TurnKind::Command);
    b.suspend();
    b.unsuspend();
    drop(b);
    let c = HealthStore::open(Some(dir));
    c.startup_scan();
    assert_eq!(c.take_notices().len(), 1, "foreground makes it count again");
}

#[test]
fn a_clean_shutdown_clears_the_markers() {
    let (_tmp, dir) = in_a_dir();
    let a = HealthStore::open(Some(dir.clone()));
    a.begin_turn(ID, TurnKind::Command);
    a.shutdown();
    drop(a);
    let b = HealthStore::open(Some(dir));
    b.startup_scan();
    assert!(b.take_notices().is_empty());
    assert!(b.is_paused(ID).is_none());
}

#[test]
fn a_pause_survives_a_restart_and_resume_survives_one_too() {
    let (_tmp, dir) = in_a_dir();
    let a = HealthStore::open(Some(dir.clone()));
    for _ in 0..3 {
        turn(&a, TurnKind::Hook, stopped());
    }
    drop(a);
    let b = HealthStore::open(Some(dir.clone()));
    b.startup_scan();
    assert!(b.is_paused(ID).is_some());
    b.resume(ID).unwrap();
    assert!(b.is_paused(ID).is_none());
    drop(b);
    let c = HealthStore::open(Some(dir));
    c.startup_scan();
    assert!(c.is_paused(ID).is_none());
    // The count starts over: one more stop is strike 1, not a pause.
    assert_eq!(
        turn(&c, TurnKind::Hook, stopped()),
        Verdict::Strike { n: 1 }
    );
}

#[test]
fn an_in_memory_store_never_writes_a_file() {
    let (_tmp, dir) = in_a_dir();
    let s = HealthStore::open(None);
    turn(&s, TurnKind::Command, stopped());
    s.shutdown();
    assert!(!dir.exists());
    // It still remembers within the process, and clones share it.
    let twin = s.clone();
    turn(&twin, TurnKind::Command, stopped());
    assert_eq!(
        turn(&s, TurnKind::Command, stopped()),
        Verdict::Paused,
        "clones share the state"
    );
}

#[test]
fn a_hung_turn_is_one_crash_strike_counted_once_and_blocks_resume_until_it_ends() {
    let s = HealthStore::open(None);
    s.begin_turn(ID, TurnKind::Command);
    s.stuck();
    s.stuck();
    assert!(s.is_paused(ID).is_none(), "one strike, counted once");

    // A second hang pauses; the orphan is still running, so resume waits.
    s.end_turn(ID, TurnKind::Command, Outcome::Stopped { mostly_net: true });
    s.begin_turn(ID, TurnKind::Command);
    s.stuck();
    let p = s.is_paused(ID).expect("paused after the second");
    assert!(p.needs_restart);
    let err = s.resume(ID).unwrap_err();
    assert!(err.contains("Restart outl"), "{err}");

    // The turn did end after all: the thread is free, resume works.
    s.end_turn(ID, TurnKind::Command, Outcome::Clean);
    s.resume(ID).unwrap();
    assert!(s.is_paused(ID).is_none());
}

#[test]
fn a_caught_panic_is_a_crash_strike() {
    let s = HealthStore::open(None);
    assert_eq!(
        turn(&s, TurnKind::Command, Outcome::Crashed),
        Verdict::Strike { n: 1 }
    );
    assert_eq!(
        turn(&s, TurnKind::Command, Outcome::Crashed),
        Verdict::Paused
    );
}

#[test]
fn an_unreadable_file_is_a_healthy_plugin() {
    let (_tmp, dir) = in_a_dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{ID}.json")), b"{ not json").unwrap();
    let s = HealthStore::open(Some(dir));
    s.startup_scan();
    assert!(s.is_paused(ID).is_none());
    assert_eq!(
        turn(&s, TurnKind::Command, stopped()),
        Verdict::Strike { n: 1 }
    );
}

#[test]
fn the_marker_adds_under_a_millisecond_to_a_hook_turn() {
    let (_tmp, dir) = in_a_dir();
    let s = HealthStore::open(Some(dir));
    let started = Instant::now();
    for _ in 0..200 {
        turn(&s, TurnKind::Hook, Outcome::Clean);
    }
    let each = started.elapsed() / 200;
    assert!(each.as_micros() < 1000, "{each:?} per turn");
}

#[test]
fn the_pause_message_says_what_happened_and_what_to_do() {
    let s = HealthStore::open(None);
    for _ in 0..3 {
        turn(&s, TurnKind::Command, stopped());
    }
    let m = s.is_paused(ID).unwrap().message(ID);
    assert!(m.contains(ID) && m.contains("paused"), "{m}");
    assert!(m.contains("Settings"), "{m}");
    assert!(
        !m.contains("outl plugin resume"),
        "an app keeps its record where the CLI does not look: {m}"
    );
    let t = s.is_paused(ID).unwrap().terminal_message(ID);
    assert!(
        !t.contains("Settings") && t.contains("outl plugin resume"),
        "{t}"
    );
}

#[test]
fn every_line_that_tells_how_to_resume_suits_the_client() {
    let app = HealthStore::open(None);
    assert!(app.resume_hint(ID).contains("Settings"));
    assert!(!app.resume_hint(ID).contains("outl plugin resume"));

    let terminal = HealthStore::open_terminal(None);
    assert!(terminal.resume_hint(ID).contains("outl plugin resume"));
    assert!(!terminal.resume_hint(ID).contains("Settings"));

    // The line a pause shows, and the one the next launch shows.
    for _ in 0..3 {
        turn(&terminal, TurnKind::Command, stopped());
    }
    let paused = terminal.is_paused(ID).unwrap();
    assert!(!terminal.paused_line(ID, &paused).contains("Settings"));
}

#[test]
fn the_launch_notice_of_a_second_crash_suits_the_client() {
    for (terminal, wants, refuses) in [
        (false, "Settings", "outl plugin resume"),
        (true, "outl plugin resume", "Settings"),
    ] {
        let (_tmp, dir) = in_a_dir();
        for _ in 0..2 {
            let s = if terminal {
                HealthStore::open_terminal(Some(dir.clone()))
            } else {
                HealthStore::open(Some(dir.clone()))
            };
            s.startup_scan();
            s.begin_turn(ID, TurnKind::Command);
        }
        let s = if terminal {
            HealthStore::open_terminal(Some(dir))
        } else {
            HealthStore::open(Some(dir))
        };
        s.startup_scan();
        let notice = s.take_notices().remove(0);
        assert!(notice.contains(wants), "{notice}");
        assert!(!notice.contains(refuses), "{notice}");
    }
}

// --- what a normal day must not count ---------------------------------------------

#[test]
fn a_hang_a_caller_already_counted_is_not_counted_again_at_the_next_launch() {
    let (_tmp, dir) = in_a_dir();
    let a = HealthStore::open(Some(dir.clone()));
    a.begin_turn(ID, TurnKind::Command);
    a.stuck(); // crash 1, told to the user: "restart outl"
    drop(a); // and the user did: the process ended with the marker on disk

    let b = HealthStore::open(Some(dir));
    b.startup_scan();

    assert!(b.is_paused(ID).is_none(), "one hang is one strike");
    assert!(b.take_notices().is_empty(), "already told");
}

#[test]
fn a_turn_that_starts_after_the_app_went_to_the_background_is_marked_suspended() {
    let (_tmp, dir) = in_a_dir();
    let a = HealthStore::open(Some(dir.clone()));
    a.suspend(); // nothing is running yet
    a.begin_turn(ID, TurnKind::Hook); // a sync thread that was still going
    drop(a); // the OS froze and killed the process

    let b = HealthStore::open(Some(dir.clone()));
    b.startup_scan();
    assert!(
        b.take_notices().is_empty(),
        "the OS did that, not the plugin"
    );

    // Back in the foreground, new turns count again.
    b.unsuspend();
    b.begin_turn(ID, TurnKind::Hook);
    drop(b);
    let c = HealthStore::open(Some(dir));
    c.startup_scan();
    assert_eq!(c.take_notices().len(), 1);
}

#[test]
fn a_turn_the_app_was_backgrounded_through_is_not_held_against_the_plugin() {
    let s = HealthStore::open(None);
    s.begin_turn(ID, TurnKind::Command);
    s.suspend(); // the clock kept running while the process was frozen
    s.unsuspend();
    s.stuck();

    let verdict = s.end_turn(ID, TurnKind::Command, stopped());

    assert_eq!(verdict, Verdict::Spared);
    // No crash from the hang a returning caller saw, no strike from the stop.
    assert_eq!(
        turn(&s, TurnKind::Command, stopped()),
        Verdict::Strike { n: 1 }
    );
    assert!(s.is_paused(ID).is_none());
}

#[test]
fn a_turn_that_begins_after_the_clean_shutdown_leaves_no_marker() {
    let (_tmp, dir) = in_a_dir();
    let a = HealthStore::open(Some(dir.clone()));
    a.shutdown();
    a.begin_turn(ID, TurnKind::Hook); // a request the plugin thread still took
    drop(a);

    let b = HealthStore::open(Some(dir));
    b.startup_scan();

    assert!(b.take_notices().is_empty());
}

#[test]
fn a_new_version_does_not_inherit_the_old_ones_pause() {
    let s = HealthStore::open(None);
    for _ in 0..3 {
        turn(&s, TurnKind::Command, stopped());
    }
    turn(&s, TurnKind::Hook, stopped());

    s.forget(ID);

    assert!(s.is_paused(ID).is_none());
    assert_eq!(
        turn(&s, TurnKind::Hook, stopped()),
        Verdict::Strike { n: 1 },
        "the strikes of the old version are gone"
    );
}
