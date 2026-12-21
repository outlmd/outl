//! Disk loader + installer.
//!
//! Reads a workspace's installed plugins off disk and into a [`PluginHost`],
//! and installs a plugin from a local directory (the `github:` source resolves
//! to a clone the CLI hands us as a local path, so this stays transport-free).
//!
//! Layout under a workspace root:
//!
//! ```text
//! <root>/.outl/plugins/
//! ├── installed.json            ← lockfile (versions, hashes, approved perms)
//! ├── <id>/                     ← one installed plugin
//! │   ├── plugin.json
//! │   └── index.js              ← bundled, hash-checked on load
//! └── _dev/<name>/              ← dev-mode plugins (no hash, perms relaxed)
//! ```

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::error::{PluginError, Result};
use crate::host::PluginHost;
use crate::lockfile::{bundle_hash, InstalledEntry, InstalledPlugins};
use crate::manifest::PluginManifest;
use crate::permission::PermissionSet;

mod update;
pub use update::update_from_dir;

/// Per-plugin load outcome, so one broken plugin never blocks the others.
#[derive(Debug)]
pub struct LoadReport {
    /// Ids that loaded and activated.
    pub loaded: Vec<String>,
    /// `(id, error)` for plugins that failed to load.
    pub failed: Vec<(String, PluginError)>,
    /// `(id, line)` for plugins left unloaded because this device paused them
    /// (see [`crate::health`]). The line says why and how to resume.
    pub paused: Vec<(String, String)>,
}

/// The `.outl/plugins` directory under a workspace root.
pub fn plugins_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".outl").join("plugins")
}

/// The workspace root a [`plugins_dir`] belongs to: the inverse of
/// [`plugins_dir`], accepted only when the path really ends in
/// `.outl/plugins`. Any other directory (a test fixture, a hand-typed path)
/// gives `None`, so the host never guesses a root by trimming components.
pub fn workspace_root_of(plugins_dir: &Path) -> Option<PathBuf> {
    if plugins_dir.file_name()? != "plugins" {
        return None;
    }
    let dot_outl = plugins_dir.parent()?;
    if dot_outl.file_name()? != ".outl" {
        return None;
    }
    Some(dot_outl.parent()?.to_path_buf())
}

/// Path to the lockfile.
pub fn lockfile_path(plugins_dir: &Path) -> PathBuf {
    plugins_dir.join("installed.json")
}

/// Load every enabled installed plugin (plus any `_dev/` plugins) into `host`.
///
/// Best-effort: a plugin whose manifest is invalid, whose bundle hash no longer
/// matches the lockfile, or whose JS fails to load is recorded in
/// [`LoadReport::failed`] and skipped, never fatal.
pub fn load_installed(host: &mut PluginHost, plugins_dir: &Path) -> LoadReport {
    let mut report = LoadReport {
        loaded: Vec::new(),
        failed: Vec::new(),
        paused: Vec::new(),
    };
    if !plugins_dir.exists() {
        return report;
    }
    // So `ctx.storage` persists under <plugins_dir>/<id>/storage.json.
    host.set_storage_dir(plugins_dir.to_path_buf());
    // So `ctx.assets.readText` can find `<root>/assets/` (with `read-page`).
    if let Some(root) = workspace_root_of(plugins_dir) {
        host.set_workspace_root(root);
    }

    let lock = InstalledPlugins::load(&lockfile_path(plugins_dir)).unwrap_or_default();
    for (id, entry) in &lock.plugins {
        if !entry.enabled {
            continue;
        }
        let dir = plugins_dir.join(id);
        match load_one(host, &dir, Some(entry)) {
            Ok(None) => report.loaded.push(id.clone()),
            Ok(Some(line)) => report.paused.push((id.clone(), line)),
            Err(e) => report.failed.push((id.clone(), e)),
        }
    }

    load_dev(host, plugins_dir, &mut report);
    report
}

/// Load `_dev/*` plugins: no hash check, every requested permission implicitly
/// granted, never recorded in the lockfile.
fn load_dev(host: &mut PluginHost, plugins_dir: &Path, report: &mut LoadReport) {
    let dev = plugins_dir.join("_dev");
    let Ok(entries) = std::fs::read_dir(&dev) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let label = format!("_dev/{}", entry.file_name().to_string_lossy());
        match load_one(host, &dir, None) {
            Ok(None) => report.loaded.push(label),
            Ok(Some(line)) => report.paused.push((label, line)),
            Err(e) => report.failed.push((label, e)),
        }
    }
}

