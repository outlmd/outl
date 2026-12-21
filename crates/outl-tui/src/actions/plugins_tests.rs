use super::{collect_transform_jobs, fence_lang_and_body, resolve_transformer};
use crate::state::App;
use outl_core::id::{ActorId, NodeId};
use outl_core::workspace::Workspace;
use outl_md::parse::OutlineNode;
use std::collections::HashMap;
use std::path::Path;
use tempfile::TempDir;

fn node(text: &str) -> OutlineNode {
    OutlineNode {
        text: text.to_string(),
        ..Default::default()
    }
}

#[test]
fn fence_lang_and_body_extracts_raw_lang_and_body() {
    // Raw lang is returned verbatim; body keeps interior newlines.
    let (lang, body) = fence_lang_and_body("```rs\nlet x = 1;\nlet y = 2;\n```").unwrap();
    assert_eq!(lang, "rs");
    assert_eq!(body, "let x = 1;\nlet y = 2;");
}

#[test]
fn fence_lang_and_body_keeps_custom_lang() {
    // A custom language (no canonical alias) is preserved verbatim
    // so a plugin transformer registered under it can match.
    let (lang, body) = fence_lang_and_body("```mermaid\ngraph TD;\nA-->B;\n```").unwrap();
    assert_eq!(lang, "mermaid");
    assert_eq!(body, "graph TD;\nA-->B;");
}

#[test]
fn fence_lang_and_body_tolerates_surrounding_whitespace() {
    let (lang, body) = fence_lang_and_body("  ```python\nprint(1)\n```  ").unwrap();
    assert_eq!(lang, "python");
    assert_eq!(body, "print(1)");
}

#[test]
fn fence_lang_and_body_rejects_bare_fence_without_lang() {
    assert!(fence_lang_and_body("```\nplain\n```").is_none());
}

#[test]
fn fence_lang_and_body_rejects_unclosed_fence() {
    assert!(fence_lang_and_body("```rust\nlet x = 1;").is_none());
}

#[test]
fn fence_lang_and_body_rejects_non_fence_text() {
    assert!(fence_lang_and_body("just some prose").is_none());
}

#[test]
fn resolve_transformer_prefers_raw_then_canonical() {
    let mut langs = HashMap::new();
    langs.insert("mermaid".to_string(), "p.diagram".to_string());
    langs.insert("rust".to_string(), "p.fmt".to_string());

    // Custom lang: exact raw match, lang passed through verbatim.
    assert_eq!(
        resolve_transformer("mermaid", &langs),
        Some(("mermaid".to_string(), "p.diagram".to_string()))
    );
    // Alias: no raw `rs` entry, falls back to canonical `rust`.
    assert_eq!(
        resolve_transformer("rs", &langs),
        Some(("rust".to_string(), "p.fmt".to_string()))
    );
    // No transformer for this lang at all.
    assert_eq!(resolve_transformer("python", &langs), None);
}

#[test]
fn collect_jobs_keys_by_flat_dfs_id_and_filters_by_lang() {
    // Tree:  [0] prose
    //        [1] ```mermaid fence (child of 0)
    //        [2] ```lua fence     (root)
    // Only `mermaid` is a registered transformer lang.
    let mut root0 = node("prose");
    root0.children.push(node("```mermaid\ngraph TD;\n```"));
    let root2 = node("```lua\nbar()\n```");
    let blocks = vec![root0, root2];

    let ids = vec![NodeId::new(), NodeId::new(), NodeId::new()];
    let mut langs = HashMap::new();
    langs.insert("mermaid".to_string(), "run.avelino.diagram".to_string());

    let jobs = collect_transform_jobs(&blocks, &ids, &langs);
    assert_eq!(jobs.len(), 1, "only the mermaid fence matches");
    let (id, plugin_id, lang, body) = &jobs[0];
    assert_eq!(*id, ids[1], "DFS preorder: mermaid fence is flat index 1");
    assert_eq!(plugin_id, "run.avelino.diagram");
    assert_eq!(lang, "mermaid");
    assert_eq!(body, "graph TD;");
}

#[test]
fn collect_jobs_empty_when_no_langs() {
    let blocks = vec![node("```rust\nx\n```")];
    let ids = vec![NodeId::new()];
    let jobs = collect_transform_jobs(&blocks, &ids, &HashMap::new());
    assert!(jobs.is_empty());
}

/// A dev-mode plugin (no lockfile, permissions implicitly granted)
/// that contributes a slash command and an `onOp` hook.
const BUNDLE: &str = r#"
    globalThis.__outl_register({
        activate(ctx) {
            ctx.commands.register('say-hi', () => {
                ctx.ui.notify('hi from plugin');
            });
            ctx.ops.onOp((op) => {
                if (op.kind === 'Edit') {
                    ctx.log.info('saw edit on ' + op.node);
                }
            });
        }
    });
