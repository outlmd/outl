//! Tests for [`super::capability_support`].
//!
//! Its own file for the reason [`super::why`] is: the parent sits
//! against the 600-line guard and the `match` is what a reader comes
//! for. Same arrangement as `outl-actions`' `outline/tests.rs`.

use super::*;
use crate::support::Client;

#[test]
fn backlink_inline_edit_is_full_on_every_client_and_opening_the_source_is_its_own_row() {
    let s = capability_support(Capability::BacklinkInlineEdit);
    // The TUI used to be `Partial` because nothing in its panel opened
    // the page a row's block lives on. `g o` is that gesture, and it is
    // recorded as `BacklinkOpenContext`, so this row is `Full` again.
    assert!(matches!(s.tui, Full));
    let open = capability_support(Capability::BacklinkOpenContext);
    assert!(matches!(open.tui, Full));
    assert!(matches!(open.desktop, Full));
    assert!(matches!(open.mobile, Full));
    // The chord half: mobile has none, and says what to tap instead.
    let chord = crate::support::support(crate::Action::OpenBacklinkContext);
    assert!(matches!(chord.tui, Support::Full));
    assert!(matches!(chord.desktop, Support::Full));
    assert!(chord
        .mobile
        .nudge()
        .is_some_and(|why| why.contains("breadcrumb")));
    assert!(matches!(s.desktop, Full));
    // `Full` on mobile is a claim about those nine, never about a
    // one-tap finish: `Action::MarkDone` owns that one and says
    // `Missing` here, and two catalogs may not disagree about the
    // same operation.
    assert!(matches!(s.mobile, Full));
    assert!(matches!(
        crate::support::support(crate::Action::MarkDone).mobile,
        Support::Missing(_)
    ));
}

#[test]
fn only_the_tui_lacks_a_blockquote_gesture_and_it_names_the_marker() {
    let s = capability_support(Capability::BlockquoteToggle);
    // Both GUI clients reach `toggle_quote` through `/quote`, which
    // `@outl/shared/slash`'s `createNativeSlashOps` owns for the two.
    assert!(matches!(s.desktop, Full));
    assert!(matches!(s.mobile, Full));
    let Support::Missing(why) = s.tui else {
        panic!("the TUI reaches no quote gesture — the row has to say so");
    };
    assert!(
        why.contains("> "),
        "the nudge has to name the marker a user can type instead: {why:?}",
    );
}

#[test]
fn the_slash_menu_and_its_date_picker_reach_every_client() {
    for cap in [Capability::SlashCommandMenu, Capability::SlashDatePicker] {
        let s = capability_support(cap);
        assert!(matches!(s.tui, Full), "{cap:?} on the TUI");
        assert!(matches!(s.desktop, Full), "{cap:?} on the desktop");
        // The phone answers `/` in a page's own blocks and not in a
        // "Linked from" row, which the desktop and the TUI both edit
        // with the menu. That difference has to reach the user.
        let Support::Partial(why) = s.mobile else {
            panic!("{cap:?} on mobile: a linked row has no `/` menu, so it is not `Full`");
        };
        assert!(
            why.contains("Linked from"),
            "the nudge has to name where the menu is missing: {why:?}",
        );
    }
    // Inserting a date is not navigating to one: the TUI's picker
    // writes `[[YYYY-MM-DD]]` and opens nothing, so `Calendar` keeps its
    // own verdict rather than borrowing this row's.
    assert!(matches!(
        capability_support(Capability::Calendar).tui,
        Partial(_)
    ));
}

