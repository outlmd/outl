use super::*;

const VALID: &str = r#"{
    "id": "app.outl.examples.todo-archiver",
    "name": "Todo Archiver",
    "version": "1.2.0",
    "api": "^1.0",
    "engines": { "outl": ">=0.7.0" },
    "main": "index.js",
    "capabilities": ["op-hook", "slash-command", "keybinding", "config-schema"],
    "permissions": ["read-page", "submit-op", "storage:local"],
    "contributes": {
        "commands": [{ "id": "todo-archive-done", "title": "Archive DONE blocks" }],
        "keybindings": [{ "command": "todo-archive-done", "key": "Ctrl+T A", "when": "tui" }],
        "configSchema": "config.schema.json"
    },
    "author": { "name": "Avelino", "url": "https://avelino.run" },
    "license": "MIT",
    "category": "productivity"
}"#;

#[test]
fn parses_a_valid_manifest() {
    let m = PluginManifest::parse(VALID.as_bytes()).unwrap();
    assert_eq!(m.id, "app.outl.examples.todo-archiver");
    assert_eq!(m.version, Version::new(1, 2, 0));
    assert_eq!(m.capabilities.len(), 4);
    assert_eq!(
        m.contributes.config_schema.as_deref(),
        Some("config.schema.json")
    );
    assert_eq!(m.meta.author.unwrap().display_name(), "Avelino");
}

#[test]
fn author_accepts_npm_string_form() {
    let json = VALID.replace(
        r#"{ "name": "Avelino", "url": "https://avelino.run" }"#,
        r#""Avelino <avelinorun@gmail.com>""#,
    );
    let m = PluginManifest::parse(json.as_bytes()).unwrap();
    assert_eq!(m.meta.author.unwrap().display_name(), "Avelino");
}

/// The shipped example plugin's manifest must always pass the validator —
/// it is the canonical template authors copy.
#[test]
fn example_plugin_manifest_is_valid() {
    const EXAMPLE: &str = include_str!("../../../examples/todo-archiver/plugin.json");
    let m = PluginManifest::parse(EXAMPLE.as_bytes()).unwrap();
    assert_eq!(m.id, "app.outl.examples.todo-archiver");
    assert!(m.is_api_compatible(&semver::Version::new(1, 0, 0)));
}

#[test]
fn api_compat_is_range_based() {
    let m = PluginManifest::parse(VALID.as_bytes()).unwrap();
    assert!(m.is_api_compatible(&Version::new(1, 4, 0)));
    assert!(!m.is_api_compatible(&Version::new(2, 0, 0)));
}

#[test]
fn an_unknown_capability_is_named_not_buried_in_serde() {
    let json = VALID.replace("\"op-hook\"", "\"future-cap\"");
    let err = PluginManifest::parse(json.as_bytes()).unwrap_err();
    assert!(matches!(&err, PluginError::Capability(l) if l == "future-cap"));
    assert!(err.to_string().contains("needs a newer outl"));
}

#[test]
fn rejects_non_reverse_dns_id() {
    let json = VALID.replace("app.outl.examples.todo-archiver", "todoarchiver");
    assert!(PluginManifest::parse(json.as_bytes()).is_err());
}

#[test]
fn rejects_uppercase_id() {
    let json = VALID.replace("app.outl.examples.todo-archiver", "run.Avelino.Todo");
    assert!(PluginManifest::parse(json.as_bytes()).is_err());
}

#[test]
fn rejects_empty_main() {
    let json = VALID.replace("\"index.js\"", "\"\"");
    assert!(PluginManifest::parse(json.as_bytes()).is_err());
}

#[test]
fn rejects_main_path_traversal() {
    // `main` is joined onto the plugin dir on install + every load, so a
    // traversal / absolute path must be rejected (it would read/write
    // outside `.outl/plugins/<id>/`).
    for evil in [
        "../../etc/passwd",
        "../index.js",
        "a/../../b.js",
        "/etc/passwd",
        "\\\\server\\share",
        "..\\\\windows\\\\x",
        "~/secret",
        "C:/x.js",
    ] {
        let json = VALID.replace("\"index.js\"", &format!("\"{evil}\""));
        assert!(
            PluginManifest::parse(json.as_bytes()).is_err(),
            "main `{evil}` must be rejected"
        );
    }
}

#[test]
fn rejects_config_schema_traversal() {
    let json = VALID.replace(
        "\"configSchema\": \"config.schema.json\"",
        "\"configSchema\": \"../../steal.json\"",
    );
    // The VALID fixture may not declare configSchema; build one that does.
    let with_schema = json.replace(
        "\"contributes\": {",
        "\"contributes\": {\n    \"configSchema\": \"../../steal.json\",",
    );
    assert!(PluginManifest::parse(with_schema.as_bytes()).is_err());
}

#[test]
fn accepts_subdir_main() {
    // A relative path into a subdirectory is fine — only escapes are rejected.
    let json = VALID.replace("\"index.js\"", "\"dist/index.js\"");
    assert!(PluginManifest::parse(json.as_bytes()).is_ok());
}

#[test]
fn rejects_keybinding_to_unknown_command() {
    let json = VALID.replace(
        "\"command\": \"todo-archive-done\"",
        "\"command\": \"ghost\"",
    );
    assert!(PluginManifest::parse(json.as_bytes()).is_err());
}