"#;

fn write_dev_plugin(root: &Path) {
    let dir = root.join(".outl/plugins/_dev/hello");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        br#"{
            "id": "run.avelino.hello",
            "name": "Hello",
            "version": "1.0.0",
            "api": "^1.0",
            "main": "index.js",
            "capabilities": ["slash-command", "op-hook"],
            "permissions": ["read-page", "write-page", "submit-op", "read-op-log"],
            "contributes": { "commands": [{ "id": "say-hi", "title": "Say hi" }] }
        }"#,
    )
    .unwrap();
    std::fs::write(dir.join("index.js"), BUNDLE).unwrap();
}

fn app_with(root: &TempDir) -> App {
    let actor = ActorId::new();
    let ws = Workspace::open_in_memory(actor).unwrap();
    App::new_for_tests(
        root.path().to_path_buf(),
        ws,
        actor,
        crate::theme::default_theme(),
        false,
    )
    .unwrap()
}

#[test]
fn no_plugins_dir_still_builds_an_empty_host() {
    let dir = TempDir::new().unwrap();
    let app = app_with(&dir);
    // Best-effort load with no `.outl/plugins`: the host exists but
    // contributes nothing.
    let host = app.plugin_host.as_ref().expect("host built");
    assert!(host.commands().is_empty());
}

#[test]
fn dev_plugin_command_shows_in_slash_menu() {
    let dir = TempDir::new().unwrap();
    write_dev_plugin(dir.path());
    let mut app = app_with(&dir);
    // `App::new` ran `load_plugins`, but the dev plugin was written
    // before construction so it loaded. Re-loading is also fine.
    app.load_plugins();

    app.open_slash();
    let titles: Vec<String> = match &app.overlay {
        Some(crate::state::Overlay::Slash(s)) => {
            s.candidates.iter().map(|c| c.name.clone()).collect()
        }
        _ => panic!("slash overlay should be open"),
    };
    // The slash entry is keyed by the command **id** (`say-hi`), not
    // the human title — see `slash_candidates` for why (CLI / built-in
    // parity + fuzzy discoverability by id).
    assert!(
        titles.iter().any(|t| t == "say-hi"),
        "plugin command missing from slash menu: {titles:?}"
    );
}

#[test]
fn dev_plugin_command_shows_in_inline_slash_autocomplete() {
    // The Insert-mode inline `/` autocomplete is a *separate* path
    // from the Normal-mode slash overlay above — it has its own
    // candidate list (`candidates_for_slash`) and its own dispatch
    // (`accept_slash_inline` → `find_plugin_command`). This is the
    // surface the user actually hits typing `/stats` inside a block,
    // and it used to list built-ins only. Guard both halves.
    let dir = TempDir::new().unwrap();
    write_dev_plugin(dir.path());
    let mut app = app_with(&dir);
    app.load_plugins();

    // Candidate list: typing `/say` must surface the plugin command.
    let cands = app.candidates_for_slash("say");
    assert!(
        cands.iter().any(|c| c == "say-hi"),
        "plugin command missing from inline slash autocomplete: {cands:?}"
    );

    // Dispatch resolution: the id resolves back to its plugin so
    // `accept_slash_inline` can run it.
    assert_eq!(
        app.find_plugin_command("say-hi"),
        Some(("run.avelino.hello".to_string(), "say-hi".to_string())),
    );
    assert_eq!(app.find_plugin_command("not-a-command"), None);
}