#[test]
fn dragging_across_blocks_selects_them_on_the_desktop_and_mobile_names_its_gesture() {
    let s = capability_support(Capability::DragToSelectBlocks);
    assert!(matches!(s.desktop, Full));
    // Mobile grows a range by touch, so the nudge has to name the
    // menu row that starts one rather than a pointer gesture it lacks.
    let Support::Partial(why) = s.mobile else {
        panic!("mobile selects blocks by long-press, not by dragging: it is Partial");
    };
    assert!(
        why.contains("Select blocks"),
        "the nudge has to name the long-press row: {why:?}"
    );
    // The TUI drags too, behind the opt-in `[tui] mouse_capture`
    // (`outl-tui/src/actions/mouse.rs`), so it is Partial, never
    // NotApplicable, and the nudge names the setting.
    let Support::Partial(why) = s.tui else {
        panic!("the TUI drags to select under mouse_capture: it is Partial");
    };
    assert!(
        why.contains("mouse_capture"),
        "the nudge has to name the setting: {why:?}"
    );
}

#[test]
fn copying_one_link_is_desktop_only_and_says_so_elsewhere() {
    let s = capability_support(Capability::CopyInlineTarget);
    assert!(matches!(s.desktop, Full));
    assert!(matches!(s.tui, Support::Missing(_)));
    assert!(matches!(s.mobile, Support::Missing(_)));
}

#[test]
fn the_image_viewer_is_mobile_only_and_the_desktop_gap_is_recorded() {
    let s = capability_support(Capability::ImageViewer);
    assert!(matches!(s.mobile, Full));
    assert!(matches!(s.desktop, Support::Missing(_)));
    assert!(matches!(s.tui, NotApplicable(_)));
}

#[test]
fn text_size_follows_the_system_on_mobile_and_the_terminal_owns_it_on_the_tui() {
    let s = capability_support(Capability::TextSize);
    assert!(matches!(s.mobile, Full));
    assert!(matches!(s.tui, Support::Native(_)));
    // Settings → Font size is saved and never applied (issue #631), so
    // the desktop cannot claim `Full` on the strength of a dead control.
    let Support::Missing(why) = s.desktop else {
        panic!("the desktop's font size control does nothing yet: it is Missing");
    };
    assert!(
        why.contains("#631"),
        "the nudge has to point at the issue: {why:?}"
    );
}

#[test]
fn the_desktop_has_a_task_list() {
    assert!(matches!(
        capability_support(Capability::TaskList).desktop,
        Support::Full
    ));
}

#[test]
fn every_client_declares_support_for_every_capability() {
    // The `match` in `capability_support` is exhaustive, so this
    // cannot fail for a missing arm — it fails for a missing
    // *variant* in `Capability::ALL`, which would silently shrink
    // every other test in this module and the parity table with
    // it. Mirrors `support`'s `every_client_declares_support_for_every_action`.
    for cap in Capability::ALL {
        let s = capability_support(*cap);
        for client in Client::ALL {
            let _ = s.get(client);
        }
    }
    assert_eq!(Capability::ALL.len(), 40, "Capability::ALL changed size");
}

#[test]
fn every_degraded_capability_explains_itself() {
    for cap in Capability::ALL {
        let s = capability_support(*cap);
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
                "{cap:?} on {client:?} has an empty reason",
            );
        }
    }
}

#[test]
fn capability_nudges_are_written_for_the_user_not_the_developer() {
    // Reuses `support`'s DEV_WORDS list rather than copying it —
    // a second, drifting list of banned words would be its own
    // instance of the problem this whole RFC is about.
    for cap in Capability::ALL {
        let s = capability_support(*cap);
        for client in Client::ALL {
            let Some(why) = s.get(client).nudge() else {
                continue;
            };
            let lower = why.to_lowercase();
            for bad in crate::support::DEV_WORDS {
                assert!(
                    !lower.contains(bad),
                    "nudge for {cap:?} on {client:?} says {bad:?} — \
                     write what the user can do instead: {why:?}",
                );
            }
            assert!(
                why.len() > 20,
                "nudge for {cap:?} on {client:?} is too terse to help: {why:?}",
            );
        }
    }
}

