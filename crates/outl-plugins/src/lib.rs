//! # outl-plugins
//!
//! The plugin system shared by every outl client (TUI, desktop, mobile, CLI).
//!
//! A plugin is bundled JavaScript described by a [`manifest::PluginManifest`]
//! (`plugin.json`). It declares the [`capability::Capability`] set it registers
//! and the [`permission::Permission`] set it needs; the user approves
//! permissions on install and the loader intersects capabilities with what the
//! current client implements. Approved state is frozen in the
//! [`lockfile::InstalledPlugins`] (`installed.json`), whose bundle hash is
//! revalidated on every load so a plugin never changes silently.
//!
//! Plugin mutations never touch `outl-core` directly: the host API routes every
//! change through `outl-actions` → `Workspace::apply`, stamped with
//! `actor = "plugin:<id>@<device>"`, so the op log doubles as an audit trail.
//!
//! ## What this crate owns today (scaffold)
//!
//! - Manifest parse + validation ([`manifest`]).
//! - Capability intersection ([`capability`]).
//! - Permission parse + gating ([`permission`]).
//! - The lockfile ([`lockfile`]).
//! - The engine seam ([`runtime::PluginEngine`]) — a Boa-backed engine, the
//!   `PluginHost`, and the op-hook / command dispatch surface are layered on
//!   top.

// `unsafe` is confined to `engine.rs` (Boa capturing natives) with a local
// `#![allow(unsafe_code)]` and a SAFETY note — the rest of the crate is safe.
#![warn(missing_docs)]

pub mod assets;
#[cfg(feature = "js")]
mod block_query;
pub mod capability;
#[cfg(feature = "js")]
mod contain;
#[cfg(feature = "js")]
pub mod engine;
pub mod error;
pub mod health;
pub mod host;
pub mod limits;
pub mod loader;
pub mod lockfile;
pub mod manifest;
pub mod model;
#[cfg(feature = "js")]
mod net;
pub mod permission;
pub mod read_later;
pub mod registry;
pub mod runtime;
pub mod schedule;
pub mod secrets;
pub mod settings;
pub mod watch;

pub use capability::{Capability, CapabilityMatch, ClientCapabilities};
pub use error::{PluginError, Result};
pub use host::{
    BridgeOutcome, CommandEntry, HookSweep, PageViewEntry, PageViewSnapshot, PendingTurn,
    PluginBinding, PluginHost, PluginRun, ReadLaterVerdict, ToolbarButtonEntry, TransformerEntry,
    TurnSnapshot, MAX_BRIDGE_ARGS_BYTES,
};
pub use loader::{
    install_from_dir, load_installed, lockfile_path, plugins_dir, uninstall, update_from_dir,
    workspace_root_of, LoadReport,
};
pub use lockfile::{bundle_hash, InstalledEntry, InstalledPlugins};
pub use manifest::PluginManifest;
pub use model::{
    HostIntent, LogOpView, MoveTarget, PageViewResult, PropTarget, ReadLaterEvent, ReadModel,
    TransformResult,
};
pub use permission::{NetworkDomain, Permission, PermissionSet};
#[cfg(feature = "registry")]
pub use registry::{available_updates, marketplace_install, marketplace_list, marketplace_update};
pub use registry::{
    check_manifest, set_enabled, update_cycle, CycleReport, MarketplaceItem, PluginUpdate,
    RegistryEntry, RegistryError, RegistryIndex, SkippedEntry, UpdateOutcome, UpdateSchedule,
    DEFAULT_REGISTRY_BASE, DEFAULT_REGISTRY_URL,
};
pub use runtime::{EngineError, PluginEngine};
pub use schedule::{parse_every, TimerSchedule, TimerSpec, MIN_TIMER_INTERVAL};
pub use secrets::{plugin_service, KeyringStore, MemorySecretStore, SecretStore};
pub use settings::{describe as describe_settings, FieldKind, SettingsField};

#[cfg(feature = "js")]
pub use engine::BoaEngine;

/// The plugin-API version this host implements. A plugin whose manifest `api`
/// range does not match this is refused at load (`outl plugin install` and the
/// in-client loader both check it). The minor number grows with an additive
/// change (`1.2` added `ctx.writes`) and a manifest that asks for `^1.1` still
/// loads; the major number moves only on a breaking change. Never bumped in a
/// patch.
pub const HOST_API_VERSION: semver::Version = semver::Version::new(1, 2, 0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_api_is_one_point_two() {
        assert_eq!(HOST_API_VERSION, semver::Version::new(1, 2, 0));
    }

    #[test]
    fn a_manifest_for_1_0_1_1_and_1_2_loads_and_one_for_1_3_does_not() {
        let manifest = |api: &str| {
            PluginManifest::parse(
                format!(
                    r#"{{ "id": "app.outl.x", "name": "X", "version": "1.0.0", "api": "{api}",
                        "main": "index.js", "capabilities": [], "permissions": [] }}"#
                )
                .as_bytes(),
            )
            .unwrap()
        };
        for api in ["^1.0", "^1.1", "^1.2", "1.x"] {
            assert!(manifest(api).is_api_compatible(&HOST_API_VERSION), "{api}");
        }
        assert!(!manifest("^1.3").is_api_compatible(&HOST_API_VERSION));
        assert!(!manifest("^2.0").is_api_compatible(&HOST_API_VERSION));
    }

    #[test]
    fn end_to_end_manifest_capability_permission() {
        // A manifest the example plugin would ship, run through the three
        // load-bearing checks the loader performs.
        let json = br#"{
            "id": "app.outl.examples.todo-archiver",
            "name": "Todo Archiver",
            "version": "1.0.0",
            "api": "^1.0",
            "main": "index.js",
            "capabilities": ["op-hook", "content-transformer:rich"],
            "permissions": ["read-page", "submit-op"]
        }"#;
        let manifest = PluginManifest::parse(json).unwrap();

        // 1. API compat.
        assert!(manifest.is_api_compatible(&HOST_API_VERSION));

        // 2. Capability intersection against a TUI-like client (no rich render).
        let client: ClientCapabilities = [Capability::OpHook, Capability::SlashCommand]
            .into_iter()
            .collect();
        let m = capability::intersect(&manifest.capabilities, &client);
        assert!(m.granted.contains(&Capability::OpHook));
        assert!(m.missing.contains(&Capability::ContentTransformerRich));

        // 3. Permission gating from the approved set.
        let approved = PermissionSet::new(manifest.permissions.clone());
        assert!(approved.check(&Permission::ReadPage));
        assert!(!approved.check(&Permission::WritePage));
    }
}
