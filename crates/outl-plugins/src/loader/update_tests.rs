use serde_json::json;

use super::*;
use crate::loader::install_from_dir;
use crate::permission::Permission;

const ID: &str = "run.test.sync";

fn write_version(dir: &Path, version: &str, permissions: &str, bundle: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let manifest = format!(
        r#"{{ "id": "{ID}", "name": "Sync", "version": "{version}", "api": "^1.0",
             "main": "index.js", "capabilities": ["config-schema"],
             "permissions": {permissions},
             "contributes": {{ "configSchema": "config.schema.json" }} }}"#
    );
    std::fs::write(dir.join("plugin.json"), manifest).unwrap();
    std::fs::write(dir.join("index.js"), bundle).unwrap();
    std::fs::write(
        dir.join("config.schema.json"),
        format!(r#"{{"title":"{version}"}}"#),
    )
    .unwrap();
}

struct Fixture {
    root: tempfile::TempDir,
}

impl Fixture {
    /// 0.1.0 installed, with a config the user set and data in its folder.
    fn new() -> Self {
        let f = Self {
            root: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(f.plugins()).unwrap();
        write_version(
            &f.root.path().join("v1"),
            "0.1.0",
            r#"["read-page"]"#,
            "old",
        );
        write_version(
            &f.root.path().join("v2"),
            "0.2.0",
            r#"["read-page", "write-page"]"#,
            "new",
        );
        install_from_dir(
            &f.plugins(),
            &f.root.path().join("v1"),
            "local:v1",
            vec![Permission::ReadPage],
            None,
        )
        .unwrap();
        let mut lock = f.lock();
        let entry = lock.plugins.get_mut(ID).unwrap();
        entry.config = json!({ "direction": "pull" });
        entry.enabled = false;
        lock.save(&lockfile_path(&f.plugins())).unwrap();
        std::fs::write(f.plugins().join(ID).join("storage.json"), "{\"k\":1}").unwrap();
        f
    }

    fn plugins(&self) -> PathBuf {
        self.root.path().join("plugins")
    }

    fn lock(&self) -> InstalledPlugins {
        InstalledPlugins::load(&lockfile_path(&self.plugins())).unwrap()
    }

    fn update(&self) -> Result<PluginManifest> {
        update_from_dir(
            &self.plugins(),
            &self.root.path().join("v2"),
            &format!("registry:{ID}"),
            Some("device".into()),
        )
    }

    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.plugins().join(ID).join(name)).unwrap()
    }
}

#[test]
fn an_update_keeps_the_config_the_enabled_flag_and_the_stored_data() {
    let f = Fixture::new();
    assert_eq!(f.update().unwrap().version.to_string(), "0.2.0");

    let entry = f.lock().plugins[ID].clone();
    assert_eq!(entry.version, "0.2.0");
    assert_eq!(entry.config, json!({ "direction": "pull" }));
    assert!(!entry.enabled, "a plugin the user turned off stays off");
    assert_eq!(entry.source, format!("registry:{ID}"));
    assert_eq!(
        entry.permissions_approved,
        vec![Permission::ReadPage, Permission::WritePage]
    );
    entry.verify_bundle(ID, b"new").unwrap();
    assert_eq!(f.file("index.js"), "new");
    assert!(f.file("config.schema.json").contains("0.2.0"));
    assert_eq!(f.file("storage.json"), "{\"k\":1}");
}

#[test]
fn a_failed_update_puts_the_old_version_back() {
    let f = Fixture::new();
    // The schema is the last file replaced: a folder in its place makes that
    // write fail after the manifest and the bundle were already swapped.
    let schema = f.plugins().join(ID).join("config.schema.json");
    std::fs::remove_file(&schema).unwrap();
    std::fs::create_dir(&schema).unwrap();

    assert!(f.update().is_err());

    let entry = f.lock().plugins[ID].clone();
    assert_eq!(entry.version, "0.1.0");
    assert_eq!(f.file("index.js"), "old");
    assert!(f.file("plugin.json").contains("0.1.0"));
    entry
        .verify_bundle(ID, f.file("index.js").as_bytes())
        .unwrap();
}

#[test]
fn a_plugin_that_is_not_installed_is_not_installed_by_an_update() {
    let f = Fixture::new();
    crate::loader::uninstall(&f.plugins(), ID).unwrap();
    assert!(f
        .update()
        .unwrap_err()
        .to_string()
        .contains("not installed"));
    assert!(!f.plugins().join(ID).exists());
}

#[cfg(unix)]
#[test]
fn a_symlinked_lockfile_stays_a_symlink() {
    let f = Fixture::new();
    let link = lockfile_path(&f.plugins());
    let shared = f.root.path().join("shared.json");
    std::fs::rename(&link, &shared).unwrap();
    std::os::unix::fs::symlink(&shared, &link).unwrap();

    f.update().unwrap();

    assert!(link.symlink_metadata().unwrap().is_symlink());
    let entry = InstalledPlugins::load(&shared).unwrap().plugins[ID].clone();
    assert_eq!(entry.version, "0.2.0");
}
