use super::*;

#[test]
fn only_a_higher_version_is_an_update() {
    for (installed, latest, expected) in [
        ("0.1.0", "0.2.0", true),
        ("0.9.0", "0.10.0", true),
        ("0.2.0-beta.1", "0.2.0", true),
        ("0.1.0", "v0.2.0", true),
        ("0.2.0", "0.2.0", false),
        ("0.3.0", "0.2.0", false),
        ("0.1.0", "next", false),
        ("dev", "0.2.0", false),
        ("", "", false),
    ] {
        assert_eq!(
            newer(installed, latest).is_some(),
            expected,
            "{installed} -> {latest}"
        );
    }
}

#[test]
fn the_outcome_has_the_wire_shape_the_clients_read() {
    let ask = UpdateOutcome::NeedsApproval {
        name: "Sync".into(),
        version: "0.2.0".into(),
        permissions: vec![Permission::WritePage],
    };
    assert_eq!(
        serde_json::to_value(ask).unwrap(),
        serde_json::json!({ "status": "needs_approval", "name": "Sync",
            "version": "0.2.0", "permissions": ["write-page"] })
    );
    let done = UpdateOutcome::Updated {
        name: "Sync".into(),
        version: "0.2.0".into(),
    };
    assert_eq!(
        serde_json::to_value(done).unwrap(),
        serde_json::json!({ "status": "updated", "name": "Sync", "version": "0.2.0" })
    );
}

#[cfg(feature = "registry")]
mod net {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;

    use serde_json::json;

    use super::super::net::{available_updates_at, update_at};
    use super::*;
    use crate::loader::{install_from_dir, lockfile_path, plugins_dir};
    use crate::lockfile::InstalledPlugins;
    use crate::registry::RegistryError;

    const ID: &str = "run.test.sync";

