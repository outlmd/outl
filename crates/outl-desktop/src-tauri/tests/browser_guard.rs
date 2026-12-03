//! The browser-accelerator guard never takes a key from the catalog.
//!
//! `src/lib/browser-guard.ts` calls `preventDefault` on every chord in
//! `src/lib/browser-guard.chords.json`, in any mode. The dispatcher, on a
//! binding the desktop has no handler for, deliberately leaves the key's
//! default alone so the OS or the textarea can process it. A guarded chord
//! bound to such an action would override that decision silently, so the
//! rule is: a guarded chord is either unbound, or every binding that uses
//! it is one the desktop performs (`Full` / `Partial`, which
//! `shortcuts.support.test.ts` pins to a handler that `preventDefault`s
//! anyway).

use outl_shortcuts::{default_bindings, support, Chord, Key, Modifiers, Support};
use serde::Deserialize;

#[derive(Deserialize)]
struct Row {
    chord: Chord,
    why: String,
}

fn guarded() -> Vec<Row> {
    serde_json::from_str(include_str!("../../src/lib/browser-guard.chords.json"))
        .expect("browser-guard.chords.json parses as the wire Chord shape")
}

#[test]
fn the_table_parses_and_is_not_empty() {
    let rows = guarded();
    assert!(rows.len() > 10, "only {} rows", rows.len());
    assert!(rows
        .iter()
        .any(|r| r.chord == Chord::new(Modifiers::NONE, Key::Function(5))));
}

#[test]
fn no_guarded_chord_shadows_a_catalog_binding() {
    let rows = guarded();
    let mut offenders = Vec::new();
    for binding in default_bindings() {
        for chord in &binding.chord.0 {
            let Some(row) = rows.iter().find(|r| &r.chord == chord) else {
                continue;
            };
            match support(binding.action).desktop {
                Support::Full | Support::Partial(_) => {}
                other => offenders.push(format!(
                    "{:?} ({}) is guarded, but {:?} binds {:?} in {:?} and the desktop verdict is {other:?}",
                    chord, row.why, binding.description, binding.action, binding.mode
                )),
            }
        }
    }
    assert!(offenders.is_empty(), "{offenders:#?}");
}

/// Select-all is the catalog's (`SelectAllBlocks`) and the text field's.
#[test]
fn select_all_is_never_guarded() {
    let rows = guarded();
    for mods in [Modifiers::CTRL, Modifiers::META] {
        let chord = Chord::new(mods, Key::char('a'));
        assert!(rows.iter().all(|r| r.chord != chord), "{chord:?}");
    }
}
