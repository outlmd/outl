//! Is there a newer version of an installed plugin, and moving to it.
//!
//! Versions decide, not bundle hashes: a new version is the author saying
//! "this is a release", and it is the number the user reads. An update comes
//! from a user's click or command. The one thing that may start it on its own
//! is the device's opt-in `[plugins] auto_update`, and only for a version that
//! asks for no permission the user has not approved (see `cycle.rs`).

use semver::Version;
use serde::Serialize;

use super::RegistryEntry;
use crate::lockfile::InstalledEntry;
use crate::permission::Permission;

/// An installed plugin with a newer version this outl can run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluginUpdate {
    /// Reverse-DNS plugin id.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// The version in the workspace.
    pub installed: String,
    /// The version the registry publishes.
    pub latest: String,
    /// Permissions the latest version declares that the user never approved
    /// for this plugin, in wire form. Empty: nothing new is asked, so an
    /// automatic update may apply it.
    pub new_permissions: Vec<String>,
}

/// What an update did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum UpdateOutcome {
    /// The new version is in place.
    Updated {
        /// Display name.
        name: String,
        /// The version now installed.
        version: String,
    },
    /// The new version wants permissions the user never approved. Nothing
    /// changed: ask, then call again with this list as `approved`.
    NeedsApproval {
        /// Display name.
        name: String,
        /// The version that asks.
        version: String,
        /// Only what is new.
        permissions: Vec<Permission>,
    },
}

/// `candidate` when it is a newer version than `installed`. A version neither
/// side can read is never an update.
pub fn newer<'a>(installed: &str, candidate: &'a str) -> Option<&'a str> {
    (parse(candidate)? > parse(installed)?).then_some(candidate)
}

fn parse(v: &str) -> Option<Version> {
    let v = v.trim();
    Version::parse(v.strip_prefix('v').unwrap_or(v)).ok()
}

impl RegistryEntry {
    /// The published version, when it is newer than the installed one.
    ///
    /// Only for a copy that came from the registry. A fork or a local build
    /// can share the id, and offering "an update" would replace the user's
    /// code with somebody else's.
    pub fn update_for(&self, installed: &InstalledEntry) -> Option<String> {
        if installed.source != format!("registry:{}", self.id) {
            return None;
        }
        newer(&installed.version, self.latest.as_deref()?).map(str::to_owned)
    }
}

#[cfg(feature = "registry")]
pub use net::{available_updates, marketplace_update};

#[cfg(feature = "registry")]
mod net {
    use std::path::Path;

    use super::super::{download, marketplace_rows, RegistryError, DEFAULT_REGISTRY_BASE};
    use super::*;
    use crate::loader::{lockfile_path, plugins_dir, update_from_dir};
    use crate::lockfile::InstalledPlugins;

    /// Updates for the plugins installed under `storage_root`.
    ///
    /// Asks the network only when something is installed: a workspace with no
    /// plugins has no reason to contact the registry.
    pub fn available_updates(storage_root: &Path) -> Result<Vec<PluginUpdate>, RegistryError> {
        available_updates_at(storage_root, super::super::DEFAULT_REGISTRY_URL)
    }

    pub(super) fn available_updates_at(
        storage_root: &Path,
        url: &str,
    ) -> Result<Vec<PluginUpdate>, RegistryError> {
        let lock = InstalledPlugins::load(&lockfile_path(&plugins_dir(storage_root)))
            .map_err(|e| RegistryError::Install(e.to_string()))?;
        if lock.plugins.is_empty() {
            return Ok(Vec::new());
        }
        Ok(marketplace_rows(super::super::fetch(url)?, &lock)
            .into_iter()
            .filter(|row| row.compatible)
            .filter_map(|row| {
                let new_permissions = new_permissions(lock.get(&row.id)?, &row.permissions);
                Some(PluginUpdate {
                    id: row.id,
                    name: row.name,
                    installed: row.installed_version?,
                    latest: row.update?,
                    new_permissions,
                })
            })
            .collect())
    }

    /// What the registry says `declared` that `entry` never had approved. A
    /// string this outl cannot parse is kept as new: it is never taken as
    /// something the user already said yes to.
    fn new_permissions(entry: &InstalledEntry, declared: &[String]) -> Vec<String> {
        declared
            .iter()
            .filter(|raw| match Permission::parse(raw) {
                Ok(p) => !entry.permissions_approved.contains(&p),
                Err(_) => true,
            })
            .cloned()
            .collect()
    }

    /// Move an installed official plugin to the version the registry serves,
    /// keeping its config, enabled flag and stored data.
    ///
    /// `approved` is what the user just said yes to. Call it empty first: when
    /// the downloaded manifest wants more than was approved at install, the
    /// answer is [`UpdateOutcome::NeedsApproval`] and nothing changed.
    pub fn marketplace_update(
        storage_root: &Path,
        installed_by: &outl_core::id::ActorId,
        id: &str,
        approved: &[Permission],
    ) -> Result<UpdateOutcome, RegistryError> {
        update_at(
            &plugins_dir(storage_root),
            DEFAULT_REGISTRY_BASE,
            id,
            approved,
            Some(installed_by.to_string()),
        )
    }

    pub(super) fn update_at(
        plugins_dir: &Path,
        base: &str,
        id: &str,
        approved: &[Permission],
        installed_by: Option<String>,
    ) -> Result<UpdateOutcome, RegistryError> {
        let install_err = |e: crate::PluginError| RegistryError::Install(e.to_string());
        let lock = InstalledPlugins::load(&lockfile_path(plugins_dir)).map_err(install_err)?;
        let entry = lock
            .get(id)
            .ok_or_else(|| RegistryError::Install(format!("`{id}` is not installed")))?;

        let release = download::manifest(base, id)?;
        let version = release.manifest.version.to_string();
        let name = release.manifest.name.clone();
        // The index and the bundles are published apart, so the index can be
        // ahead for a while. Never "update" to the same or an older version.
        if newer(&entry.version, &version).is_none() {
            return Err(RegistryError::Install(format!(
                "the registry still serves {name} {version} and you have {}. Try again later",
                entry.version
            )));
        }
        let permissions = entry.unapproved(&release.manifest.permissions, approved);
        if !permissions.is_empty() {
            return Ok(UpdateOutcome::NeedsApproval {
                name,
                version,
                permissions,
            });
        }
        let staged = release.stage()?;
        update_from_dir(
            plugins_dir,
            staged.path(),
            &format!("registry:{id}"),
            installed_by,
        )
        .map_err(install_err)?;
        Ok(UpdateOutcome::Updated { name, version })
    }
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
