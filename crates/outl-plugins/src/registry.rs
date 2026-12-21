//! The plugin registry — the day-zero "store".
//!
//! A single static JSON index served at [`DEFAULT_REGISTRY_URL`] listing
//! installable plugins (id, `github:` source, capabilities, permissions,
//! versions). Parsing and [`RegistryIndex::search`] are always available;
//! the network `fetch` is gated behind the `registry` feature so a build
//! without HTTP can still read a local index.
//!
//! Discovery never installs on its own: a hit gives the user a `github:`
//! source string they pass to `outl plugin install`, which is where the
//! manifest validation, permission prompt, and bundle-hash freeze happen.

use std::borrow::Cow;

use outl_md::search::{fold, SearchQuery};
use serde::Deserialize;

mod compat;

pub use compat::check_manifest;

/// Canonical registry URL (served statically via Netlify, CORS-enabled so
/// the GUI webviews can fetch it too).
pub const DEFAULT_REGISTRY_URL: &str = "https://plugins.outl.app/registry.json";

/// The parsed registry index.
///
/// One malformed entry never fails the list: it is skipped and recorded in
/// [`RegistryIndex::skipped`], so the entries this outl can read still show.
#[derive(Debug, Clone)]
pub struct RegistryIndex {
    /// Schema version (always `1` today).
    pub version: u32,
    /// ISO date of the last edit (informational).
    pub updated: Option<String>,
    /// Every listed plugin this outl could read.
    pub plugins: Vec<RegistryEntry>,
    /// Entries that could not be read (missing `id`, wrong type, ...).
    pub skipped: Vec<SkippedEntry>,
}

/// An index entry that did not deserialize, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedEntry {
    /// Position in the index's `plugins` array.
    pub index: usize,
    /// The entry's `id`, when it had a readable one.
    pub id: Option<String>,
    /// The deserialization error.
    pub reason: String,
}

/// The index as it sits on the wire: entries stay raw so each can fail alone.
#[derive(Deserialize)]
struct RawIndex {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    updated: Option<String>,
    #[serde(default)]
    plugins: Vec<serde_json::Value>,
}

/// One plugin entry in the index. Mirrors `registry-v1.json`; unknown
/// fields are ignored so the index can grow without breaking old clients.
#[derive(Debug, Clone, Deserialize)]
pub struct RegistryEntry {
    /// Reverse-DNS id, identical to the plugin's `plugin.json` `id`.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// One-line summary.
    #[serde(default)]
    pub description: String,
    /// Author handle/name.
    #[serde(default)]
    pub author: Option<String>,
    /// Install source — `github:owner/repo[/subdir]`, fed to
    /// `outl plugin install`.
    pub repository: String,
    /// Coarse category (`productivity`, `fun`, …).
    #[serde(default)]
    pub category: Option<String>,
    /// Free-form search keywords.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Declared capabilities, mirrored from the manifest.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// Declared permissions, mirrored from the manifest (so the user sees
    /// the ask before install).
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Newest published tag (without a leading `v`).
    #[serde(default)]
    pub latest: Option<String>,
    /// All published tags, newest last.
    #[serde(default)]
    pub versions: Vec<String>,
    /// Plugin-API range the plugin targets (`^1.1`), mirrored from the
    /// manifest's `api`. Optional: when present, a host outside the range
    /// shows the entry as incompatible before the user taps install.
    #[serde(default)]
    pub api: Option<String>,
}

