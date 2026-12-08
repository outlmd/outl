//! Tests for the support table, split out of `support.rs` because that
//! file sits at its size ceiling.

use super::*;

#[test]
fn the_task_list_has_a_verdict_for_every_client() {
    let s = support(Action::OpenTaskList);
    assert!(matches!(s.get(Client::Desktop), Support::Full));
    assert!(matches!(s.get(Client::Mobile), Support::Full));
    assert!(matches!(s.get(Client::Tui), Support::Missing(_)));
}

#[test]
fn every_client_declares_support_for_every_action() {
    // The `match` in `support` is exhaustive, so this cannot fail
    // for a missing arm — it fails for a missing *variant* in
    // `Action::ALL`, which would silently shrink every other test
    // in this module and the parity table with it.
    for action in Action::ALL {
        let s = support(*action);
        for client in Client::ALL {
            let _ = s.get(client);
        }
    }
    assert_eq!(Action::ALL.len(), 95, "Action::ALL changed size");
}

#[test]
fn every_degraded_state_explains_itself() {
    for action in Action::ALL {
        let s = support(*action);
        for client in Client::ALL {
            let why = match s.get(client) {
                Support::Full => continue,
                Support::Native(w)
                | Support::Partial(w)
                | Support::Missing(w)
                | Support::NotApplicable(w) => w,
            };
            assert!(
                !why.trim().is_empty(),
                "{action:?} on {client:?} has an empty reason",
            );
        }
    }
}

#[test]
fn nudges_are_written_for_the_user_not_the_developer() {
    // A nudge that leaks developer vocabulary is the same
    // failure with a nicer transport, so pin the vocabulary
    // rather than trusting review to catch it. `DEV_WORDS` lives
    // above `cell`, module-level, so `capability_support`'s own
    // nudge test reuses this exact list instead of copying it.
    for action in Action::ALL {
        let s = support(*action);
        for client in Client::ALL {
            let Some(why) = s.get(client).nudge() else {
                continue;
            };
            let lower = why.to_lowercase();
            for bad in DEV_WORDS {
                assert!(
                    !lower.contains(bad),
                    "nudge for {action:?} on {client:?} says {bad:?} — \
                     write what the user can do instead: {why:?}",
                );
            }
            assert!(
                why.len() > 20,
                "nudge for {action:?} on {client:?} is too terse to help: {why:?}",
            );
        }
    }
}

#[test]
fn no_action_is_out_of_reach_on_every_client() {
    // An action no client performs is a chord the catalog hands
    // out and nothing honours — dead weight that still shadows a
    // key. If one lands here, either wire it somewhere or drop
    // the variant.
    for action in Action::ALL {
        let s = support(*action);
        assert!(
            Client::ALL.iter().any(|c| s.get(*c).is_reachable()),
            "{action:?} is unreachable on every client",
        );
    }
}

#[test]
fn every_bound_action_is_listed_in_all() {
    // `default_bindings` is the other half of the catalog. An
    // action it binds but `Action::ALL` omits would keep its
    // chord and drop out of the parity table — visible to the
    // user, invisible to us. Exactly the shape this module
    // exists to close.
    for b in crate::default_bindings() {
        assert!(
            Action::ALL.contains(&b.action),
            "{:?} is bound to {:?} but missing from Action::ALL",
            b.action,
            b.chord,
        );
    }
}

#[test]
fn the_parity_doc_matches_the_code() {
    // `docs/client-parity.md` carries two generated tables now —
    // one per `outl_shortcuts` catalog (`Action` via `support`,
    // `Capability` via `capability_support`) — each inside its
    // own `BEGIN GENERATED` / `END GENERATED` marker pair. Both
    // are checked here, unconditionally: a marker pair this test
    // doesn't know about is a marker pair nothing regenerates,
    // which is exactly how a second, hand-maintained table would
    // survive a regen and drift — so a table lives inside a pair
    // this list names, or it isn't the canonical one.
    //
    // When this fails, the code is right and the doc is stale —
    // rerun with `OUTL_UPDATE_PARITY_DOC=1` (below) rather than
    // editing either table by hand.
    //
    // The doc this replaces was hand-written and wrong in three
    // places at once: it claimed the desktop bound `y r` and `:`
    // (no handler for either) and listed mobile undo / redo as
    // "toolbar" (issue #14, still open). A table a human
    // maintains is a table that disagrees with the build.
    let regions: [(&str, &str, String); 2] = [
        (
            "<!-- BEGIN GENERATED: client-parity -->",
            "<!-- END GENERATED: client-parity -->",
            parity_table_markdown(),
        ),
        (
            "<!-- BEGIN GENERATED: capability-parity -->",
            "<!-- END GENERATED: capability-parity -->",
            crate::capability_support::capability_parity_table_markdown(),
        ),
    ];

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/client-parity.md");
    let doc = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));

    // Regenerate rather than hand-edit:
    //     OUTL_UPDATE_PARITY_DOC=1 cargo test -p outl-shortcuts
    if std::env::var_os("OUTL_UPDATE_PARITY_DOC").is_some() {
        let mut updated = String::new();
        let mut cursor = 0;
        for (begin, end, expected) in &regions {
            let begin_at = doc[cursor..]
                .find(begin)
                .unwrap_or_else(|| panic!("{path} has no {begin} marker"))
                + cursor;
            let content_start = begin_at + begin.len();
            let end_at = doc[content_start..]
                .find(end)
                .unwrap_or_else(|| panic!("{path} has no {end} marker"))
                + content_start;
            updated.push_str(&doc[cursor..begin_at]);
            updated.push_str(begin);
            updated.push_str("\n\n");
            updated.push_str(expected.trim());
            updated.push('\n');
            updated.push_str(end);
            cursor = end_at + end.len();
        }
        updated.push_str(&doc[cursor..]);
        std::fs::write(path, updated).expect("cannot write the parity doc");
        return;
    }

    let mut cursor = 0;
    for (begin, end, expected) in &regions {
        let begin_at = doc[cursor..]
            .find(begin)
            .unwrap_or_else(|| panic!("{path} has no {begin} marker"))
            + cursor;
        let content_start = begin_at + begin.len();
        let end_at = doc[content_start..]
            .find(end)
            .unwrap_or_else(|| panic!("{path} has no {end} marker"))
            + content_start;
        let in_doc = doc[content_start..end_at].trim();
        assert_eq!(
            in_doc,
            expected.trim(),
            "docs/client-parity.md's {begin} … {end} region is out of date \n\
             — regenerate with `OUTL_UPDATE_PARITY_DOC=1 cargo test -p outl-shortcuts`",
        );
        cursor = end_at + end.len();
    }
}
