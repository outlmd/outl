//! `ctx.writes`: acks, sweeps and a plugin that misuses the API (API 1.2).
//!
//! Same plugin and helpers as `ledger_tests`.

use serde_json::json;

use outl_actions::block;

use super::ledger_tests::{
    apply, edit_step, entries, env, go, host_over, ledger_file, pend, perms, seen_by_plugin, seqs,
    stale_edit, ID, OTHER,
};

// --- ack -----------------------------------------------------------------------

#[test]
fn a_cumulative_ack_removes_up_to_the_seq_and_keeps_newer_entries() {
    let mut l = env();
    stale_edit(&mut l, "one");
    stale_edit(&mut l, "two");
    stale_edit(&mut l, "three");
    assert_eq!(seqs(l.dir.path()), vec![1, 2, 3]);

    go(&mut l, json!({ "ack": 2 }));

    assert_eq!(seqs(l.dir.path()), vec![3]);
}

#[test]
fn an_ack_beyond_what_the_turn_could_see_is_clamped() {
    let mut l = env();
    stale_edit(&mut l, "one");
    assert_eq!(seqs(l.dir.path()), vec![1]);

    go(&mut l, json!({ "ack": 999_999 }));

    assert!(
        entries(l.dir.path()).is_empty(),
        "it saw seq 1, so it drops it"
    );
    // The next entry is not hit by the old over-ack.
    stale_edit(&mut l, "two");
    assert_eq!(seqs(l.dir.path()), vec![2]);
}

#[test]
fn an_ack_does_not_remove_an_entry_the_same_turn_appended() {
    let mut l = env();
    stale_edit(&mut l, "old");
    let a = l.a;
    // This turn sees seq 1, makes a write that goes stale (seq 2) and acks
    // far past both.
    let p = pend(
        &mut l,
        json!({ "tag": "same-turn", "steps": [edit_step(a, "p")], "ack": 1_000 }),
    );
    block::edit_text(&mut l.ws, &l.hlc, a, "user2").unwrap();
    apply(&mut l, p);

    let got = entries(l.dir.path());
    assert_eq!(seqs(l.dir.path()), vec![2], "entries: {got:?}");
    assert_eq!(got[0]["tag"], "same-turn");
}

#[test]
fn seq_survives_an_emptied_ledger_and_a_restart() {
    let mut l = env();
    stale_edit(&mut l, "one");
    stale_edit(&mut l, "two");
    go(&mut l, json!({ "ack": 2 }));
    assert!(entries(l.dir.path()).is_empty());
    assert_eq!(ledger_file(l.dir.path()).unwrap()["next_seq"], 3);

    // Even through a restart, an ack remembered from before cannot reach it.
    l.host = host_over(l.dir.path(), perms());
    l.host.mark_synced(&l.ws);
    stale_edit(&mut l, "three");
    assert_eq!(seqs(l.dir.path()), vec![3]);
    go(&mut l, json!({ "ack": 2 }));
    assert_eq!(seqs(l.dir.path()), vec![3], "an old ack drops nothing new");
}

#[test]
fn an_ack_of_a_stale_number_never_drops_entries_the_plugin_has_not_seen() {
    let mut l = env();
    stale_edit(&mut l, "one");
    stale_edit(&mut l, "two");
    go(&mut l, json!({ "ack": 1 }));
    assert_eq!(seqs(l.dir.path()), vec![2]);
}

// --- sweep ---------------------------------------------------------------------

#[test]
fn each_step_of_a_sweep_keeps_its_own_tag_opt_in_and_ack() {
    let mut l = env();
    stale_edit(&mut l, "e1");
    stale_edit(&mut l, "e2");
    stale_edit(&mut l, "e3");
    assert_eq!(seqs(l.dir.path()), vec![1, 2, 3]);
    let (a, b) = (l.a, l.b);
    l.host.mark_synced(&l.ws);
    // Step one acks 2, step two acks 1: the larger wins, neither undoes the
    // other. The quiet plugin also writes, never opted in.
    block::edit_text(&mut l.ws, &l.hlc, a, "hook:t1:2").unwrap();
    block::edit_text(&mut l.ws, &l.hlc, b, "hook:t2:1").unwrap();

    let sweep = l.host.snapshot_hooks(&l.ws).unwrap();
    let p = l.host.run_hooks_turn(sweep);
    block::edit_text(&mut l.ws, &l.hlc, a, "u-a").unwrap();
    block::edit_text(&mut l.ws, &l.hlc, b, "u-b").unwrap();
    apply(&mut l, p);

    let got = entries(l.dir.path());
    let tags: Vec<_> = got.iter().map(|e| e["tag"].as_str().unwrap()).collect();
    assert_eq!(tags, vec!["e3", "t1", "t2"], "entries: {got:?}");
    assert_eq!(seqs(l.dir.path()), vec![3, 4, 5]);
    assert!(
        !l.dir.path().join(OTHER).join("writes.json").exists(),
        "the quiet plugin has no ledger"
    );
}