impl RegistryIndex {
    /// Parse an index from raw JSON bytes.
    ///
    /// Fails only when the top level is not a registry object (or `plugins`
    /// is not an array). A bad entry is skipped and recorded.
    pub fn parse(bytes: &[u8]) -> Result<Self, RegistryError> {
        let parse_err = |e: serde_json::Error| RegistryError::Parse(e.to_string());
        let top: serde_json::Value = serde_json::from_slice(bytes).map_err(parse_err)?;
        // serde would read a bare `[]` as an all-defaults struct; a registry is an object.
        if !top.is_object() {
            return Err(RegistryError::Parse(
                "registry must be a JSON object".into(),
            ));
        }
        let raw: RawIndex = serde_json::from_value(top).map_err(parse_err)?;
        let mut plugins = Vec::with_capacity(raw.plugins.len());
        let mut skipped = Vec::new();
        for (index, value) in raw.plugins.into_iter().enumerate() {
            let id = value.get("id").and_then(|v| v.as_str()).map(str::to_owned);
            match serde_json::from_value::<RegistryEntry>(value) {
                Ok(entry) => plugins.push(entry),
                Err(e) => skipped.push(SkippedEntry {
                    index,
                    id,
                    reason: e.to_string(),
                }),
            }
        }
        Ok(Self {
            version: raw.version,
            updated: raw.updated,
            plugins,
            skipped,
        })
    }

    /// Case-insensitive search: every word of `query` must occur in the
    /// entry's id, name, description, category or keywords, in any order and
    /// each word in whichever field has it.
    /// A blank query returns every entry (the "browse all" case).
    /// Results keep index order.
    pub fn search(&self, query: &str) -> Vec<&RegistryEntry> {
        let Some(q) = SearchQuery::new(query) else {
            return self.plugins.iter().collect();
        };
        self.plugins.iter().filter(|e| e.matches(&q)).collect()
    }
}

impl RegistryEntry {
    /// Does every word of `q` occur in some searchable field?
    fn matches(&self, q: &SearchQuery) -> bool {
        let mut folded: Vec<Cow<str>> =
            vec![fold(&self.id), fold(&self.name), fold(&self.description)];
        folded.extend(self.category.as_deref().map(fold));
        folded.extend(self.keywords.iter().map(|k| fold(k)));
        q.matches_any(&folded)
    }
}

/// Failure reading the registry.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    /// The index JSON didn't parse.
    #[error("registry parse error: {0}")]
    Parse(String),
    /// The network fetch failed (only on the `registry` feature).
    #[error("registry fetch error: {0}")]
    Fetch(String),
    /// Staging or installing the downloaded bundle failed.
    #[error("registry install error: {0}")]
    Install(String),
    /// The plugin needs something this outl does not have (a newer plugin
    /// API, a capability it does not know). Not a broken install.
    #[error("{name} needs a newer outl ({reason})")]
    Incompatible {
        /// Display name of the plugin.
        name: String,
        /// What is missing, e.g. `unknown capability page-view`.
        reason: String,
    },
    /// The downloaded `plugin.json` is not a valid manifest.
    #[error("plugin manifest error: {0}")]
    Manifest(String),
}

/// Default base URL the per-plugin bundles are served under (the index URL
/// with `registry.json` stripped). `install_official` joins `/p/<id>/…`.
pub const DEFAULT_REGISTRY_BASE: &str = "https://plugins.outl.app";

/// Fetch and parse the registry index over HTTP.
///
/// Blocking (a short, one-shot request), with a hard timeout. Pass
/// [`DEFAULT_REGISTRY_URL`] for the official index.
#[cfg(feature = "registry")]
pub fn fetch(url: &str) -> Result<RegistryIndex, RegistryError> {
    let client = http_client()?;
    let bytes = get_bytes(&client, url)?;
    RegistryIndex::parse(&bytes)
}

