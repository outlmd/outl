//! Read a read-later article back as text, for a plugin.
//!
//! The read-later drain stores an extracted article as
//! `assets/<sha256>.md` ([`super::is_read_later_asset_path`]). A plugin that
//! lists those articles asks for the text by that path, so this is the one
//! door through which a path a plugin typed reaches the filesystem. Nothing
//! else under `assets/` is readable here: the shape is the allowlist.
//!
//! The checks run in a fixed order, each refusing something the next one
//! would not see:
//!
//! 1. the shape, which excludes every `..`, separator trick and extension;
//! 2. [`resolve_asset_path`], the same traversal guard every "open an asset"
//!    handler uses;
//! 3. no symlink on the `assets` directory or on the file, because a link
//!    planted by a synced peer would otherwise turn "a file under assets"
//!    into "any file this user can read". The file is then opened with
//!    `O_NOFOLLOW` (unix), so a link swapped in after the check is refused
//!    at `open` instead of followed;
//! 4. the canonical file must still be under the canonical `assets` dir;
//! 5. regular file and size, read from the **open handle** (a FIFO, a socket
//!    or a directory is refused; the path is not asked again), then again
//!    while reading (`take(cap + 1)`), because the file can grow after
//!    `fstat`.
//!
//! The Reader plugin recognizes the texts of [`ActionError::AssetTooLarge`]
//! and of the UTF-8 error below to tell "cannot be opened" from "not synced
//! yet"; reword them together with `examples/reader/src/article-text.ts`.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::error::ActionError;

use super::{assets_dir, is_read_later_asset_path, resolve_asset_path};

/// Read `rel` (`assets/<64 lowercase hex>.md`) under `root` as UTF-8 text.
///
/// `Ok(None)` when the file is not on this device (a peer has not shipped it
/// yet), which is an answer a caller can show, not a failure. Everything
/// else that is wrong with the path or the file is an `Err`: a wrong shape,
/// a symlink, an escape, a file over `cap` bytes, or content that is not
/// UTF-8.
pub fn read_read_later_asset_text(
    root: &Path,
    rel: &str,
    cap: u64,
) -> Result<Option<String>, ActionError> {
    if !is_read_later_asset_path(rel) {
        return Err(ActionError::InvalidAssetPath(rel.to_string()));
    }
    let Some(file) = resolve_asset_path(root, rel)? else {
        return Ok(None);
    };
    let dir = assets_dir(root);
    if is_symlink(&dir)? || is_symlink(&file)? {
        return Err(ActionError::InvalidAssetPath(rel.to_string()));
    }
    let canonical = file.canonicalize()?;
    if !canonical.starts_with(dir.canonicalize()?) {
        return Err(ActionError::InvalidAssetPath(rel.to_string()));
    }

    let handle = match open_no_follow(&canonical) {
        Ok(f) => f,
        // Deleted between the checks and the open: the same answer as absent.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) if is_symlink_refusal(&e) => {
            return Err(ActionError::InvalidAssetPath(rel.to_string()));
        }
        Err(e) => return Err(e.into()),
    };
    let meta = handle.metadata()?;
    if !meta.is_file() {
        return Err(ActionError::InvalidAssetPath(rel.to_string()));
    }
    if meta.len() > cap {
        return Err(ActionError::AssetTooLarge {
            size: meta.len(),
            limit: cap,
        });
    }
    let mut bytes = Vec::new();
    handle.take(cap.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > cap {
        return Err(ActionError::AssetTooLarge {
            size: bytes.len() as u64,
            limit: cap,
        });
    }
    String::from_utf8(bytes).map(Some).map_err(|_| {
        ActionError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("{rel} is not valid UTF-8"),
        ))
    })
}

/// Open `path` for reading without following a symlink at the last component.
///
/// `O_NONBLOCK` is what lets a FIFO with no writer be opened and then refused
/// by the `is_file` check, instead of blocking the caller's thread on `open`.
/// It changes nothing for a regular file. Other targets keep the
/// `symlink_metadata` checks above.
#[cfg(unix)]
fn open_no_follow(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}

#[cfg(not(unix))]
fn open_no_follow(path: &Path) -> std::io::Result<File> {
    File::open(path)
}

/// `open` with `O_NOFOLLOW` answers `ELOOP` for a symlink.
fn is_symlink_refusal(e: &std::io::Error) -> bool {
    #[cfg(unix)]
    {
        e.raw_os_error() == Some(libc::ELOOP)
    }
    #[cfg(not(unix))]
    {
        let _ = e;
        false
    }
}