// --- caps and abuse -----------------------------------------------------------

#[test]
fn a_huge_tag_is_clipped_and_the_host_survives() {
    let mut l = env();
    let a = l.a;
    let p = pend(
        &mut l,
        json!({ "steps": [{ "k": "bigtag", "n": 1_000_000 }, edit_step(a, "p")] }),
    );
    block::edit_text(&mut l.ws, &l.hlc, a, "user").unwrap();
    apply(&mut l, p);

    let got = entries(l.dir.path());
    assert_eq!(got.len(), 1);
    assert!(got[0]["tag"].as_str().unwrap().chars().count() <= 256);
}

#[test]
fn nonsense_acks_are_ignored_without_a_panic() {
    let mut l = env();
    stale_edit(&mut l, "keep");
    for expr in [
        "NaN",
        "-5",
        "-Infinity",
        "0",
        "undefined",
        "null",
        "'abc'",
        "({})",
        "[1,2]",
        "0.5",
        "true",
    ] {
        go(&mut l, json!({ "steps": [{ "k": "ackraw", "v": expr }] }));
        assert_eq!(seqs(l.dir.path()), vec![1], "ack({expr}) dropped something");
    }
    go(
        &mut l,
        json!({ "steps": [{ "k": "ackraw", "v": "Infinity" }, { "k": "ackraw", "v": "1e308" }] }),
    );
    assert!(
        entries(l.dir.path()).is_empty(),
        "absurdly large acks clamp to what the turn saw"
    );
}

#[test]
fn calling_rejected_thousands_of_times_is_harmless() {
    let mut l = env();
    stale_edit(&mut l, "x");
    go(&mut l, json!({ "steps": [{ "k": "spam", "n": 3_000 }] }));
    assert_eq!(seqs(l.dir.path()), vec![1]);
}

#[test]
fn an_unreadable_file_is_empty_and_never_lets_an_old_ack_drop_new_entries() {
    let mut l = env();
    std::fs::create_dir_all(l.dir.path().join(ID)).unwrap();
    std::fs::write(l.dir.path().join(ID).join("writes.json"), b"{ not json").unwrap();
    l.host = host_over(l.dir.path(), perms());
    l.host.mark_synced(&l.ws);

    let read = go(&mut l, json!({ "read": true }));
    assert!(seen_by_plugin(&read).is_empty(), "treated as empty");

    stale_edit(&mut l, "fresh");
    let got = seqs(l.dir.path());
    assert_eq!(got.len(), 1);
    assert!(got[0] > 1_000_000, "seq does not restart at 1: {got:?}");

    // An ack the plugin remembered from before the file broke.
    go(&mut l, json!({ "ack": 12 }));
    assert_eq!(seqs(l.dir.path()), got, "the new entry survives it");
}

#[test]
fn a_ledger_file_of_the_wrong_shape_is_treated_the_same() {
    let mut l = env();
    std::fs::create_dir_all(l.dir.path().join(ID)).unwrap();
    std::fs::write(
        l.dir.path().join(ID).join("writes.json"),
        br#"{"next_seq": "many", "entries": 3}"#,
    )
    .unwrap();
    l.host = host_over(l.dir.path(), perms());
    l.host.mark_synced(&l.ws);

    stale_edit(&mut l, "fresh");

    let got = seqs(l.dir.path());
    assert_eq!(got.len(), 1);
    assert!(got[0] > 1_000_000);
}

#[test]
fn a_hand_edited_next_seq_below_the_entries_is_repaired() {
    let mut l = env();
    std::fs::create_dir_all(l.dir.path().join(ID)).unwrap();
    std::fs::write(
        l.dir.path().join(ID).join("writes.json"),
        br#"{"next_seq": 1, "entries": [{"seq": 7, "tag": null, "kind": "move",
            "reason": "stale", "message": "m"}]}"#,
    )
    .unwrap();
    l.host = host_over(l.dir.path(), perms());
    l.host.mark_synced(&l.ws);

    stale_edit(&mut l, "fresh");

    assert_eq!(seqs(l.dir.path()), vec![7, 8]);
}

#[test]
fn a_flood_of_unreadable_writes_stays_bounded() {
    let mut l = env();

    let run = go(
        &mut l,
        json!({ "tag": "flood", "steps": [{ "k": "rawspam", "n": 30_000 }] }),
    );

    assert_eq!(run.applied, 0);
    let got = entries(l.dir.path());
    assert_eq!(got.len(), 10_000, "the turn kept what the ledger can hold");
    assert!(got.iter().all(|e| e["reason"] == "failed"));
}

#[test]
fn rejected_returns_a_fresh_array_each_call_with_the_same_content() {
    let mut l = env();
    stale_edit(&mut l, "x");
    let run = go(&mut l, json!({ "steps": [{ "k": "mutate" }] }));
    assert!(
        run.logs.iter().any(|m| m == "same 0 1"),
        "logs: {:?}",
        run.logs
    );
}
