//! Replace an installed plugin with a newer version, keeping what the user set.
//!
//! [`super::install_from_dir`] starts a plugin from scratch: config empty,
//! enabled. An update must not, because a setting that falls back to its
//! default can do damage (a one-way sync turning two-way).

use std::path::{Path, PathBuf};

use outl_md::write_atomic;

use super::lockfile_path;
use crate::error::{PluginError, Result};
use crate::lockfile::{bundle_hash, InstalledEntry, InstalledPlugins};
use crate::manifest::PluginManifest;

/// Replace the installed copy of the plugin in `source_dir` (same shape
/// [`super::install_from_dir`] takes). The `enabled` flag and the config carry
/// over, and nothing else in the plugin's folder is touched (`storage.json`,
/// the write ledger).
///
/// On an error the files that were already replaced are put back, so the
/// version the user had keeps loading.
///
/// The lockfile ends up approving everything the new manifest declares: the
/// caller must have asked the user about whatever
/// [`InstalledEntry::unapproved`] returned.
pub fn update_from_dir(
    plugins_dir: &Path,
    source_dir: &Path,
    source_ref: &str,
    installed_by: Option<String>,
) -> Result<PluginManifest> {
    let manifest_bytes = std::fs::read(source_dir.join("plugin.json"))?;
    let manifest = PluginManifest::parse(&manifest_bytes)?;
    let bundle = std::fs::read(source_dir.join(&manifest.main))?;

    let lock_path = lockfile_path(plugins_dir);
    let not_installed = || PluginError::Manifest(format!("`{}` is not installed", manifest.id));
    if InstalledPlugins::load(&lock_path)?
        .get(&manifest.id)
        .is_none()
    {
        return Err(not_installed());
    }
    let hash = bundle_hash(&bundle);

    let dest = plugins_dir.join(&manifest.id);
    let mut files = vec![
        (dest.join("plugin.json"), manifest_bytes),
        (dest.join(&manifest.main), bundle),
    ];
    if let Some(schema) = &manifest.contributes.config_schema {
        let from = source_dir.join(schema);
        if from.exists() {
            files.push((dest.join(schema), std::fs::read(from)?));
        }
    }
    // The lockfile goes last. A crash in between leaves new files under the old
    // hash: the plugin does not load, the old entry (with its config) stands,
    // and updating again repairs it.
    let mut undo = Undo::default();
    for (path, bytes) in files {
        undo.replace(path, &bytes)?;
    }
    // Read again right before writing: a setting changed while the files were
    // being replaced must not be lost.
    let mut lock = InstalledPlugins::load(&lock_path)?;
    let entry = lock
        .plugins
        .get_mut(&manifest.id)
        .ok_or_else(not_installed)?;
    *entry = InstalledEntry {
        version: manifest.version.to_string(),
        source: source_ref.to_string(),
        bundle_hash: hash,
        installed_at: None,
        installed_by,
        permissions_approved: manifest.permissions.clone(),
        enabled: entry.enabled,
        config: entry.config.clone(),
    };
    lock.save(&lock_path)?;
    undo.keep();
    Ok(manifest)
}

/// Files replaced so far. Dropped before [`keep`](Self::keep), it puts the
/// previous contents back.
#[derive(Default)]
struct Undo(Vec<(PathBuf, Option<Vec<u8>>)>);

impl Undo {
    fn replace(&mut self, path: PathBuf, bytes: &[u8]) -> Result<()> {
        let before = match std::fs::read(&path) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(PluginError::Io(e)),
        };
        write_atomic(&path, bytes)?;
        self.0.push((path, before));
        Ok(())
    }

    fn keep(mut self) {
        self.0.clear();
    }
}

impl Drop for Undo {
    fn drop(&mut self) {
        for (path, before) in self.0.drain(..).rev() {
            let restored = match before {
                Some(bytes) => write_atomic(&path, &bytes),
                None => std::fs::remove_file(&path),
            };
            if let Err(e) = restored {
                tracing::error!("putting back {}: {e}", path.display());
            }
        }
    }
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