#[test]
fn no_capability_is_out_of_reach_on_every_client() {
    for cap in Capability::ALL {
        if CLI_ONLY.iter().any(|(declared, _)| declared == cap) {
            continue;
        }
        let s = capability_support(*cap);
        assert!(
            Client::ALL.iter().any(|c| s.get(*c).is_reachable()),
            "{cap:?} is unreachable on every client — if that is deliberate because \
             its only surface is the CLI, add it to CLI_ONLY with the reason",
        );
    }
}

#[test]
fn a_cli_only_capability_is_declared_with_a_reason_and_really_unreachable() {
    for (cap, reason) in CLI_ONLY {
        assert!(
            reason.len() > 20,
            "{cap:?} is exempted from the reachability rule without a real reason",
        );
        let s = capability_support(*cap);
        assert!(
            !Client::ALL.iter().any(|c| s.get(*c).is_reachable()),
            "{cap:?} is on CLI_ONLY but a client reaches it — drop the row, or the \
             exemption starts hiding a real gap",
        );
    }
}

#[test]
fn the_journal_stream_is_full_on_the_guis_and_partial_on_the_tui_with_the_why() {
    let s = capability_support(Capability::JournalStream);
    assert!(matches!(s.desktop, Full));
    assert!(matches!(s.mobile, Full));
    let Support::Partial(why) = s.tui else {
        panic!("the TUI shows one day at a time: the row is Partial");
    };
    assert!(
        why.contains("one day at a time") && why.contains("previous day"),
        "the nudge has to say what the TUI does instead: {why:?}",
    );
}

#[test]
fn backlink_filter_is_edited_on_the_desktop_and_shown_on_the_phone() {
    let s = capability_support(Capability::BacklinkFilter);
    assert!(matches!(s.desktop, Full));
    // The phone shows the synced filter and removes a clause, it cannot add one.
    assert!(matches!(s.mobile, Partial(_)));
    assert!(matches!(s.tui, Missing(_)));
    for client in [Client::Tui, Client::Mobile] {
        let why = s
            .get(client)
            .nudge()
            .expect("a client short of Full explains itself");
        assert!(why.contains("desktop app"), "{client:?}: {why}");
        // The filter travels with the page now: no sentence may say it stays put.
        assert!(
            !why.contains("on that computer") && !why.contains("this device"),
            "{client:?}: {why}",
        );
    }
    let phone = s.mobile.nudge().expect("Partial carries a sentence");
    assert!(
        phone.contains('×'),
        "the phone sentence names the control: {phone}"
    );
}

#[test]
fn toggle_backlinks_states_each_client_honestly() {
    let s = crate::support::support(crate::Action::ToggleBacklinks);
    // The terminal hides the whole panel: not the same thing as a fold.
    assert!(matches!(s.tui, Support::Partial(_)));
    assert!(matches!(s.desktop, Support::Full));
    assert!(matches!(s.mobile, Support::Missing(_)));
    assert!(s.tui.nudge().is_some_and(|why| why.contains("hides")));
    assert!(s.mobile.nudge().is_some_and(|why| why.contains("fold")));
    // A fold made elsewhere is synced, so both sentences say what they ignore.
    assert!(s.tui.nudge().is_some_and(|why| why.contains("fold")));
    assert!(s
        .mobile
        .nudge()
        .is_some_and(|why| why.contains("desktop app")));
}

/// Render the capability parity table that `docs/client-parity.md`
/// carries below the [`Action`](crate::Action) one, so the doc is a
/// projection of the code rather than a second copy of it.
///
/// Test-only, for the same reason as
/// `support::parity_table_markdown`: this crate links into the
/// mobile binary, so the doc generator does not belong in its public
/// surface.
pub(crate) fn capability_parity_table_markdown() -> String {
    let mut out = String::from("| Capability | TUI | Desktop | Mobile |\n|---|---|---|---|\n");
    for cap in Capability::ALL {
        let s = capability_support(*cap);
        out.push_str(&format!(
            "| `{:?}` | {} | {} | {} |\n",
            cap,
            crate::support::cell(s.tui),
            crate::support::cell(s.desktop),
            crate::support::cell(s.mobile),
        ));
    }
    out
}
