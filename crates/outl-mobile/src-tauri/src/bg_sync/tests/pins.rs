//! Contract pins: every name and code something else matches on.
//!
//! Three readers hold a copy of these strings and none of them shares a
//! compiler with this crate: the Swift outcome table, the TypeScript mirror
//! (`src/lib/bg-sync-windows.ts`) and anyone reading `bg-sync-windows.json`
//! off a device. A drift is not an error anywhere, just a window the settings
//! screen cannot describe, or one iOS is told succeeded.

use std::collections::BTreeSet;

use super::super::drive::TrafficDelta;
use super::window_log::{BgSyncWindow, WindowLog, LOG_FILE};
use super::*;

/// `case <name> = <n>` lines of a Swift enum in `OutlKit`'s `BackgroundSync`
/// folder, off disk. Read, not restated: a literal in this file would stay
/// green whatever the Swift said.
fn swift_cases(file: &str) -> Vec<(String, i64)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../swift/OutlKit/Sources/OutlKit/BackgroundSync")
        .join(file);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("case ")?;
            let (name, value) = rest.split_once(" = ")?;
            Some((name.trim().to_string(), value.trim().parse().ok()?))
        })
        .collect()
}

/// `transportNotReady` → `transport_not_ready`.
fn snake_case(camel: &str) -> String {
    let mut out = String::new();
    for c in camel.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

#[test]
fn the_swift_outcome_table_matches_the_rust_codes_and_names() {
    let swift: BTreeSet<(String, i64)> = swift_cases("BackgroundSyncOutcome.swift")
        .into_iter()
        .map(|(name, code)| (snake_case(&name), code))
        .collect();
    let rust: BTreeSet<(String, i64)> = BgOutcome::ALL
        .iter()
        .map(|o| (o.as_str().to_string(), i64::from(o.code())))
        .collect();
    assert!(
        swift.len() >= 7,
        "the parser found {} cases in the Swift file",
        swift.len()
    );
    assert_eq!(
        swift, rust,
        "BackgroundSyncOutcome.swift and BgOutcome disagree"
    );
}

#[test]
fn the_swift_window_kinds_match_the_rust_codes() {
    let swift: BTreeSet<(String, i64)> = swift_cases("BackgroundWindowKind.swift")
        .into_iter()
        .map(|(name, code)| (snake_case(&name), code))
        .collect();
    let rust: BTreeSet<(String, i64)> = (0u8..=2)
        .map(|code| {
            (
                WindowKind::from_code(code).as_str().to_string(),
                i64::from(code),
            )
        })
        .collect();
    assert_eq!(swift.len(), 3, "the parser found {swift:?}");
    assert_eq!(swift, rust);
    // Android's kind is internal, so no code reaches it from the FFI.
    for code in 3u8..=255 {
        assert_eq!(WindowKind::from_code(code), WindowKind::Unknown);
    }
}

#[test]
fn outcome_codes_round_trip_and_only_two_succeed() {
    for (i, outcome) in BgOutcome::ALL.iter().enumerate() {
        assert_eq!(outcome.code(), i as i32, "codes are the table order");
        assert_eq!(BgOutcome::from_code(outcome.code()), Some(*outcome));
    }
    assert_eq!(BgOutcome::from_code(-1), None);
    assert_eq!(BgOutcome::from_code(7), None);
    let ok: Vec<_> = BgOutcome::ALL.iter().filter(|o| o.succeeded()).collect();
    assert_eq!(ok, [&BgOutcome::Synced, &BgOutcome::NothingPending]);
}

#[test]
fn outcome_names_on_the_wire_are_the_documented_snake_case() {
    let names = [
        (BgOutcome::Synced, "synced"),
        (BgOutcome::NothingPending, "nothing_pending"),
        (BgOutcome::TransportNotReady, "transport_not_ready"),
        (BgOutcome::NoTransport, "no_transport"),
        (BgOutcome::TimedOut, "timed_out"),
        (BgOutcome::Expired, "expired"),
        (BgOutcome::Unreachable, "unreachable"),
    ];
    assert_eq!(names.len(), BgOutcome::ALL.len());
    for (outcome, name) in names {
        assert_eq!(
            serde_json::to_string(&outcome).expect("json"),
            format!("\"{name}\"")
        );
        assert_eq!(
            outcome.as_str(),
            name,
            "the log line spells it the same way"
        );
    }
}

#[test]
fn kind_names_on_the_wire_are_the_documented_lowercase() {
    let names = [
        (WindowKind::Refresh, "refresh"),
        (WindowKind::Processing, "processing"),
        (WindowKind::Flush, "flush"),
        (WindowKind::Android, "android"),
        (WindowKind::Unknown, "unknown"),
    ];
    for (kind, name) in names {
        assert_eq!(
            serde_json::to_string(&kind).expect("json"),
            format!("\"{name}\"")
        );
        assert_eq!(kind.as_str(), name);
    }
    let from_a_newer_build: WindowKind = serde_json::from_str("\"widget\"").expect("tolerant");
    assert_eq!(from_a_newer_build, WindowKind::Unknown);
}

fn example() -> BgSyncWindow {
    BgSyncWindow {
        started_at: "2026-12-07T09:30:00.123Z".to_string(),
        duration_ms: 3200,
        kind: WindowKind::Refresh,
        outcome: BgOutcome::Synced,
        started_transport: true,
        peers_reached: Some(1),
        ops_received: Some(12),
        ops_sent: Some(0),
    }
}

/// The record, key for key and in order, exactly as the frontend's
/// `BgSyncWindow` interface declares it.
#[test]
fn a_record_serializes_to_exactly_the_documented_json() {
    let json = serde_json::to_string(&example()).expect("json");
    assert_eq!(
        json,
        r#"{"started_at":"2026-12-07T09:30:00.123Z","duration_ms":3200,"kind":"refresh","outcome":"synced","started_transport":true,"peers_reached":1,"ops_received":12,"ops_sent":0}"#
    );
    let back: BgSyncWindow = serde_json::from_str(&json).expect("parse");
    assert_eq!(back, example());
}

/// `null` is "unavailable" and `0` is "looked and found nothing"; the two must
/// not collapse into each other on the wire.
#[test]
fn unavailable_counts_are_null_and_a_real_zero_is_not() {
    let mut unavailable = example();
    unavailable.peers_reached = None;
    unavailable.ops_received = None;
    unavailable.ops_sent = None;
    let value = serde_json::to_value(&unavailable).expect("json");
    let keys: BTreeSet<&str> = value
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            "started_at",
            "duration_ms",
            "kind",
            "outcome",
            "started_transport",
            "peers_reached",
            "ops_received",
            "ops_sent",
        ]),
        "the key set is present even when the counts are not"
    );
    for key in ["peers_reached", "ops_received", "ops_sent"] {
        assert!(value[key].is_null(), "{key} is null, not absent and not 0");
    }
    assert_eq!(
        serde_json::to_value(example()).expect("json")["ops_sent"],
        0
    );
}