/// Install an **official** plugin straight from the registry's bundle host
/// (`<base>/p/<id>/plugin.json` + the bundle). Downloads into a temp dir,
/// then hands off to [`crate::loader::install_from_dir`], so the manifest
/// validation, bundle-hash freeze, permission recording, and lockfile write
/// are the exact same path a local install takes.
///
/// `base` is the bundle host (e.g. [`DEFAULT_REGISTRY_BASE`]). The approved
/// permission set is the manifest's **declared** permissions — installing
/// an official (registry-listed, human-reviewed) plugin via "tap to install"
/// grants what it asks for, which the UI shows the user before the tap. The
/// `source` recorded in the lockfile is `registry:<id>`.
#[cfg(feature = "registry")]
pub fn install_official(
    plugins_dir: &std::path::Path,
    base: &str,
    id: &str,
    installed_by: Option<String>,
) -> Result<crate::manifest::PluginManifest, RegistryError> {
    let prefix = format!("{}/p/{id}", base.trim_end_matches('/'));
    let client = http_client()?;

    // Manifest first — it names the bundle file and any config schema.
    let manifest_bytes = get_bytes(&client, &format!("{prefix}/plugin.json"))?;
    // Refuse what this host cannot run before downloading or staging anything.
    let manifest = check_manifest(id, &manifest_bytes)?;
    let bundle = get_bytes(&client, &format!("{prefix}/{}", manifest.main))?;

    // Stage the downloaded shape in a temp dir, then reuse the local
    // installer (one code path for hashing + lockfile + copy).
    let tmp = tempfile::tempdir().map_err(|e| RegistryError::Install(e.to_string()))?;
    write_file(tmp.path().join("plugin.json"), &manifest_bytes)?;
    write_file(tmp.path().join(&manifest.main), &bundle)?;
    if let Some(schema) = &manifest.contributes.config_schema {
        // Best-effort: a missing schema file shouldn't block the install.
        if let Ok(bytes) = get_bytes(&client, &format!("{prefix}/{schema}")) {
            write_file(tmp.path().join(schema), &bytes)?;
        }
    }

    let source_ref = format!("registry:{id}");
    crate::loader::install_from_dir(
        plugins_dir,
        tmp.path(),
        &source_ref,
        manifest.permissions.clone(),
        installed_by,
    )
    .map_err(|e| RegistryError::Install(e.to_string()))
}

/// One marketplace row: a registry entry plus a workspace's local install
/// state (`installed` / `enabled`). Built by `marketplace_list`; serialized
/// straight to the clients (desktop + mobile share this shape).
#[derive(Debug, Clone, serde::Serialize)]
pub struct MarketplaceItem {
    /// Reverse-DNS plugin id.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// One-line summary.
    pub description: String,
    /// Author handle/name.
    pub author: Option<String>,
    /// Coarse category.
    pub category: Option<String>,
    /// Declared capabilities.
    pub capabilities: Vec<String>,
    /// Declared permissions (shown to the user before install).
    pub permissions: Vec<String>,
    /// Newest published version.
    pub latest: Option<String>,
    /// Present in the workspace's lockfile.
    pub installed: bool,
    /// Installed **and** enabled (false when disabled or not installed).
    pub enabled: bool,
    /// Whether this outl can run the plugin. `false` rows are shown disabled.
    pub compatible: bool,
    /// Why not, when `compatible` is false (`null` otherwise).
    pub incompatible_reason: Option<String>,
    /// The line to show when this device paused the plugin for being stopped or
    /// crashing over and over (`null` otherwise). The client offers Resume.
    pub paused: Option<String>,
}

/// Marketplace rows for a workspace: fetch the official index, then mark each
/// entry installed/enabled from the lockfile under `storage_root`. Both GUI
/// clients call this (the only divergence — desktop's `Arc<Mutex>` storage
/// root — is resolved to a `&Path` at the call site).
#[cfg(feature = "registry")]
pub fn marketplace_list(
    storage_root: &std::path::Path,
) -> Result<Vec<MarketplaceItem>, RegistryError> {
    let index = fetch(DEFAULT_REGISTRY_URL)?;
    if !index.skipped.is_empty() {
        tracing::warn!(
            skipped = index.skipped.len(),
            "registry entries this outl could not read"
        );
    }
    let pdir = crate::loader::plugins_dir(storage_root);
    let lock = crate::lockfile::InstalledPlugins::load(&crate::loader::lockfile_path(&pdir))
        .unwrap_or_default();
    Ok(index
        .plugins
        .into_iter()
        .map(|e| {
            let entry = lock.plugins.get(&e.id);
            let incompatible_reason = e.incompatible_reason();
            MarketplaceItem {
                compatible: incompatible_reason.is_none(),
                incompatible_reason,
                paused: None,
                installed: entry.is_some(),
                enabled: entry.map(|x| x.enabled).unwrap_or(false),
                id: e.id,
                name: e.name,
                description: e.description,
                author: e.author,
                category: e.category,
                capabilities: e.capabilities,
                permissions: e.permissions,
                latest: e.latest,
            }
        })
        .collect())
}

