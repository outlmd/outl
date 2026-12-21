//! Fetching one plugin's release from the bundle host (`<base>/p/<id>/…`).
//!
//! Install and update share it, so both refuse the same things before anything
//! is written: a manifest this outl cannot run, and one for another plugin.

use reqwest::blocking::Client;
use reqwest::StatusCode;
use tempfile::TempDir;

use super::{check_manifest, RegistryError};
use crate::manifest::PluginManifest;

/// A release whose manifest was downloaded and accepted.
pub(super) struct Release {
    pub(super) manifest: PluginManifest,
    manifest_bytes: Vec<u8>,
    client: Client,
    prefix: String,
}

/// Download and check `id`'s `plugin.json`. It names the bundle and any config
/// schema, so it always comes first.
pub(super) fn manifest(base: &str, id: &str) -> Result<Release, RegistryError> {
    let prefix = format!("{}/p/{id}", base.trim_end_matches('/'));
    let client = http_client()?;
    let manifest_bytes = get_bytes(&client, &format!("{prefix}/plugin.json"))?;
    let manifest = check_manifest(id, &manifest_bytes)?;
    // The installer writes where the manifest's id says: another id would
    // replace a plugin the user did not touch.
    if manifest.id != id {
        return Err(RegistryError::Manifest(format!(
            "the registry served `{}` for `{id}`",
            manifest.id
        )));
    }
    Ok(Release {
        manifest,
        manifest_bytes,
        client,
        prefix,
    })
}

impl Release {
    /// Download the rest into a temp dir shaped like a local plugin folder.
    pub(super) fn stage(&self) -> Result<TempDir, RegistryError> {
        let main = &self.manifest.main;
        let bundle = get_bytes(&self.client, &format!("{}/{main}", self.prefix))?;
        let tmp = tempfile::tempdir().map_err(|e| RegistryError::Install(e.to_string()))?;
        write_file(tmp.path().join("plugin.json"), &self.manifest_bytes)?;
        write_file(tmp.path().join(main), &bundle)?;
        if let Some(schema) = &self.manifest.contributes.config_schema {
            // A plugin published without its schema still installs. A schema
            // that exists and did not arrive is a failed download.
            if let Some(bytes) = get_optional(&self.client, &format!("{}/{schema}", self.prefix))? {
                write_file(tmp.path().join(schema), &bytes)?;
            }
        }
        Ok(tmp)
    }
}

pub(super) fn http_client() -> Result<Client, RegistryError> {
    Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent(concat!("outl/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(fetch_err)
}

pub(super) fn get_bytes(client: &Client, url: &str) -> Result<Vec<u8>, RegistryError> {
    let resp = client.get(url).send().map_err(fetch_err)?;
    let resp = resp.error_for_status().map_err(fetch_err)?;
    Ok(resp.bytes().map_err(fetch_err)?.to_vec())
}

fn get_optional(client: &Client, url: &str) -> Result<Option<Vec<u8>>, RegistryError> {
    let resp = client.get(url).send().map_err(fetch_err)?;
    if resp.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let resp = resp.error_for_status().map_err(fetch_err)?;
    Ok(Some(resp.bytes().map_err(fetch_err)?.to_vec()))
}

fn fetch_err(e: reqwest::Error) -> RegistryError {
    RegistryError::Fetch(e.to_string())
}

fn write_file(path: std::path::PathBuf, bytes: &[u8]) -> Result<(), RegistryError> {
    std::fs::write(&path, bytes)
        .map_err(|e| RegistryError::Install(format!("{}: {e}", path.display())))
}
