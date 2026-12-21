//! `outl plugin update [id]`: move installed plugins to the version the
//! official registry publishes, keeping their config and stored data.

use std::path::Path;

use anyhow::{bail, Result};
use outl_plugins::registry::newer;
use outl_plugins::{
    lockfile_path, marketplace_list, marketplace_update, plugins_dir, InstalledPlugins,
    MarketplaceItem, Permission, UpdateOutcome,
};

use super::plugin::{confirm, device_health, open_ws};
use crate::ws::WsCtx;

pub(super) fn run(path: &Path, id: Option<&str>, assume_yes: bool) -> Result<()> {
    let wc = open_ws(path)?;
    let lock = InstalledPlugins::load(&lockfile_path(&plugins_dir(&wc.root)))
        .map_err(|e| anyhow::anyhow!("reading lockfile: {e}"))?;
    match id {
        Some(id) if lock.get(id).is_none() => bail!("plugin `{id}` is not installed"),
        None if lock.plugins.is_empty() => {
            println!("No plugins installed.");
            return Ok(());
        }
        _ => {}
    }

    let rows = marketplace_list(&wc.root).map_err(|e| anyhow::anyhow!("{e}"))?;
    match id {
        Some(id) => match rows.iter().find(|r| r.id == id) {
            Some(row) => update_named(&wc, row, assume_yes),
            None => bail!(
                "`{id}` is not in the official registry, so outl does not know its newer versions"
            ),
        },
        None => update_all(&wc, &rows, &lock, assume_yes),
    }
}

fn update_named(wc: &WsCtx, row: &MarketplaceItem, assume_yes: bool) -> Result<()> {
    let installed = row.installed_version.as_deref().unwrap_or_default();
    // Not `row.update`: naming a plugin may also replace a fork or a local
    // build with the registry's copy, which `row.update` never offers.
    let Some(latest) = row.latest.as_deref().and_then(|l| newer(installed, l)) else {
        println!("{} {installed} is up to date.", row.id);
        return Ok(());
    };
    if let Some(reason) = &row.incompatible_reason {
        bail!("{} {latest} needs a newer outl ({reason})", row.id);
    }
    update_one(wc, row, assume_yes)
}

/// Every plugin with a newer version. One that fails does not stop the rest.
fn update_all(
    wc: &WsCtx,
    rows: &[MarketplaceItem],
    lock: &InstalledPlugins,
    assume_yes: bool,
) -> Result<()> {
    let mut failed = 0;
    let mut nothing = true;
    for row in rows {
        let Some(entry) = lock.get(&row.id) else {
            continue;
        };
        let Some(latest) = row.latest.as_deref().and_then(|l| newer(&entry.version, l)) else {
            continue;
        };
        nothing = false;
        if row.update.is_none() {
            println!(
                "Skipped {}: installed from {}, not from the registry. To replace it with {latest}, run `outl plugin update {}`.",
                row.id, entry.source, row.id
            );
            continue;
        }
        if let Some(reason) = &row.incompatible_reason {
            println!(
                "Skipped {}: {latest} needs a newer outl ({reason}).",
                row.id
            );
            continue;
        }
        if let Err(e) = update_named(wc, row, assume_yes) {
            eprintln!("error: {e}");
            failed += 1;
        }
    }
    if nothing {
        println!("Every plugin from the registry is up to date.");
    }
    if failed > 0 {
        bail!("{failed} plugin(s) not updated");
    }
    Ok(())
}

fn update_one(wc: &WsCtx, row: &MarketplaceItem, assume_yes: bool) -> Result<()> {
    let mut approved: Vec<Permission> = Vec::new();
    loop {
        let outcome = marketplace_update(&wc.root, &wc.actor, &row.id, &approved)
            .map_err(|e| anyhow::anyhow!("updating `{}`: {e}", row.id))?;
        match outcome {
            UpdateOutcome::Updated { version, .. } => {
                // New code, new record: the strikes were the old one's.
                device_health().forget(&row.id);
                println!(
                    "Updated {} {} -> {version}. Its settings were kept.",
                    row.id,
                    row.installed_version.as_deref().unwrap_or_default()
                );
                return Ok(());
            }
            UpdateOutcome::NeedsApproval {
                version,
                permissions,
                ..
            } => {
                println!("{} {version} asks for new permissions:", row.id);
                for p in &permissions {
                    println!("  - {p}");
                }
                if !assume_yes && !confirm("Grant these permissions and update?")? {
                    println!("Not updated.");
                    return Ok(());
                }
                approved.extend(permissions);
            }
        }
    }
}