/// Tap-to-install: download + install an official plugin into the workspace
/// under `storage_root`, returning its display name. Wraps
/// [`install_official`] with the plugins-dir setup both clients repeated.
#[cfg(feature = "registry")]
pub fn marketplace_install(
    storage_root: &std::path::Path,
    installed_by: &outl_core::id::ActorId,
    id: &str,
) -> Result<String, RegistryError> {
    let pdir = crate::loader::plugins_dir(storage_root);
    std::fs::create_dir_all(&pdir).map_err(|e| RegistryError::Install(e.to_string()))?;
    let manifest = install_official(
        &pdir,
        DEFAULT_REGISTRY_BASE,
        id,
        Some(installed_by.to_string()),
    )?;
    Ok(manifest.name)
}

/// Flip an installed plugin's `enabled` flag in the workspace lockfile. No
/// network — lockfile only — so it lives here next to the rest of the
/// marketplace surface the clients share.
pub fn set_enabled(
    storage_root: &std::path::Path,
    id: &str,
    enabled: bool,
) -> Result<(), RegistryError> {
    let lock_path = crate::loader::lockfile_path(&crate::loader::plugins_dir(storage_root));
    let mut lock = crate::lockfile::InstalledPlugins::load(&lock_path)
        .map_err(|e| RegistryError::Install(e.to_string()))?;
    let entry = lock
        .plugins
        .get_mut(id)
        .ok_or_else(|| RegistryError::Install(format!("`{id}` is not installed")))?;
    entry.enabled = enabled;
    lock.save(&lock_path)
        .map_err(|e| RegistryError::Install(e.to_string()))
}