/// Load a single plugin directory. When `entry` is `Some`, the bundle hash is
/// verified and the approved permission set comes from the lockfile; when
/// `None` (dev mode), the hash is skipped and every declared permission is
/// granted. `Ok(Some(line))`: the device paused the plugin, so it was not
/// loaded; `line` says why.
fn load_one(
    host: &mut PluginHost,
    dir: &Path,
    entry: Option<&InstalledEntry>,
) -> Result<Option<String>> {
    let manifest = PluginManifest::parse(&std::fs::read(dir.join("plugin.json"))?)?;
    if let Some(line) = host.paused_manifest(&manifest) {
        return Ok(Some(line));
    }
    let bundle = std::fs::read(dir.join(&manifest.main))?;

    let (perms, config) = match entry {
        Some(e) => {
            e.verify_bundle(&manifest.id, &bundle)?;
            (
                PermissionSet::new(e.permissions_approved.clone()),
                e.config.clone(),
            )
        }
        // Dev mode: grant exactly what the manifest asks for, no lockfile.
        None => (
            PermissionSet::new(manifest.permissions.clone()),
            Value::Null,
        ),
    };

    let source = String::from_utf8(bundle)
        .map_err(|_| PluginError::Manifest("bundle is not valid UTF-8".into()))?;
    host.load_plugin(manifest, &source, perms, config)
        .map(|()| None)
}

/// Install a plugin from a local directory (the installed-shape: a `plugin.json`
/// plus its bundle and assets). Copies it under `.outl/plugins/<id>/`, hashes
/// the bundle, and writes a lockfile entry approving `permissions`.
///
/// The caller is responsible for having shown the user `manifest.permissions`
/// and gotten approval — `permissions` is what they approved.
pub fn install_from_dir(
    plugins_dir: &Path,
    source_dir: &Path,
    source_ref: &str,
    permissions: Vec<crate::permission::Permission>,
    installed_by: Option<String>,
) -> Result<PluginManifest> {
    let manifest = PluginManifest::parse(&std::fs::read(source_dir.join("plugin.json"))?)?;
    let bundle = std::fs::read(source_dir.join(&manifest.main))?;
    let hash = bundle_hash(&bundle);

    // Copy the installed shape: manifest + bundle (+ config schema if present).
    let dest = plugins_dir.join(&manifest.id);
    std::fs::create_dir_all(&dest)?;
    std::fs::copy(source_dir.join("plugin.json"), dest.join("plugin.json"))?;
    std::fs::write(dest.join(&manifest.main), &bundle)?;
    if let Some(schema) = &manifest.contributes.config_schema {
        let from = source_dir.join(schema);
        if from.exists() {
            std::fs::copy(from, dest.join(schema))?;
        }
    }

    // Record it in the lockfile.
    let lock_path = lockfile_path(plugins_dir);
    let mut lock = InstalledPlugins::load(&lock_path)?;
    lock.plugins.insert(
        manifest.id.clone(),
        InstalledEntry {
            version: manifest.version.to_string(),
            source: source_ref.to_string(),
            bundle_hash: hash,
            installed_at: None,
            installed_by,
            permissions_approved: permissions,
            enabled: true,
            config: Value::Null,
        },
    );
    lock.save(&lock_path)?;
    Ok(manifest)
}

/// Uninstall a plugin: drop its lockfile entry and delete its installed
/// directory. Returns `true` if anything was removed (entry and/or directory),
/// `false` if the id wasn't installed.
///
/// The id is validated to be a plain reverse-DNS-shaped name (no path
/// separators, no `..`) before it is joined onto `plugins_dir`, so a crafted
/// id can never delete outside the plugins directory.
pub fn uninstall(plugins_dir: &Path, id: &str) -> Result<bool> {
    if id.is_empty()
        || id.contains('/')
        || id.contains('\\')
        || id.split('.').any(|seg| seg.is_empty() || seg == "..")
    {
        return Err(PluginError::Manifest(format!("invalid plugin id `{id}`")));
    }

    let lock_path = lockfile_path(plugins_dir);
    let mut lock = InstalledPlugins::load(&lock_path)?;
    let had_entry = lock.plugins.remove(id).is_some();

    let dir = plugins_dir.join(id);
    let had_dir = dir.is_dir();
    if had_dir {
        std::fs::remove_dir_all(&dir)?;
    }
    if had_entry {
        lock.save(&lock_path)?;
    }
    Ok(had_entry || had_dir)
}

#[cfg(all(test, feature = "js"))]
mod tests {
    use super::*;
    use crate::capability::Capability;
    use crate::permission::Permission;