    /// A registry on loopback: the given paths, 404 for the rest.
    fn serve(files: &[(&str, String)]) -> String {
        let files: HashMap<String, String> = files
            .iter()
            .map(|(p, b)| ((*p).to_string(), b.clone()))
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let path = first.split(' ').nth(1).unwrap_or("");
                let (status, body) = match files.get(path) {
                    Some(b) => ("200 OK", b.as_str()),
                    None => ("404 Not Found", ""),
                };
                let _ = write!(
                    &stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        base
    }

    fn manifest(id: &str, version: &str, permissions: &str) -> String {
        format!(
            r#"{{ "id": "{id}", "name": "Sync", "version": "{version}", "api": "^1.0",
                 "main": "index.js", "capabilities": ["op-hook"], "permissions": {permissions} }}"#
        )
    }

    fn index(latest: &str, extra: &str) -> String {
        format!(
            r#"{{ "version": 1, "plugins": [
                {{ "id": "{ID}", "name": "Sync", "repository": "github:a/b",
                   "latest": "{latest}" {extra} }},
                {{ "id": "not.installed", "name": "Other", "repository": "github:a/c",
                   "latest": "9.0.0" }} ] }}"#
        )
    }

    /// A workspace with `run.test.sync` 0.1.0, one-way, allowed to read pages.
    fn workspace() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(
            src.join("plugin.json"),
            manifest(ID, "0.1.0", r#"["read-page"]"#),
        )
        .unwrap();
        std::fs::write(src.join("index.js"), "old").unwrap();
        let pdir = plugins_dir(root.path());
        std::fs::create_dir_all(&pdir).unwrap();
        install_from_dir(
            &pdir,
            &src,
            "registry:run.test.sync",
            vec![Permission::ReadPage],
            None,
        )
        .unwrap();
        let mut lock = InstalledPlugins::load(&lockfile_path(&pdir)).unwrap();
        lock.plugins.get_mut(ID).unwrap().config = json!({ "direction": "pull" });
        lock.save(&lockfile_path(&pdir)).unwrap();
        root
    }

    fn update(
        ws: &tempfile::TempDir,
        base: &str,
        approved: &[Permission],
    ) -> Result<UpdateOutcome, RegistryError> {
        update_at(&plugins_dir(ws.path()), base, ID, approved, None)
    }

    fn installed(ws: &tempfile::TempDir) -> (String, String, serde_json::Value) {
        let pdir: PathBuf = plugins_dir(ws.path());
        let entry = InstalledPlugins::load(&lockfile_path(&pdir))
            .unwrap()
            .plugins[ID]
            .clone();
        let bundle = std::fs::read_to_string(pdir.join(ID).join("index.js")).unwrap();
        entry.verify_bundle(ID, bundle.as_bytes()).unwrap();
        (entry.version, bundle, entry.config)
    }

    fn assert_untouched(ws: &tempfile::TempDir) {
        assert_eq!(
            installed(ws),
            ("0.1.0".into(), "old".into(), json!({ "direction": "pull" }))
        );
    }

    fn release(version: &str, permissions: &str) -> String {
        serve(&[
            (
                "/p/run.test.sync/plugin.json",
                manifest(ID, version, permissions),
            ),
            ("/p/run.test.sync/index.js", "new".into()),
        ])
    }

    #[test]
    fn updates_lists_only_what_is_installed_older_and_runnable() {
        let ws = workspace();
        let list = |latest: &str, extra: &str| {
            let base = serve(&[("/registry.json", index(latest, extra))]);
            available_updates_at(ws.path(), &format!("{base}/registry.json")).unwrap()
        };
        assert_eq!(
            list("0.2.0", ""),
            vec![PluginUpdate {
                id: ID.into(),
                name: "Sync".into(),
                installed: "0.1.0".into(),
                latest: "0.2.0".into(),
                new_permissions: vec![],
            }]
        );
        assert!(list("0.1.0", "").is_empty());
        assert!(list("0.2.0", r#", "api": "^99.0""#).is_empty());
    }

    #[test]
    fn an_update_lists_the_permissions_the_user_never_approved() {
        let ws = workspace();
        let new_for = |extra: &str| {
            let base = serve(&[("/registry.json", index("0.2.0", extra))]);
            let list = available_updates_at(ws.path(), &format!("{base}/registry.json")).unwrap();
            list[0].new_permissions.clone()
        };
        // Approved at install: `read-page`. Nothing declared, or only that: nothing new.
        assert!(new_for("").is_empty());
        assert!(new_for(r#", "permissions": ["read-page"]"#).is_empty());
        assert_eq!(
            new_for(r#", "permissions": ["read-page", "write-page", "network:api.x.com"]"#),
            vec!["write-page", "network:api.x.com"]
        );
        // A permission this outl cannot read is never taken as approved.
        assert_eq!(
            new_for(r#", "permissions": ["teleport"]"#),
            vec!["teleport"]
        );
    }

    #[test]
    fn a_fork_or_a_local_build_is_not_offered_the_registry_version() {
        for source in ["github:me/fork#v0.1.0", "local:/dev/sync", "registry:other"] {
            let ws = workspace();
            let path = lockfile_path(&plugins_dir(ws.path()));
            let mut lock = InstalledPlugins::load(&path).unwrap();
            lock.plugins.get_mut(ID).unwrap().source = source.into();
            lock.save(&path).unwrap();
            let base = serve(&[("/registry.json", index("0.2.0", ""))]);
            let offered = available_updates_at(ws.path(), &format!("{base}/registry.json"));
            assert_eq!(offered.unwrap(), vec![], "{source}");
        }
    }

    #[test]
    fn a_workspace_with_no_plugins_never_asks_the_network() {
        let ws = tempfile::tempdir().unwrap();
        // Nothing listens on this port: a request would be an error.
        let updates = available_updates_at(ws.path(), "http://127.0.0.1:1/registry.json");
        assert_eq!(updates.unwrap(), vec![]);
    }

    #[test]
    fn an_update_installs_the_new_version_and_keeps_the_config() {
        let ws = workspace();
        let base = release("0.2.0", r#"["read-page"]"#);
        assert_eq!(
            update(&ws, &base, &[]).unwrap(),
            UpdateOutcome::Updated {
                name: "Sync".into(),
                version: "0.2.0".into()
            }
        );
        assert_eq!(
            installed(&ws),
            ("0.2.0".into(), "new".into(), json!({ "direction": "pull" }))
        );
    }

    #[test]
    fn new_permissions_are_asked_for_and_nothing_changes_until_the_yes() {
        let ws = workspace();
        let base = release("0.2.0", r#"["read-page", "write-page", "secrets"]"#);
        let ask = UpdateOutcome::NeedsApproval {
            name: "Sync".into(),
            version: "0.2.0".into(),
            permissions: vec![Permission::WritePage, Permission::Secrets],
        };
        assert_eq!(update(&ws, &base, &[]).unwrap(), ask);
        assert_untouched(&ws);

        // A yes to part of it is not a yes to the rest.
        assert_eq!(
            update(&ws, &base, &[Permission::WritePage]).unwrap(),
            UpdateOutcome::NeedsApproval {
                name: "Sync".into(),
                version: "0.2.0".into(),
                permissions: vec![Permission::Secrets],
            }
        );
        assert_untouched(&ws);

        update(&ws, &base, &[Permission::WritePage, Permission::Secrets]).unwrap();
        assert_eq!(installed(&ws).0, "0.2.0");
    }

    #[test]
    fn a_host_still_serving_the_installed_or_an_older_version_changes_nothing() {
        let ws = workspace();
        for served in ["0.1.0", "0.0.9"] {
            let base = release(served, r#"["read-page"]"#);
            let err = update(&ws, &base, &[]).unwrap_err().to_string();
            assert!(err.contains("still serves Sync"), "{err}");
            assert_untouched(&ws);
        }
    }

    #[test]
    fn a_manifest_for_another_plugin_is_refused() {
        let ws = workspace();
        let base = serve(&[
            (
                "/p/run.test.sync/plugin.json",
                manifest("run.test.other", "0.2.0", "[]"),
            ),
            ("/p/run.test.sync/index.js", "new".into()),
        ]);
        let err = update(&ws, &base, &[]).unwrap_err();
        assert!(matches!(err, RegistryError::Manifest(_)), "{err}");
        assert_untouched(&ws);
        assert!(!plugins_dir(ws.path()).join("run.test.other").exists());
    }

    #[test]
    fn a_download_that_fails_half_way_keeps_the_old_version() {
        let ws = workspace();
        // The manifest arrives and the bundle does not.
        let base = serve(&[(
            "/p/run.test.sync/plugin.json",
            manifest(ID, "0.2.0", r#"["read-page"]"#),
        )]);
        assert!(matches!(
            update(&ws, &base, &[]).unwrap_err(),
            RegistryError::Fetch(_)
        ));
        assert_untouched(&ws);
        assert!(update(&ws, "http://127.0.0.1:1", &[]).is_err());
        assert_untouched(&ws);
    }

    #[test]
    fn a_plugin_that_is_not_installed_cannot_be_updated() {
        let ws = workspace();
        let err = update_at(
            &plugins_dir(ws.path()),
            "http://127.0.0.1:1",
            "not.installed",
            &[],
            None,
        )
        .unwrap_err();
        assert!(err.to_string().contains("not installed"), "{err}");
    }
}