/// VALID plus the given capabilities and `contributes` extras.
fn with_bt(caps: &[&str], extra: &str) -> String {
    let caps_json = caps
        .iter()
        .map(|c| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(", ");
    VALID
        .replace(
            "\"capabilities\": [",
            &format!(
                "\"capabilities\": [{caps_json}{}",
                if caps.is_empty() { "" } else { ", " }
            ),
        )
        .replace(
            "\"contributes\": {",
            &format!("\"contributes\": {{\n{extra},"),
        )
}

fn parse_err(json: &str) -> String {
    PluginManifest::parse(json.as_bytes())
        .unwrap_err()
        .to_string()
}

const CMD: &str = "todo-archive-done";

#[test]
fn bootstrap_requires_capability() {
    let j = with_bt(&[], &format!("\"bootstrap\": [\"{CMD}\"]"));
    assert!(parse_err(&j).contains("contributes.bootstrap requires the `bootstrap` capability"));
}

#[test]
fn bootstrap_unknown_command() {
    let j = with_bt(&["bootstrap"], "\"bootstrap\": [\"ghost\"]");
    assert!(parse_err(&j).contains("bootstrap references unknown command `ghost`"));
}

#[test]
fn bootstrap_duplicate() {
    let j = with_bt(
        &["bootstrap"],
        &format!("\"bootstrap\": [\"{CMD}\", \"{CMD}\"]"),
    );
    assert!(parse_err(&j).contains(&format!("bootstrap: duplicate command `{CMD}`")));
}

#[test]
fn timers_require_capability() {
    let j = with_bt(
        &[],
        &format!("\"timers\": [{{\"command\": \"{CMD}\", \"every\": \"5m\"}}]"),
    );
    assert!(parse_err(&j).contains("contributes.timers requires the `timer` capability"));
}

#[test]
fn timers_unknown_command() {
    let j = with_bt(
        &["timer"],
        "\"timers\": [{\"command\": \"ghost\", \"every\": \"5m\"}]",
    );
    assert!(parse_err(&j).contains("timers references unknown command `ghost`"));
}

#[test]
fn timers_bad_every() {
    for bad in ["5", "0m", "5x", "-5m", "1.5h", "", "5 m"] {
        let j = with_bt(
            &["timer"],
            &format!("\"timers\": [{{\"command\": \"{CMD}\", \"every\": \"{bad}\"}}]"),
        );
        assert!(
            parse_err(&j).contains(&format!(
                "timers: `every` `{bad}` is not a duration like 30s, 5m or 1h"
            )),
            "`{bad}`"
        );
    }
}

#[test]
fn timers_below_minimum() {
    let j = with_bt(
        &["timer"],
        &format!("\"timers\": [{{\"command\": \"{CMD}\", \"every\": \"30s\"}}]"),
    );
    assert!(parse_err(&j).contains("timers: `every` must be at least 1m, got `30s`"));
}

#[test]
fn timers_above_maximum_name_the_plugin_and_the_limit() {
    for every in ["169h", "604801s", "9223372036854775807s"] {
        let j = with_bt(
            &["timer"],
            &format!("\"timers\": [{{\"command\": \"{CMD}\", \"every\": \"{every}\"}}]"),
        );
        let err = parse_err(&j);
        assert!(err.contains("timer-every"), "`{every}`: {err}");
        assert!(err.contains(&format!("`every` is `{every}`")), "{err}");
        assert!(err.contains("app.outl.examples.todo-archiver"), "{err}");
    }
}

#[test]
fn timers_at_the_extremes_of_the_range_are_accepted() {
    for every in ["60s", "168h", "604800s"] {
        let j = with_bt(
            &["timer"],
            &format!("\"timers\": [{{\"command\": \"{CMD}\", \"every\": \"{every}\"}}]"),
        );
        assert!(PluginManifest::parse(j.as_bytes()).is_ok(), "`{every}`");
    }
}

#[test]
fn timers_duplicate_command() {
    let t = format!("{{\"command\": \"{CMD}\", \"every\": \"5m\"}}");
    let j = with_bt(&["timer"], &format!("\"timers\": [{t}, {t}]"));
    assert!(parse_err(&j).contains(&format!("timers: duplicate command `{CMD}`")));
}

#[test]
fn valid_bootstrap_and_timers_parse() {
    for every in ["1m", "90s", "5m", "1h"] {
        let j = with_bt(
            &["bootstrap", "timer"],
            &format!(
                "\"bootstrap\": [\"{CMD}\"], \"timers\": [{{\"command\": \"{CMD}\", \"every\": \"{every}\"}}]"
            ),
        );
        let m = PluginManifest::parse(j.as_bytes()).unwrap();
        assert_eq!(m.contributes.bootstrap, vec![CMD.to_string()]);
        assert_eq!(m.contributes.timers[0].every, every);
    }
}

#[test]
fn rejects_network_star_permission_via_serde() {
    let json = VALID.replace("\"storage:local\"", "\"network:*\"");
    assert!(PluginManifest::parse(json.as_bytes()).is_err());
}

#[test]
fn missing_optional_sections_default() {
    let minimal = r#"{
        "id": "app.outl.examples.min",
        "name": "Min",
        "version": "0.1.0",
        "api": "^1.0",
        "main": "index.js"
    }"#;
    let m = PluginManifest::parse(minimal.as_bytes()).unwrap();
    assert!(m.capabilities.is_empty());
    assert!(m.permissions.is_empty());
    assert!(m.contributes.commands.is_empty());
    assert_eq!(m.engines.outl, VersionReq::STAR);
}