#[test]
fn installed_plugin_command_shows_in_slash_menu() {
    // The *installed* path — lockfile + bundleHash + capability
    // intersection — not the relaxed `_dev` loader. This is the exact
    // path `outl plugin install` takes, so a break in `load_installed`
    // (hash check, lockfile read, capability gating) is caught here,
    // not only in the dev-mode test above. Regression guard for the
    // "installed a plugin, its command never showed in `/`" report.
    let src = TempDir::new().unwrap();
    std::fs::write(
        src.path().join("plugin.json"),
        br#"{
            "id": "app.outl.examples.stats",
            "name": "Stats",
            "version": "1.0.0",
            "api": "^1.0",
            "main": "index.js",
            "capabilities": ["slash-command"],
            "permissions": ["read-page"],
            "contributes": { "commands": [{ "id": "stats", "title": "Workspace statistics" }] }
        }"#,
    )
    .unwrap();
    std::fs::write(
        src.path().join("index.js"),
        br#"globalThis.__outl_register({ activate(ctx) { ctx.commands.register('stats', () => {}); } });"#,
    )
    .unwrap();

    // Install into the workspace's `.outl/plugins/` (writes the lockfile
    // + hashes the bundle), then boot the app against that root.
    let ws_root = TempDir::new().unwrap();
    let plugins = outl_plugins::plugins_dir(ws_root.path());
    std::fs::create_dir_all(&plugins).unwrap();
    outl_plugins::install_from_dir(
        &plugins,
        src.path(),
        "local:./stats",
        vec![outl_plugins::Permission::ReadPage],
        None,
    )
    .unwrap();

    let mut app = app_with(&ws_root);
    // `App::new` already ran `load_plugins`; re-running is idempotent.
    app.load_plugins();

    app.open_slash();
    let titles: Vec<String> = match &app.overlay {
        Some(crate::state::Overlay::Slash(s)) => {
            s.candidates.iter().map(|c| c.name.clone()).collect()
        }
        _ => panic!("slash overlay should be open"),
    };
    assert!(
        titles.iter().any(|t| t == "stats"),
        "installed plugin command missing from slash menu: {titles:?}"
    );

    // Reproduce the exact report: typing `/sta` must keep the plugin
    // command in the filtered list (and, keyed by id, rank it on top —
    // not off-screen below the date built-ins).
    if let Some(crate::state::Overlay::Slash(s)) = &mut app.overlay {
        s.query = "sta".to_string().into();
    }
    app.refresh_slash();
    let top = match &app.overlay {
        Some(crate::state::Overlay::Slash(s)) => s.candidates.first().map(|c| c.name.clone()),
        _ => panic!("slash overlay should be open"),
    };
    assert_eq!(
        top.as_deref(),
        Some("stats"),
        "typing `/sta` should rank the plugin command on top"
    );
}

#[test]
fn op_hook_fires_after_a_workspace_mutation() {
    let dir = TempDir::new().unwrap();
    write_dev_plugin(dir.path());
    let mut app = app_with(&dir);
    app.load_plugins();

    // Apply an edit directly through outl-actions to append an
    // `Edit` op (mirrors what a keystroke commit does), then run
    // the post-mutation hook point. The hook only logs, so the
    // sweep must not error and must leave the host intact.
    let page = outl_actions::page::open_or_create(
        &mut app.workspace,
        &app.hlc,
        "inbox",
        "Inbox",
        outl_actions::page::PageKind::Page,
    )
    .unwrap();
    let block =
        outl_actions::block::create_under(&mut app.workspace, &app.hlc, page, Some("x")).unwrap();
    outl_actions::block::edit_text(&mut app.workspace, &app.hlc, block, "edited").unwrap();

    // Must not panic / drop the host; the log-only hook applies no
    // intents but still runs.
    app.run_plugin_op_hooks();
    assert!(app.plugin_host.is_some(), "host survives the sweep");
}

/// A dev plugin that registers a `upcase` content transformer:
/// it uppercases the fence body and returns a `text` descriptor.
const TRANSFORMER_BUNDLE: &str = r#"
    globalThis.__outl_register({
        activate(ctx) {
            ctx.content.register('upcase', (input) => {
                return { kind: 'text', content: input.toUpperCase() };
            });
        }
    });
"#;

fn write_transformer_plugin(root: &Path) {
    let dir = root.join(".outl/plugins/_dev/upcase");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        br#"{
            "id": "run.avelino.upcase",
            "name": "Upcase",
            "version": "1.0.0",
            "api": "^1.0",
            "main": "index.js",
            "capabilities": ["content-transformer:text"],
            "permissions": ["read-page"],
            "contributes": { "transformers": [{ "lang": "upcase", "kind": "text" }] }
        }"#,
    )
    .unwrap();
    std::fs::write(dir.join("index.js"), TRANSFORMER_BUNDLE).unwrap();
}

#[test]
fn recompute_transforms_caches_text_transformer_output() {
    let dir = TempDir::new().unwrap();
    write_transformer_plugin(dir.path());
    let mut app = app_with(&dir);
    app.load_plugins();

    // Stage a parsed page with one `upcase` fence block and a flat
    // id map aligned to it (what `load_current_no_autorun` builds).
    let id = NodeId::new();
    app.page.blocks = vec![node("```upcase\nhello world\n```")];
    app.id_by_flat = vec![id];

    app.recompute_transforms();

    assert_eq!(
        app.transform_cache.get(&id).map(String::as_str),
        Some("HELLO WORLD"),
        "fence body should be uppercased by the transformer"
    );
}