    const BUNDLE: &str = r#"
        globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('hello', () => ctx.ui.notify('hi'));
        }});
    "#;

    fn write_plugin(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("plugin.json"),
            br#"{
                "id": "app.outl.examples.hello",
                "name": "Hello",
                "version": "1.0.0",
                "api": "^1.0",
                "main": "index.js",
                "capabilities": ["slash-command"],
                "permissions": ["read-page"],
                "contributes": { "commands": [{ "id": "hello", "title": "Say hi" }] }
            }"#,
        )
        .unwrap();
        std::fs::write(dir.join("index.js"), BUNDLE).unwrap();
    }

    fn host() -> PluginHost {
        PluginHost::new([Capability::SlashCommand].into_iter().collect())
    }

    #[test]
    fn a_paused_plugin_is_not_loaded_and_is_listed_with_its_reason() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        write_plugin(&src);
        let pdir = tmp.path().join(".outl/plugins");
        std::fs::create_dir_all(&pdir).unwrap();
        install_from_dir(&pdir, &src, "local:src", vec![Permission::ReadPage], None).unwrap();

        let health = crate::health::HealthStore::open(None);
        for _ in 0..3 {
            health.begin_turn("app.outl.examples.hello", crate::limits::TurnKind::Command);
            health.end_turn(
                "app.outl.examples.hello",
                crate::limits::TurnKind::Command,
                crate::health::Outcome::Stopped { mostly_net: false },
            );
        }
        let mut h = host();
        h.set_health(health.clone());
        let report = load_installed(&mut h, &pdir);

        assert!(report.loaded.is_empty(), "{:?}", report.loaded);
        assert!(report.failed.is_empty());
        let [(id, line)] = report.paused.as_slice() else {
            panic!("{:?}", report.paused)
        };
        assert_eq!(id, "app.outl.examples.hello");
        assert!(
            line.contains("Hello (app.outl.examples.hello) is paused"),
            "{line}"
        );
        assert!(h.commands().is_empty(), "nothing of it is contributed");
        let actor = outl_core::id::ActorId::new();
        let mut ws = outl_core::workspace::Workspace::open_in_memory(actor).unwrap();
        let hlc = outl_core::hlc::HlcGenerator::new(actor);
        let err = h.run_command(&mut ws, &hlc, id, "hello").unwrap_err();
        assert!(err.to_string().contains("is paused"), "{err}");

        health.resume(id).unwrap();
        let mut again = host();
        again.set_health(health);
        assert_eq!(load_installed(&mut again, &pdir).loaded, vec![id.clone()]);
    }

    #[test]
    fn install_then_load_roundtrips() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        write_plugin(&src);
        let pdir = tmp.path().join(".outl/plugins");
        std::fs::create_dir_all(&pdir).unwrap();

        let manifest = install_from_dir(
            &pdir,
            &src,
            "local:src",
            vec![Permission::ReadPage],
            Some("device:test".into()),
        )
        .unwrap();
        assert_eq!(manifest.id, "app.outl.examples.hello");

        // The lockfile and the copied bundle now exist.
        assert!(pdir.join("installed.json").exists());
        assert!(pdir.join("app.outl.examples.hello/index.js").exists());

        let mut h = host();
        let report = load_installed(&mut h, &pdir);
        assert_eq!(report.loaded, vec!["app.outl.examples.hello"]);
        assert!(report.failed.is_empty());
        assert_eq!(h.commands().len(), 1);
    }

    #[test]
    fn workspace_root_of_is_the_inverse_of_plugins_dir() {
        let root = Path::new("/home/u/graph");
        assert_eq!(
            workspace_root_of(&plugins_dir(root)),
            Some(root.to_path_buf())
        );
        for not_a_plugins_dir in [
            "/home/u/graph/.outl",
            "/home/u/graph/plugins",
            "/home/u/graph/outl/plugins",
            "/home/u/graph/.outl/plugins/x",
            "/",
            "plugins",
        ] {
            assert_eq!(
                workspace_root_of(Path::new(not_a_plugins_dir)),
                None,
                "{not_a_plugins_dir}"
            );
        }
    }

    #[test]
    fn load_installed_tells_the_host_where_the_workspace_is() {
        let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("assets")).unwrap();
        std::fs::write(tmp.path().join(format!("assets/{hash}.md")), "corpo").unwrap();
        let dev = plugins_dir(tmp.path()).join("_dev/reader");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::write(
            dev.join("plugin.json"),
            br#"{ "id": "run.x.reader", "name": "R", "version": "1.0.0", "api": "^1.1",
                 "main": "index.js", "capabilities": ["slash-command"],
                 "permissions": ["read-page"],
                 "contributes": { "commands": [{ "id": "go", "title": "Go" }] } }"#,
        )
        .unwrap();
        std::fs::write(
            dev.join("index.js"),
            format!(
                "globalThis.__outl_register({{ activate(ctx) {{ ctx.commands.register('go', \
                 () => ctx.log.info(ctx.assets.readText('assets/{hash}.md'))); }} }});"
            ),
        )
        .unwrap();

        let mut h = host();
        let report = load_installed(&mut h, &plugins_dir(tmp.path()));
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        let actor = outl_core::id::ActorId::new();
        let mut ws = outl_core::workspace::Workspace::open_in_memory(actor).unwrap();
        let hlc = outl_core::hlc::HlcGenerator::new(actor);
        let run = h.run_command(&mut ws, &hlc, "run.x.reader", "go").unwrap();
        assert_eq!(run.logs, ["corpo"]);
    }

    #[test]
    fn a_timer_too_long_to_schedule_rejects_that_plugin_and_the_rest_still_load() {
        let tmp = tempfile::tempdir().unwrap();
        let dev = plugins_dir(tmp.path()).join("_dev");
        for (dir, id, every) in [
            ("bad", "run.x.bad", "9223372036854775807s"),
            ("good", "run.x.good", "5m"),
        ] {
            let d = dev.join(dir);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(
                d.join("plugin.json"),
                format!(
                    r#"{{ "id": "{id}", "name": "T {dir}", "version": "1.0.0", "api": "^1.1",
                        "main": "index.js", "capabilities": ["slash-command", "timer"],
                        "permissions": [],
                        "contributes": {{ "commands": [{{ "id": "go", "title": "Go" }}],
                                          "timers": [{{ "command": "go", "every": "{every}" }}] }} }}"#
                ),
            )
            .unwrap();
            std::fs::write(d.join("index.js"), BUNDLE).unwrap();
        }

        let mut h = PluginHost::new(
            [Capability::SlashCommand, Capability::Timer]
                .into_iter()
                .collect(),
        );
        let report = load_installed(&mut h, &plugins_dir(tmp.path()));

        assert_eq!(report.loaded, vec!["_dev/good"], "{:?}", report.failed);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].0, "_dev/bad");
        let err = report.failed[0].1.to_string();
        assert!(err.contains("T bad (run.x.bad)"), "{err}");
        assert!(err.contains("timer-every"), "{err}");
        // The host is up and schedules the plugin that did load.
        assert!(h.due_timers(std::time::Instant::now()).is_empty());
    }

    #[test]
    fn uninstall_removes_dir_and_lockfile_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        write_plugin(&src);
        let pdir = tmp.path().join(".outl/plugins");
        std::fs::create_dir_all(&pdir).unwrap();
        install_from_dir(&pdir, &src, "local:src", vec![Permission::ReadPage], None).unwrap();

        let id = "app.outl.examples.hello";
        assert!(pdir.join(id).is_dir());

        let removed = uninstall(&pdir, id).unwrap();
        assert!(removed);
        assert!(!pdir.join(id).exists(), "plugin dir deleted");
        assert!(InstalledPlugins::load(&lockfile_path(&pdir))
            .unwrap()
            .get(id)
            .is_none());

        // Removing again reports nothing was there.
        assert!(!uninstall(&pdir, id).unwrap());
    }

    #[test]
    fn uninstall_rejects_path_traversal_ids() {
        let tmp = tempfile::tempdir().unwrap();
        let pdir = tmp.path().join(".outl/plugins");
        std::fs::create_dir_all(&pdir).unwrap();
        assert!(uninstall(&pdir, "../../etc").is_err());
        assert!(uninstall(&pdir, "a/b").is_err());
        assert!(uninstall(&pdir, "..").is_err());
    }

    #[test]
    fn tampered_bundle_fails_to_load() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        write_plugin(&src);
        let pdir = tmp.path().join(".outl/plugins");
        std::fs::create_dir_all(&pdir).unwrap();
        install_from_dir(&pdir, &src, "local:src", vec![Permission::ReadPage], None).unwrap();

        // Tamper with the installed bundle out-of-band.
        std::fs::write(
            pdir.join("app.outl.examples.hello/index.js"),
            "globalThis.evil = 1;",
        )
        .unwrap();

        let mut h = host();
        let report = load_installed(&mut h, &pdir);
        assert!(report.loaded.is_empty());
        assert_eq!(report.failed.len(), 1);
        assert!(matches!(
            report.failed[0].1,
            PluginError::BundleHashMismatch { .. }
        ));
    }

    #[test]
    fn dev_mode_loads_without_lockfile() {
        let tmp = tempfile::tempdir().unwrap();
        let pdir = tmp.path().join(".outl/plugins");
        write_plugin(&pdir.join("_dev/wip"));

        let mut h = host();
        let report = load_installed(&mut h, &pdir);
        assert_eq!(report.loaded, vec!["_dev/wip"]);
    }
}