#[cfg(feature = "registry")]
fn http_client() -> Result<reqwest::blocking::Client, RegistryError> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent(concat!("outl/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| RegistryError::Fetch(e.to_string()))
}

#[cfg(feature = "registry")]
fn get_bytes(client: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>, RegistryError> {
    let resp = client
        .get(url)
        .send()
        .map_err(|e| RegistryError::Fetch(e.to_string()))?
        .error_for_status()
        .map_err(|e| RegistryError::Fetch(e.to_string()))?;
    Ok(resp
        .bytes()
        .map_err(|e| RegistryError::Fetch(e.to_string()))?
        .to_vec())
}

#[cfg(feature = "registry")]
fn write_file(path: std::path::PathBuf, bytes: &[u8]) -> Result<(), RegistryError> {
    std::fs::write(&path, bytes)
        .map_err(|e| RegistryError::Install(format!("{}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "version": 1,
        "plugins": [
            { "id": "app.outl.examples.todo-archiver", "name": "TODO Archiver",
              "description": "Archive DONE blocks.", "repository": "github:outlmd/outl/examples/todo-archiver",
              "category": "productivity", "keywords": ["todo", "archive"],
              "capabilities": ["op-hook"], "permissions": ["read-page"], "latest": "1.0.0" },
            { "id": "app.outl.examples.confetti", "name": "Confetti on Done",
              "description": "Throws confetti.", "repository": "github:outlmd/outl/examples/confetti",
              "category": "fun", "keywords": ["fun"], "capabilities": ["ui-render"], "permissions": [] }
        ]
    }"#;

    #[test]
    fn parses_and_lists() {
        let idx = RegistryIndex::parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(idx.plugins.len(), 2);
        assert_eq!(
            idx.plugins[0].repository,
            "github:outlmd/outl/examples/todo-archiver"
        );
    }

    #[test]
    fn empty_query_returns_all() {
        let idx = RegistryIndex::parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(idx.search("").len(), 2);
    }

    #[test]
    fn matches_name_id_description_category_keywords() {
        let idx = RegistryIndex::parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(idx.search("archive").len(), 1); // keyword + description
        assert_eq!(idx.search("confetti").len(), 1); // id + name
        assert_eq!(idx.search("FUN").len(), 1); // category, case-insensitive
        assert_eq!(idx.search("todo").len(), 1); // keyword
        assert!(idx.search("nonsense").is_empty());
    }

    #[test]
    fn search_matches_words_across_fields_in_any_order() {
        let idx = RegistryIndex::parse(SAMPLE.as_bytes()).unwrap();
        // "fun" is the category, "confetti" the id: different fields, reversed.
        assert_eq!(idx.search("confetti fun").len(), 1);
        assert_eq!(idx.search("fun confetti").len(), 1);
        assert!(idx.search("confetti nonsense").is_empty());
    }

    #[test]
    fn search_with_an_uppercase_query_is_case_insensitive() {
        let idx = RegistryIndex::parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(idx.search("CONFETTI").len(), 1);
        assert_eq!(
            idx.search("Archive TODO").len(),
            idx.search("todo archive").len()
        );
    }

    #[test]
    fn tolerates_unknown_fields_and_missing_optionals() {
        let json = r#"{ "version": 1, "extra": "ignored", "plugins": [
            { "id": "x.y", "name": "Y", "repository": "github:a/b", "future_field": 42 }
        ] }"#;
        let idx = RegistryIndex::parse(json.as_bytes()).unwrap();
        assert_eq!(idx.plugins[0].id, "x.y");
        assert!(idx.plugins[0].permissions.is_empty());
        assert_eq!(idx.plugins[0].latest, None);
    }

    #[test]
    fn one_malformed_entry_is_skipped_and_the_rest_kept() {
        let json = r#"{ "version": 1, "plugins": [
            { "name": "No id", "repository": "github:a/b" },
            { "id": "ok.one", "name": "One", "repository": "github:a/c" },
            { "id": "bad.name", "name": 42, "repository": "github:a/d" }
        ] }"#;
        let idx = RegistryIndex::parse(json.as_bytes()).unwrap();
        assert_eq!(idx.plugins.len(), 1);
        assert_eq!(idx.plugins[0].id, "ok.one");
        assert_eq!(idx.skipped.len(), 2);
        assert_eq!(idx.skipped[0].index, 0);
        assert_eq!(idx.skipped[0].id, None);
        assert!(idx.skipped[0].reason.contains("id"));
        assert_eq!(idx.skipped[1].id.as_deref(), Some("bad.name"));
    }

    #[test]
    fn a_registry_that_is_not_a_registry_still_fails() {
        for bad in ["[]", "\"x\"", r#"{ "plugins": {} }"#, "not json"] {
            let err = RegistryIndex::parse(bad.as_bytes()).unwrap_err();
            assert!(matches!(err, RegistryError::Parse(_)), "{bad}");
        }
    }

    #[test]
    fn an_unknown_capability_entry_lists_but_is_incompatible() {
        let json = r#"{ "version": 1, "plugins": [
            { "id": "new.one", "name": "New", "repository": "github:a/b",
              "capabilities": ["op-hook", "future-cap"] },
            { "id": "old.one", "name": "Old", "repository": "github:a/c",
              "capabilities": ["op-hook"], "api": "^1.0" }
        ] }"#;
        let idx = RegistryIndex::parse(json.as_bytes()).unwrap();
        assert!(idx.skipped.is_empty());
        assert_eq!(idx.plugins.len(), 2);
        assert!(idx.plugins[0].incompatible_reason().is_some());
        assert_eq!(idx.plugins[1].incompatible_reason(), None);
    }
}