#[test]
fn recompute_transforms_ignores_fences_with_no_transformer() {
    let dir = TempDir::new().unwrap();
    write_transformer_plugin(dir.path());
    let mut app = app_with(&dir);
    app.load_plugins();

    // A `rust` fence has no registered transformer — nothing cached.
    let id = NodeId::new();
    app.page.blocks = vec![node("```rust\nlet x = 1;\n```")];
    app.id_by_flat = vec![id];

    app.recompute_transforms();
    assert!(
        app.transform_cache.is_empty(),
        "no transformer for `rust` → cache stays empty"
    );
}

/// A dev plugin whose `touch` command appends a block to the `one` page.
fn write_toucher_plugin(root: &Path) {
    let dir = root.join(".outl/plugins/_dev/toucher");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        br#"{
            "id": "run.avelino.toucher",
            "name": "Toucher",
            "version": "1.0.0",
            "api": "^1.0",
            "main": "index.js",
            "capabilities": ["slash-command"],
            "permissions": ["read-page", "write-page", "submit-op"],
            "contributes": { "commands": [{ "id": "touch", "title": "Touch" }] }
        }"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("index.js"),
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('touch', () => {
                ctx.page.appendTree('one', [{ text: 'touched' }]);
            });
        } });"#,
    )
    .unwrap();
}

#[test]
fn a_plugin_command_projects_only_the_pages_it_touched() {
    let dir = TempDir::new().unwrap();
    write_toucher_plugin(dir.path());
    let mut app = app_with(&dir);
    app.load_plugins();
    let mut md_of = Vec::new();
    for (slug, title) in [("one", "One"), ("two", "Two")] {
        let page = outl_actions::page::open_or_create(
            &mut app.workspace,
            &app.hlc,
            slug,
            title,
            outl_actions::page::PageKind::Page,
        )
        .unwrap();
        outl_actions::block::create_under(&mut app.workspace, &app.hlc, page, Some("b")).unwrap();
        let path =
            outl_actions::apply_page_md_with_sidecar(&app.workspace, dir.path(), page).unwrap();
        md_of.push(path);
    }
    // Gone from disk, so a rewrite shows.
    std::fs::remove_file(&md_of[1]).unwrap();

    assert!(app.run_plugin_command_inner("run.avelino.toucher", "touch", true));

    assert!(std::fs::read_to_string(&md_of[0])
        .unwrap()
        .contains("touched"));
    assert!(!md_of[1].exists(), "an untouched page was written");
}

fn pause(app: &App, id: &str) {
    use outl_plugins::health::Outcome;
    use outl_plugins::limits::TurnKind;
    for _ in 0..3 {
        app.plugin_health.begin_turn(id, TurnKind::Command);
        app.plugin_health.end_turn(
            id,
            TurnKind::Command,
            Outcome::Stopped { mostly_net: false },
        );
    }
}

fn toasts_with(app: &App, needle: &str) -> Vec<String> {
    app.toasts
        .iter()
        .filter(|t| t.message.contains(needle))
        .map(|t| t.message.clone())
        .collect()
}

#[test]
fn a_paused_plugin_is_left_unloaded_and_the_toast_says_how_to_resume() {
    let dir = TempDir::new().unwrap();
    write_dev_plugin(dir.path());
    let mut app = app_with(&dir);
    assert!(!app.plugin_host.as_ref().unwrap().commands().is_empty());
    pause(&app, "run.avelino.hello");

    app.load_plugins();

    assert!(app.plugin_host.as_ref().unwrap().commands().is_empty());
    let told = toasts_with(&app, "paused");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("run.avelino.hello"), "{}", told[0]);
    assert!(
        told[0].contains("outl plugin resume run.avelino.hello"),
        "{}",
        told[0]
    );

    app.plugin_health.resume("run.avelino.hello").unwrap();
    app.load_plugins();
    assert!(!app.plugin_host.as_ref().unwrap().commands().is_empty());
}

#[test]
fn a_crash_the_last_run_left_is_told_once_with_the_plugin_name() {
    let dir = TempDir::new().unwrap();
    let mut app = app_with(&dir);
    // The state a restarted process reads: a marker nobody cleared.
    let health_dir = dir.path().join("health");
    let dead = outl_plugins::health::HealthStore::open(Some(health_dir.clone()));
    dead.begin_turn("run.avelino.hello", outl_plugins::limits::TurnKind::Command);
    drop(dead);
    app.plugin_health = outl_plugins::health::HealthStore::open(Some(health_dir));
    app.plugin_health.startup_scan();

    app.load_plugins();
    app.load_plugins();

    let told = toasts_with(&app, "run.avelino.hello was running");
    assert_eq!(told.len(), 1, "told once: {told:?}");
}