#[test]
fn the_file_is_a_version_and_a_windows_array_and_nothing_else() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = WindowLog::new();
    log.set_dir(dir.path().to_path_buf());
    let id = log.begin(WindowKind::Refresh);
    log.finish(id, WindowResult::without_transport(BgOutcome::NoTransport));
    let raw = std::fs::read(dir.path().join(LOG_FILE)).expect("read");
    let value: serde_json::Value = serde_json::from_slice(&raw).expect("json");
    let keys: BTreeSet<&str> = value
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, BTreeSet::from(["version", "windows"]));
    assert_eq!(value["version"], 1);
    assert!(value["windows"][0]["peers_reached"].is_null());
}

#[test]
fn started_at_is_utc_rfc3339_with_milliseconds_and_z() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = WindowLog::new();
    log.set_dir(dir.path().to_path_buf());
    let id = log.begin(WindowKind::Refresh);
    log.finish(id, WindowResult::failed());
    let at = window_log::read(dir.path()).remove(0).started_at;
    // 2026-12-07T09:30:00.123Z
    assert_eq!(at.len(), 24, "{at}");
    assert!(at.ends_with('Z'), "{at}");
    assert_eq!(at.as_bytes()[19], b'.', "{at}");
    assert!(chrono::DateTime::parse_from_rfc3339(&at).is_ok(), "{at}");
}

#[test]
fn the_window_line_has_exactly_the_documented_shape() {
    assert_eq!(
        example().log_line(),
        "bg-sync window kind=refresh outcome=synced dur=3.2s started_transport=true peers=1 rx=12 tx=0"
    );
    let unavailable = BgSyncWindow {
        started_at: "2026-12-07T09:30:00.123Z".to_string(),
        duration_ms: 12_000,
        kind: WindowKind::Flush,
        outcome: BgOutcome::TransportNotReady,
        started_transport: true,
        peers_reached: None,
        ops_received: None,
        ops_sent: None,
    };
    assert_eq!(
        unavailable.log_line(),
        "bg-sync window kind=flush outcome=transport_not_ready dur=12.0s started_transport=true peers=n/a rx=n/a tx=n/a"
    );
}

