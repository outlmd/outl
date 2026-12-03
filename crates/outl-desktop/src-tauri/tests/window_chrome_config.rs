//! The macOS window chrome lives in `tauri.macos.conf.json`, and nowhere else.
//!
//! Tauri merges a platform config over `tauri.conf.json` as a JSON merge
//! patch (RFC 7396), and a patch array replaces the base array wholesale.
//! So the macOS file restates the whole "main" entry, the same way
//! `tauri.windows.conf.json` does, and these tests pin that the restatement
//! is the base entry plus the chrome keys and nothing else: a size or title
//! edited in one file and not the other would ship a different window on
//! one platform, silently.
//!
//! The frontend half of the contract is `src/lib/window-chrome.ts`: it marks
//! `<html data-window-chrome="mac-vibrant">` on macOS, and `styles.css` only
//! makes the page transparent under that mark. A transparent page in an
//! opaque window paints the window's background, which is harmless; an
//! opaque page in a vibrant window hides the material, which is what Linux
//! and Windows get, on purpose.

use serde_json::{json, Value};

const BASE: &str = include_str!("../tauri.conf.json");
const MACOS: &str = include_str!("../tauri.macos.conf.json");
const MANIFEST: &str = include_str!("../Cargo.toml");

fn main_entry(config: &Value) -> Value {
    config["app"]["windows"]
        .as_array()
        .and_then(|windows| windows.iter().find(|w| w["label"] == "main"))
        .cloned()
        .expect("config must declare a \"main\" window")
}

fn parse(raw: &str, name: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|err| panic!("{name} must parse: {err}"))
}

/// The keys only the macOS window carries, and their values.
fn macos_chrome() -> Value {
    json!({
        // Content runs under the title bar; the traffic lights float over
        // the sidebar instead of sitting in a grey strip above it.
        "titleBarStyle": "Overlay",
        "hiddenTitle": true,
        // Vertically centred on the chrome capsule row (`top-3`), so the
        // lights and the sidebar toggle read as one row.
        "trafficLightPosition": { "x": 18, "y": 24 },
        // The material needs a window the webview does not paint over.
        "transparent": true,
        "windowEffects": {
            "effects": ["sidebar"],
            "state": "followsWindowActiveState"
        }
    })
}

#[test]
fn the_macos_main_window_is_the_base_entry_plus_the_chrome_keys() {
    let base = main_entry(&parse(BASE, "tauri.conf.json"));
    let macos = main_entry(&parse(MACOS, "tauri.macos.conf.json"));

    let mut expected = base.clone();
    let expected_obj = expected
        .as_object_mut()
        .expect("a window entry is a JSON object");
    for (key, value) in macos_chrome().as_object().expect("chrome is an object") {
        assert!(
            !base.as_object().is_some_and(|b| b.contains_key(key)),
            "tauri.conf.json must not carry the macOS-only key {key}: Linux reads it too"
        );
        expected_obj.insert(key.clone(), value.clone());
    }

    assert_eq!(
        macos, expected,
        "tauri.macos.conf.json's \"main\" must be tauri.conf.json's plus the chrome keys"
    );
}

#[test]
fn the_macos_main_window_parses_as_a_tauri_window_config() {
    // `WindowConfig` denies unknown fields, so a misspelt key fails here
    // instead of being ignored at launch with a window that looks like before.
    let macos = main_entry(&parse(MACOS, "tauri.macos.conf.json"));
    let window: tauri::utils::config::WindowConfig =
        serde_json::from_value(macos).expect("the macOS main entry is a valid WindowConfig");
    assert!(window.transparent);
    assert!(window.hidden_title);
    assert!(window.window_effects.is_some());
}

#[test]
fn the_brand_first_frame_survives_on_macos() {
    // The native window is painted before the webview exists. Dropping
    // `backgroundColor` from the macOS entry would make that frame the
    // bare material instead of the brand.
    let macos = main_entry(&parse(MACOS, "tauri.macos.conf.json"));
    assert_eq!(macos["backgroundColor"], "#0c0814");
}

#[test]
fn the_private_api_switch_and_the_cargo_feature_agree() {
    // A transparent window on macOS is behind Tauri's `macos-private-api`.
    // The config flag sits in the base file, not the macOS one: the Tauri
    // CLI rewrites the `tauri` dependency's features from the config it
    // reads, and on Linux it would strip a feature only the macOS file asked
    // for. The flag is inert off macOS.
    let base = parse(BASE, "tauri.conf.json");
    assert_eq!(base["app"]["macOSPrivateApi"], true);

    let manifest: toml_like::Manifest = toml_like::parse(MANIFEST);
    assert!(
        manifest
            .tauri_features
            .iter()
            .any(|f| f == "macos-private-api"),
        "Cargo.toml's tauri dependency must enable macos-private-api, found {:?}",
        manifest.tauri_features
    );
}

/// Just enough of `Cargo.toml` to read the `tauri` line under
/// `[dependencies]`, without a TOML dependency for one assertion.
mod toml_like {
    pub struct Manifest {
        pub tauri_features: Vec<String>,
    }

    pub fn parse(raw: &str) -> Manifest {
        let mut section = "";
        for line in raw.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                section = line;
                continue;
            }
            if section == "[dependencies]" && line.starts_with("tauri ") {
                let features = line
                    .split_once("features")
                    .and_then(|(_, rest)| rest.split_once('['))
                    .and_then(|(_, rest)| rest.split_once(']'))
                    .map(|(list, _)| list)
                    .unwrap_or("");
                return Manifest {
                    tauri_features: features
                        .split(',')
                        .map(|f| f.trim().trim_matches('"').to_string())
                        .filter(|f| !f.is_empty())
                        .collect(),
                };
            }
        }
        Manifest {
            tauri_features: Vec::new(),
        }
    }
}
