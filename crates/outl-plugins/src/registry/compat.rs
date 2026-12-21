//! Can this outl run a plugin? Pure checks, no network.
//!
//! Two callers ask the same question at different moments: the marketplace
//! list asks it of an index entry (before the tap), and `install_official`
//! asks it of the downloaded manifest (before anything is staged). Both end
//! in the same words, so the user reads one sentence either way.

use semver::VersionReq;

use super::{RegistryEntry, RegistryError};
use crate::capability::unknown_capability_names;
use crate::error::PluginError;
use crate::manifest::PluginManifest;
use crate::HOST_API_VERSION;

impl RegistryEntry {
    /// Why this outl cannot run the plugin, or `None` when it can.
    ///
    /// Incompatible when the entry lists a capability this build does not
    /// know, or carries an `api` range the host's plugin API does not satisfy.
    pub fn incompatible_reason(&self) -> Option<String> {
        let unknown = unknown_capability_names(self.capabilities.iter().map(String::as_str));
        if !unknown.is_empty() {
            return Some(unknown_capability_reason(&unknown.join(", ")));
        }
        let api = self.api.as_deref()?;
        match VersionReq::parse(api) {
            Err(_) => Some(format!("unreadable api range `{api}`")),
            Ok(req) if req.matches(&HOST_API_VERSION) => None,
            Ok(_) => Some(api_reason(api)),
        }
    }
}

fn unknown_capability_reason(list: &str) -> String {
    format!("unknown capability {list}")
}

fn api_reason(required: &str) -> String {
    format!(
        "needs plugin API {required}, this outl has {}",
        HOST_API_VERSION
    )
}

/// Validate a downloaded `plugin.json` for install.
///
/// A manifest this host cannot run is [`RegistryError::Incompatible`]; one
/// that is not a valid manifest at all is [`RegistryError::Manifest`]. Neither
/// is a registry parse error, which is about the index.
pub fn check_manifest(id: &str, bytes: &[u8]) -> Result<PluginManifest, RegistryError> {
    match PluginManifest::parse(bytes) {
        Ok(m) if m.is_api_compatible(&HOST_API_VERSION) => Ok(m),
        Ok(m) => Err(RegistryError::Incompatible {
            reason: api_reason(&m.api.to_string()),
            name: m.name,
        }),
        Err(PluginError::Capability(list)) => Err(RegistryError::Incompatible {
            name: display_name(id, bytes),
            reason: unknown_capability_reason(&list),
        }),
        Err(e) => Err(RegistryError::Manifest(e.to_string())),
    }
}

/// The manifest's `name` read leniently, falling back to the plugin id.
fn display_name(id: &str, bytes: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_owned))
        .unwrap_or_else(|| id.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const READER: &[u8] = include_bytes!("../../../../examples/reader/plugin.json");

    fn entry(extra: &str) -> RegistryEntry {
        let json = format!(r#"{{ "id": "x.y", "name": "Y", "repository": "github:a/b" {extra} }}"#);
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn a_known_entry_without_api_is_compatible() {
        assert_eq!(
            entry(r#", "capabilities": ["op-hook", "page-view"]"#).incompatible_reason(),
            None
        );
        assert_eq!(entry("").incompatible_reason(), None);
    }

    #[test]
    fn an_unknown_capability_makes_the_entry_incompatible() {
        let e = entry(r#", "capabilities": ["op-hook", "future-cap"]"#);
        assert_eq!(
            e.incompatible_reason().as_deref(),
            Some("unknown capability future-cap")
        );
    }

    #[test]
    fn the_api_range_decides() {
        assert!(entry(r#", "api": "^9.0""#).incompatible_reason().is_some());
        assert_eq!(entry(r#", "api": "^1.0""#).incompatible_reason(), None);
        assert_eq!(entry(r#", "api": "^1.1""#).incompatible_reason(), None);
        assert_eq!(entry(r#", "api": "^1.2""#).incompatible_reason(), None);
        // The host is 1.2.0, so a plugin asking for 1.3 needs a newer outl.
        assert!(entry(r#", "api": "^1.3""#).incompatible_reason().is_some());
        let bad = entry(r#", "api": "not a range""#).incompatible_reason();
        assert!(bad.unwrap().contains("unreadable api range"));
    }

    #[test]
    fn the_shipped_reader_manifest_installs() {
        let m = check_manifest("app.outl.examples.reader", READER).expect("allow case");
        assert_eq!(m.name, "Reader");
    }

    #[test]
    fn an_unknown_capability_in_the_manifest_is_incompatible_not_a_parse_error() {
        let json = String::from_utf8(READER.to_vec())
            .unwrap()
            .replace("\"page-view\"", "\"future-cap\"");
        let err = check_manifest("app.outl.examples.reader", json.as_bytes()).unwrap_err();
        assert!(matches!(err, RegistryError::Incompatible { .. }));
        assert_eq!(
            err.to_string(),
            "Reader needs a newer outl (unknown capability future-cap)"
        );
    }

    #[test]
    fn a_manifest_api_this_host_lacks_is_incompatible() {
        let json = String::from_utf8(READER.to_vec())
            .unwrap()
            .replace("\"^1.1\"", "\"^9.0\"");
        let err = check_manifest("app.outl.examples.reader", json.as_bytes()).unwrap_err();
        assert!(matches!(err, RegistryError::Incompatible { .. }));
        assert!(err.to_string().starts_with("Reader needs a newer outl"));
    }

    #[test]
    fn a_broken_manifest_is_a_manifest_error() {
        for bytes in [&b"not json"[..], br#"{ "id": "x.y", "name": "Y" }"#] {
            let err = check_manifest("x.y", bytes).unwrap_err();
            assert!(matches!(err, RegistryError::Manifest(_)), "{err}");
            assert!(!err.to_string().contains("registry parse error"));
        }
    }
}