/// A traffic delta of zero is a real answer and prints as one.
#[test]
fn a_zero_delta_prints_zero_not_n_a() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = WindowLog::new();
    log.set_dir(dir.path().to_path_buf());
    let id = log.begin(WindowKind::Processing);
    let zero = TrafficDelta {
        peers_reached: 0,
        ops_received: 0,
        ops_sent: 0,
    };
    log.finish(
        id,
        WindowResult {
            outcome: BgOutcome::NothingPending,
            started_transport: false,
            traffic: Some(zero),
        },
    );
    let line = window_log::read(dir.path()).remove(0).log_line();
    assert!(line.ends_with("peers=0 rx=0 tx=0"), "{line}");
}

/// The TypeScript half of the wire contract, read off disk.
///
/// `BgSyncWindow` is declared in this crate and mirrored in
/// `src/lib/bg-sync-windows.ts`, outside the files `outl-tauri-shared`'s wire
/// pins scan, so nothing else would notice a key renamed on one side. The
/// frontend reads `kind` and `outcome` by string and `null` as "unavailable",
/// so a drift is a settings row that says the wrong thing, not an error.
#[test]
fn the_typescript_mirror_matches_the_wire_shape() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/bg-sync-windows.ts");
    let ts = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));

    // `export type <name> = "a" | "b";` → {"a", "b"}
    let union = |name: &str| -> BTreeSet<String> {
        let rest = ts
            .split_once(&format!("export type {name} ="))
            .unwrap_or_else(|| panic!("no `export type {name}` in the TypeScript mirror"))
            .1;
        let body = rest.split_once(';').expect("a union ends in `;`").0;
        body.split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect()
    };
    let rust_outcomes: BTreeSet<String> = BgOutcome::ALL
        .iter()
        .map(|o| o.as_str().to_string())
        .collect();
    assert_eq!(union("BgWindowOutcome"), rust_outcomes);
    let rust_kinds: BTreeSet<String> = [
        WindowKind::Refresh,
        WindowKind::Processing,
        WindowKind::Flush,
        WindowKind::Android,
        WindowKind::Unknown,
    ]
    .iter()
    .map(|k| k.as_str().to_string())
    .collect();
    assert_eq!(union("BgWindowKind"), rust_kinds);

    // The interface's keys, and which of them may be `null`.
    let body = ts
        .split_once("export interface BgSyncWindow {")
        .expect("the TypeScript mirror declares BgSyncWindow")
        .1
        .split_once("\n}")
        .expect("the interface closes")
        .0;
    let mut keys = BTreeSet::new();
    let mut nullable = BTreeSet::new();
    for line in body.lines().map(str::trim) {
        if line.is_empty()
            || line.starts_with("/**")
            || line.starts_with('*')
            || line.starts_with("//")
        {
            continue;
        }
        let (key, ty) = line.split_once(':').expect("`key: type;`");
        keys.insert(key.trim().to_string());
        if ty.contains("| null") {
            nullable.insert(key.trim().to_string());
        }
    }
    let record = serde_json::to_value(example()).expect("json");
    let rust_keys: BTreeSet<String> = record
        .as_object()
        .expect("object")
        .keys()
        .cloned()
        .collect();
    assert_eq!(
        keys, rust_keys,
        "BgSyncWindow in TypeScript and in Rust disagree"
    );
    let rust_nullable: BTreeSet<String> = ["peers_reached", "ops_received", "ops_sent"]
        .iter()
        .map(|k| k.to_string())
        .collect();
    assert_eq!(
        nullable, rust_nullable,
        "the counts are the only nullable keys"
    );
}

/// The Console sink is a symbol two languages must spell the same: Rust
/// declares `outl_ios_log_line`, Swift defines it with `@_cdecl`. A rename on
/// one side is not a compile error anywhere, only an iOS link failure (or, if
/// the declaration is dropped, a window line that never reaches the Console).
#[test]
fn the_console_symbol_is_declared_in_rust_and_defined_in_swift() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let swift = std::fs::read_to_string(
        manifest.join("gen/apple/Sources/outl-mobile/OutlBackgroundRefresh.swift"),
    )
    .expect("OutlBackgroundRefresh.swift is readable");
    let rust = std::fs::read_to_string(manifest.join("src/bg_sync/console.rs"))
        .expect("console.rs is readable");
    assert!(
        swift.contains("@_cdecl(\"outl_ios_log_line\")"),
        "Swift no longer defines outl_ios_log_line"
    );
    assert!(
        rust.contains("fn outl_ios_log_line("),
        "Rust no longer declares outl_ios_log_line"
    );
}
