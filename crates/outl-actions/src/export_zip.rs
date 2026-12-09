//! Pack an export folder into one zip, so a phone can hand it to the share sheet.
//!
//! `export_markdown` leaves a folder of plain Markdown in the app's
//! sandbox. On iOS nobody can reach that folder from the Files app, and a
//! folder is not something the system share sheet takes as one item. A
//! single `outl-export-<stamp>.zip` is: Save to Files, iCloud Drive and
//! AirDrop all accept it.
//!
//! This module only packs. It never touches the export folder, and the only
//! files it ever deletes are earlier `outl-export-*` archives in the
//! staging directory the caller hands it.

use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};

use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Prefix `export_markdown` gives every folder it creates, and the only
/// folders [`resolve_export_dir`] lets a client ask to share.
const EXPORT_PREFIX: &str = "outl-export-";

/// Suffix of a half-written archive, renamed away once it is complete.
const PARTIAL_SUFFIX: &str = ".zip.part";

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.into())
}

/// Validate an export folder path that arrived from the webview.
///
/// Accepts only an existing directory named `outl-export-*` that sits
/// directly under `export_parent`, after resolving symlinks and `..`.
/// Anything else is `InvalidInput`, so the share command cannot be turned
/// into "zip any readable folder".
pub fn resolve_export_dir(export_parent: &Path, dir: &Path) -> io::Result<PathBuf> {
    let parent = export_parent.canonicalize()?;
    let dir = dir.canonicalize()?;
    if !dir.is_dir() {
        return Err(invalid("export path is not a directory"));
    }
    let named_like_export = dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with(EXPORT_PREFIX));
    if dir.parent() != Some(parent.as_path()) || !named_like_export {
        return Err(invalid("not an export folder of this workspace"));
    }
    Ok(dir)
}

/// Zip `export_dir` into `<out_dir>/<folder name>.zip` and return that path.
///
/// Every entry is prefixed with the folder name and uses `/` separators, so
/// unzipping yields one folder. Directories are explicit entries, so an
/// empty `assets/` survives. Symlinks are skipped. Earlier `outl-export-*`
/// archives in `out_dir` are removed first (best effort), which is what
/// keeps repeated shares from piling up. `out_dir` must not live inside
/// `export_dir`.
pub fn zip_export(export_dir: &Path, out_dir: &Path) -> io::Result<PathBuf> {
    if !export_dir.is_dir() {
        return Err(invalid("export path is not a directory"));
    }
    let name = export_dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| invalid("export folder has no usable name"))?
        .to_owned();
    fs::create_dir_all(out_dir)?;
    if out_dir
        .canonicalize()?
        .starts_with(export_dir.canonicalize()?)
    {
        return Err(invalid("staging directory is inside the export folder"));
    }
    prune_stale(out_dir);

    let final_path = out_dir.join(format!("{name}.zip"));
    let part_path = out_dir.join(format!("{name}{PARTIAL_SUFFIX}"));
    if let Err(e) = write_archive(export_dir, &name, &part_path) {
        let _ = fs::remove_file(&part_path);
        return Err(e);
    }
    fs::rename(&part_path, &final_path)?;
    Ok(final_path)
}

fn write_archive(export_dir: &Path, name: &str, dest: &Path) -> io::Result<()> {
    let mut zip = ZipWriter::new(File::create(dest)?);
    let dir_options = SimpleFileOptions::default();
    zip.add_directory(format!("{name}/"), dir_options)?;
    for entry in WalkDir::new(export_dir)
        .min_depth(1)
        .follow_links(false)
        .sort_by_file_name()
    {
        let entry = entry?;
        let rel = entry_name(export_dir, entry.path())?;
        let kind = entry.file_type();
        if kind.is_dir() {
            zip.add_directory(format!("{name}/{rel}/"), dir_options)?;
        } else if kind.is_file() {
            let size = entry.metadata()?.len();
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .large_file(size > u64::from(u32::MAX));
            zip.start_file(format!("{name}/{rel}"), options)?;
            io::copy(&mut File::open(entry.path())?, &mut zip)?;
        }
    }
    zip.finish()?;
    Ok(())
}

/// Path of `path` under `root`, joined with `/`. Any component that is not a
/// plain name (`..`, a root, a drive prefix) is an error, so an archive can
/// never carry an absolute or escaping entry.
fn entry_name(root: &Path, path: &Path) -> io::Result<String> {
    let rel = path
        .strip_prefix(root)
        .map_err(|_| invalid("entry outside the export folder"))?;
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(s) => parts.push(
                s.to_str()
                    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "non-UTF-8 name"))?,
            ),
            _ => return Err(invalid("unsafe component in export path")),
        }
    }
    Ok(parts.join("/"))
}

/// Remove archives (and half-written ones) an earlier share left behind.
/// Only regular files named `outl-export-*.zip[.part]` qualify.
fn prune_stale(out_dir: &Path) {
    let Ok(entries) = fs::read_dir(out_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(n) = file_name.to_str() else {
            continue;
        };
        let stale =
            n.starts_with(EXPORT_PREFIX) && (n.ends_with(".zip") || n.ends_with(PARTIAL_SUFFIX));
        if stale && entry.file_type().is_ok_and(|t| t.is_file()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests;