/// Whether `path` itself is a symlink. A missing path is not one.
fn is_symlink(path: &Path) -> Result<bool, ActionError> {
    match std::fs::symlink_metadata(path) {
        Ok(m) => Ok(m.file_type().is_symlink()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const CAP: u64 = 64;

    fn rel() -> String {
        format!("assets/{HASH}.md")
    }

    fn workspace() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        dir
    }

    fn put(root: &Path, bytes: &[u8]) {
        std::fs::write(root.join(rel()), bytes).unwrap();
    }

    fn refused(root: &Path, path: &str) {
        let got = read_read_later_asset_text(root, path, CAP);
        assert!(
            matches!(got, Err(ActionError::InvalidAssetPath(_))),
            "{path}: {got:?}"
        );
    }

    #[test]
    fn a_valid_article_is_read_as_text() {
        let ws = workspace();
        put(ws.path(), "# Título\n\ncorpo".as_bytes());
        let got = read_read_later_asset_text(ws.path(), &rel(), CAP).unwrap();
        assert_eq!(got.as_deref(), Some("# Título\n\ncorpo"));
    }

    #[test]
    fn a_file_a_peer_has_not_shipped_yet_is_none() {
        let ws = workspace();
        assert_eq!(
            read_read_later_asset_text(ws.path(), &rel(), CAP).unwrap(),
            None
        );
    }

    #[test]
    fn a_workspace_without_an_assets_dir_is_none() {
        let ws = tempfile::tempdir().unwrap();
        assert_eq!(
            read_read_later_asset_text(ws.path(), &rel(), CAP).unwrap(),
            None
        );
    }

    #[test]
    fn a_wrong_prefix_is_refused() {
        let ws = workspace();
        std::fs::create_dir_all(ws.path().join("pages")).unwrap();
        std::fs::write(ws.path().join(format!("pages/{HASH}.md")), "x").unwrap();
        refused(ws.path(), &format!("pages/{HASH}.md"));
        refused(ws.path(), &format!("./assets/{HASH}.md"));
        refused(ws.path(), &format!("assets/sub/{HASH}.md"));
    }

    #[test]
    fn uppercase_hex_is_refused() {
        let ws = workspace();
        refused(ws.path(), &format!("assets/{}.md", HASH.to_uppercase()));
    }

    #[test]
    fn a_hash_of_63_or_65_chars_is_refused() {
        let ws = workspace();
        refused(ws.path(), &format!("assets/{}.md", &HASH[..63]));
        refused(ws.path(), &format!("assets/{HASH}0.md"));
    }

    #[test]
    fn another_extension_is_refused() {
        let ws = workspace();
        std::fs::write(ws.path().join(format!("assets/{HASH}.txt")), "x").unwrap();
        refused(ws.path(), &format!("assets/{HASH}.txt"));
    }

    #[test]
    fn parent_traversal_is_refused() {
        let ws = workspace();
        refused(ws.path(), &format!("../assets/{HASH}.md"));
        refused(ws.path(), &format!("assets/../{HASH}.md"));
        refused(ws.path(), "assets/../x");
        refused(ws.path(), &format!("assets/../../{HASH}.md"));
    }

    #[test]
    fn an_absolute_path_is_refused() {
        let ws = workspace();
        put(ws.path(), b"x");
        let abs = ws.path().join(rel());
        refused(ws.path(), abs.to_str().unwrap());
        refused(ws.path(), &format!("/assets/{HASH}.md"));
    }

    #[test]
    fn a_backslash_path_is_refused() {
        let ws = workspace();
        refused(ws.path(), &format!("assets\\{HASH}.md"));
        refused(ws.path(), &format!("assets/..\\{HASH}.md"));
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_file_is_refused_even_when_it_points_inside_the_workspace() {
        let ws = workspace();
        let target = ws.path().join("secret.md");
        std::fs::write(&target, "private").unwrap();
        std::os::unix::fs::symlink(&target, ws.path().join(rel())).unwrap();
        refused(ws.path(), &rel());
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_assets_dir_pointing_outside_the_root_is_refused() {
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join(format!("{HASH}.md")), "private").unwrap();
        let ws = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), ws.path().join("assets")).unwrap();
        refused(ws.path(), &rel());
    }

    #[test]
    fn a_file_over_the_cap_is_refused_and_one_at_the_cap_is_read() {
        let ws = workspace();
        put(ws.path(), &vec![b'a'; CAP as usize]);
        assert_eq!(
            read_read_later_asset_text(ws.path(), &rel(), CAP)
                .unwrap()
                .map(|s| s.len()),
            Some(CAP as usize)
        );
        put(ws.path(), &vec![b'a'; CAP as usize + 1]);
        let got = read_read_later_asset_text(ws.path(), &rel(), CAP);
        assert!(
            matches!(got, Err(ActionError::AssetTooLarge { size, limit }) if size == CAP + 1 && limit == CAP),
            "{got:?}"
        );
    }

    #[test]
    fn content_that_is_not_utf8_is_refused() {
        let ws = workspace();
        put(ws.path(), &[0xff, 0xfe, 0xfd]);
        let got = read_read_later_asset_text(ws.path(), &rel(), CAP);
        assert!(
            matches!(&got, Err(ActionError::Io(e)) if e.kind() == std::io::ErrorKind::InvalidData),
            "{got:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn open_refuses_a_symlink_swapped_in_after_the_checks() {
        // Calls the helper directly, past the `symlink_metadata` pre-check,
        // which is the window `O_NOFOLLOW` closes.
        let ws = workspace();
        let target = ws.path().join("secret.md");
        std::fs::write(&target, "private").unwrap();
        let link = ws.path().join(rel());
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let err = open_no_follow(&link).expect_err("a symlink must not be opened");
        assert!(is_symlink_refusal(&err), "{err:?}");
        std::fs::remove_file(&link).unwrap();
        std::fs::write(&link, "x").unwrap();
        assert!(open_no_follow(&link).is_ok());
    }

    #[test]
    fn a_file_deleted_before_the_open_is_none() {
        let ws = workspace();
        let missing = ws.path().join(rel());
        let err = open_no_follow(&missing).expect_err("nothing to open");
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    }

    // No FIFO test: creating one needs `libc::mkfifo`, which is `unsafe`, and
    // this crate is `#![forbid(unsafe_code)]`. `nix` is not a dependency here.

    #[test]
    fn a_directory_with_the_right_name_is_refused() {
        let ws = workspace();
        std::fs::create_dir_all(ws.path().join(rel())).unwrap();
        refused(ws.path(), &rel());
    }
}
