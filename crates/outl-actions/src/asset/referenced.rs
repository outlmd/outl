//! "Is anyone still pointing at this asset", and the removal that asks.
//!
//! The read-later drain stores the article it fetched as a content-addressed
//! `assets/<sha256>.md` before it knows whether a plugin will take the link.
//! When the plugin declines (`Fallback`) the file is an orphan, unless the
//! same bytes were already imported and linked, which content addressing
//! makes possible.

use std::io;
use std::path::Path;

use outl_core::property::PropValue;
use outl_core::workspace::Workspace;

use super::assets_dir;

/// Whether any block text or text property of `ws` mentions `rel`
/// (`assets/<hash>.md`).
///
/// The trash counts as a reference: a deleted block is restorable, and its
/// link would dangle. `O(nodes + properties)`, so it belongs on a
/// once-per-decision path (one read-later `Fallback`) and never on a
/// polling one.
pub fn is_asset_referenced(ws: &Workspace, rel: &str) -> bool {
    if ws
        .tree()
        .iter_nodes()
        .any(|(id, _, _)| ws.block_text(id).is_some_and(|t| t.contains(rel)))
    {
        return true;
    }
    ws.tree()
        .iter_properties()
        .any(|(_, _, value)| prop_mentions(value, rel))
}

fn prop_mentions(value: &PropValue, rel: &str) -> bool {
    match value {
        PropValue::Text(t) => t.contains(rel),
        PropValue::List(items) => items.iter().any(|v| prop_mentions(v, rel)),
        PropValue::PageRef(_) | PropValue::Tag(_) => false,
    }
}

/// Delete the asset a read-later fetch stored, and only that shape:
/// `assets/<64 lowercase hex>.md`. Returns whether a file was removed.
///
/// The caller owns the "nobody references it" decision
/// ([`is_asset_referenced`] plus its own pending-capture table); this
/// function only refuses to be a general file deleter.
pub fn remove_unreferenced_read_later_asset(root: &Path, rel: &str) -> io::Result<bool> {
    if !is_read_later_asset_path(rel) {
        return Ok(false);
    }
    let file = assets_dir(root).join(&rel["assets/".len()..]);
    match std::fs::remove_file(file) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Whether `rel` has exactly the shape a read-later fetch stores:
/// `assets/<64 lowercase hex>.md`, with nothing before, between or after.
pub fn is_read_later_asset_path(rel: &str) -> bool {
    let Some(name) = rel.strip_prefix("assets/") else {
        return false;
    };
    let Some(stem) = name.strip_suffix(".md") else {
        return false;
    };
    stem.len() == 64 && stem.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::PageKind;
    use outl_core::hlc::HlcGenerator;
    use outl_core::id::ActorId;
    // `PropValue` comes in through `super::*`.

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn rel() -> String {
        format!("assets/{HASH}.md")
    }

    fn ws() -> (Workspace, HlcGenerator) {
        let actor = ActorId::new();
        (
            Workspace::open_in_memory(actor).unwrap(),
            HlcGenerator::new(actor),
        )
    }

    #[test]
    fn only_the_read_later_shape_is_removable() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        for bad in [
            "assets/../pages/x.md".to_string(),
            "assets/a.md".to_string(),
            format!("assets/{}.pdf", HASH),
            format!("assets/{}.md", HASH.to_uppercase()),
            format!("pages/{HASH}.md"),
            format!("assets/sub/{HASH}.md"),
            format!("/assets/{HASH}.md"),
        ] {
            assert!(!is_read_later_asset_path(&bad), "{bad}");
        }
        assert!(is_read_later_asset_path(&rel()));
        let keep = dir.path().join("assets/a.md");
        std::fs::write(&keep, "x").unwrap();
        assert!(!remove_unreferenced_read_later_asset(dir.path(), "assets/a.md").unwrap());
        assert!(keep.exists());
    }

    #[test]
    fn removal_deletes_the_file_and_tolerates_a_missing_one() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        let file = dir.path().join(rel());
        std::fs::write(&file, "article").unwrap();

        assert!(remove_unreferenced_read_later_asset(dir.path(), &rel()).unwrap());
        assert!(!file.exists());
        assert!(!remove_unreferenced_read_later_asset(dir.path(), &rel()).unwrap());
    }

    #[test]
    fn a_block_that_links_the_asset_references_it() {
        let (mut w, hlc) = ws();
        let page =
            crate::page::open_or_create(&mut w, &hlc, "notes", "Notes", PageKind::Page).unwrap();
        assert!(!is_asset_referenced(&w, &rel()));

        crate::block::append_block(&mut w, &hlc, Some(page), Some(&format!("[a]({})", rel())))
            .unwrap();

        assert!(is_asset_referenced(&w, &rel()));
        assert!(!is_asset_referenced(&w, "assets/other.md"));
    }

    #[test]
    fn a_text_property_that_names_the_asset_references_it() {
        let (mut w, hlc) = ws();
        let page =
            crate::page::open_or_create(&mut w, &hlc, "notes", "Notes", PageKind::Page).unwrap();
        crate::page::set_property(&mut w, &hlc, page, "source", Some(PropValue::Text(rel())))
            .unwrap();

        assert!(is_asset_referenced(&w, &rel()));
    }
}
