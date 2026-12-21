//! Unit tests of the ledger's cap and ack arithmetic.

use super::*;

fn draft(n: usize) -> RejectedWrite {
    RejectedWrite::draft(
        Some(format!("t{n}")),
        "edit-text",
        Target::block(&format!("b{n}")),
        Rejection::new(Reason::Stale, "m"),
    )
}

fn fill(ledger: &mut Ledger, from: usize, to: usize) {
    ledger.append((from..to).map(draft).collect());
}

#[test]
fn the_cap_drops_the_oldest_and_keeps_exactly_one_overflow_entry() {
    let mut l = Ledger::empty();
    fill(&mut l, 0, MAX_ENTRIES + 5);

    assert_eq!(l.entries.len(), MAX_ENTRIES);
    let overflow: Vec<_> = l
        .entries
        .iter()
        .filter(|e| e.reason == Reason::Overflow)
        .collect();
    assert_eq!(overflow.len(), 1);
    assert_eq!(l.entries[0].reason, Reason::Overflow, "oldest slot");
    assert_eq!(l.entries[0].seq, 6, "it carries the highest dropped seq");
    assert_eq!(l.entries[1].seq, 7, "the rest are the newest, in order");
    assert_eq!(l.entries.last().unwrap().seq, (MAX_ENTRIES + 5) as u64);
    let seqs: Vec<_> = l.entries.iter().map(|e| e.seq).collect();
    assert!(
        seqs.windows(2).all(|w| w[0] < w[1]),
        "seq order, no repeats"
    );
}

#[test]
fn a_second_overflow_replaces_the_first() {
    let mut l = Ledger::empty();
    fill(&mut l, 0, MAX_ENTRIES + 3);
    fill(&mut l, 0, 10);

    assert_eq!(l.entries.len(), MAX_ENTRIES);
    let n = l
        .entries
        .iter()
        .filter(|e| e.reason == Reason::Overflow)
        .count();
    assert_eq!(n, 1, "still exactly one");
    assert_eq!(l.entries[0].seq, 14);
}

#[test]
fn a_turn_that_rejects_without_end_stays_bounded_and_ordered() {
    let mut l = Ledger::empty();
    fill(&mut l, 0, MAX_ENTRIES * 5);
    assert_eq!(l.entries.len(), MAX_ENTRIES);
    assert_eq!(l.visible(), (MAX_ENTRIES * 5) as u64);
    assert_eq!(l.entries.last().unwrap().seq, (MAX_ENTRIES * 5) as u64);
}

#[test]
fn acking_the_overflow_entry_clears_it() {
    let mut l = Ledger::empty();
    fill(&mut l, 0, MAX_ENTRIES + 5);
    l.ack(6);
    assert_eq!(l.entries.len(), MAX_ENTRIES - 1);
    assert!(l.entries.iter().all(|e| e.reason != Reason::Overflow));
}

#[test]
fn an_ack_never_passes_what_the_turn_saw() {
    let mut l = Ledger::empty();
    fill(&mut l, 0, 5);
    l.ack(3);
    let seqs: Vec<_> = l.entries.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, vec![4, 5]);
}

#[test]
fn clip_fields_hold_whatever_a_plugin_sends() {
    let big = "é".repeat(100_000);
    let e = RejectedWrite::draft(
        Some(big.clone()),
        "edit-text",
        Target::block(&big),
        Rejection::new(Reason::Failed, big),
    );
    assert_eq!(e.tag.unwrap().chars().count(), MAX_LEDGER_FIELD_CHARS);
    assert_eq!(e.block.unwrap().chars().count(), MAX_LEDGER_FIELD_CHARS);
    assert_eq!(e.message.chars().count(), MAX_LEDGER_FIELD_CHARS * 2);
}

#[test]
fn a_missing_file_is_new_and_an_unsaved_ledger_is_not_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let l = Ledger::load(Some(&dir.path().join("nope").join("writes.json")));
    assert_eq!(l.visible(), 0);
    assert!(!l.dirty);
}

#[test]
fn the_drafts_of_a_flood_of_intents_stay_bounded_and_keep_the_newest() {
    let total = MAX_ENTRIES * 3;
    let step = Step {
        plugin_id: "p".into(),
        perms: crate::permission::PermissionSet::new(vec![]),
        intents: (0..total)
            .map(|n| HostIntent::Delete {
                node: format!("b{n}"),
            })
            .collect(),
        writes: StepWrites {
            used: true,
            ..StepWrites::default()
        },
        abandoned: None,
    };

    let out = drafts(&[step], None);

    assert!(out.len() <= MAX_ENTRIES * 2, "{} drafts", out.len());
    let last = out.last().unwrap();
    assert_eq!(last.1.block, Some(format!("b{}", total - 1)));
    let mut l = Ledger::empty();
    l.append(out.into_iter().map(|(_, e)| e).collect());
    assert_eq!(l.entries.len(), MAX_ENTRIES);
    assert_eq!(l.entries[0].reason, Reason::Overflow);
}
