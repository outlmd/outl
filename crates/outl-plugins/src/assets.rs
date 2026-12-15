//! `ctx.assets.readText`: a plugin reads a read-later article back.
//!
//! The host stores an extracted article as `assets/<sha256>.md`
//! (`crate::read_later`), and hands the plugin that path in the capture event.
//! A plugin that lists its saved articles needs the text again later, in a
//! page view, which is synchronous, so this is a blocking read like
//! `ctx.storage.get`.
//!
//! The path rules live in `outl_actions::asset::read_read_later_asset_text`
//! (shape, traversal, symlinks, size, UTF-8). This module adds the two things
//! that are the plugin host's own: the permission (`read-page`, enforced by
//! whether the host hands the engine a root at all) and the byte cap.

use std::path::Path;

use outl_actions::asset::read_read_later_asset_text;

/// Largest article (bytes) a plugin can read in one call. An extracted
/// article is a few KiB to a few hundred; this bounds what a crafted or
/// corrupted file can cost the one thread that runs every plugin.
pub const MAX_ASSET_TEXT_BYTES: u64 = 2 * 1024 * 1024;

/// Answer one `ctx.assets.readText(rel)` call.
///
/// `root` is the workspace root, or `None` when the plugin does not hold
/// `read-page` (or the host was never told where the workspace is). The
/// `Ok` value is the JSON the prelude parses: a string, or `null` when the
/// file is not on this device yet. An `Err` becomes a JS throw.
pub fn read_asset_for_plugin(root: Option<&Path>, rel: &str) -> Result<String, String> {
    let Some(root) = root else {
        return Err("ctx.assets needs the `read-page` permission".into());
    };
    let text = read_read_later_asset_text(root, rel, MAX_ASSET_TEXT_BYTES)
        .map_err(|e| format!("ctx.assets.readText: {e}"))?;
    serde_json::to_string(&text).map_err(|e| format!("ctx.assets.readText: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn rel() -> String {
        format!("assets/{HASH}.md")
    }

    #[test]
    fn without_a_root_it_names_the_missing_permission() {
        let err = read_asset_for_plugin(None, &rel()).unwrap_err();
        assert!(err.contains("needs the `read-page` permission"), "{err}");
    }

    #[test]
    fn a_stored_article_comes_back_as_a_json_string() {
        let ws = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(ws.path().join("assets")).unwrap();
        std::fs::write(ws.path().join(rel()), "linha \"1\"\n").unwrap();
        let json = read_asset_for_plugin(Some(ws.path()), &rel()).unwrap();
        assert_eq!(
            serde_json::from_str::<Option<String>>(&json).unwrap(),
            Some("linha \"1\"\n".to_string())
        );
    }

    #[test]
    fn a_missing_article_is_json_null_and_a_bad_path_is_an_error() {
        let ws = tempfile::tempdir().unwrap();
        assert_eq!(
            read_asset_for_plugin(Some(ws.path()), &rel()).unwrap(),
            "null"
        );
        let err = read_asset_for_plugin(Some(ws.path()), "assets/../x").unwrap_err();
        assert!(err.starts_with("ctx.assets.readText:"), "{err}");
    }

    #[test]
    fn the_cap_is_two_mib() {
        assert_eq!(MAX_ASSET_TEXT_BYTES, 2 * 1024 * 1024);
    }
}
