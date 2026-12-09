//! The archive carries exactly the export, and nothing that can escape it.

use std::fs;
use std::io::Read;

use super::*;
use crate::export_md::export_markdown;

fn write(path: &Path, body: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn read_zip(path: &Path) -> zip::ZipArchive<File> {
    zip::ZipArchive::new(File::open(path).unwrap()).unwrap()
}

fn names(path: &Path) -> Vec<String> {
    read_zip(path)
        .file_names()
        .map(|n| n.unwrap().into_owned())
        .collect()
}

fn entry_bytes(path: &Path, name: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    read_zip(path)
        .by_name(name)
        .unwrap()
        .read_to_end(&mut buf)
        .unwrap();
    buf
}

fn export_dir(root: &Path) -> PathBuf {
    let dir = root.join("outl-export-x");
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn round_trips_a_real_export_byte_for_byte() {
    let ws = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    write(&ws.path().join("pages/foo.md"), b"- hello\n");
    write(&ws.path().join("pages/ns/bar.md"), b"- nested\n");
    write(&ws.path().join("journals/2026_10_12.md"), b"- today\n");
    write(
        &ws.path().join("assets/pic.png"),
        &[0, 159, 146, 150, 255, 0],
    );
    let report = export_markdown(ws.path(), out.path(), "s").unwrap();

    let zip = zip_export(&report.dir, stage.path()).unwrap();

    assert_eq!(zip, stage.path().join("outl-export-s.zip"));
    assert_eq!(
        entry_bytes(&zip, "outl-export-s/pages/foo.md"),
        b"- hello\n"
    );
    assert_eq!(
        entry_bytes(&zip, "outl-export-s/pages/ns/bar.md"),
        b"- nested\n"
    );
    assert_eq!(
        entry_bytes(&zip, "outl-export-s/journals/2026_10_12.md"),
        b"- today\n"
    );
    assert_eq!(
        entry_bytes(&zip, "outl-export-s/assets/pic.png"),
        [0, 159, 146, 150, 255, 0]
    );
}

#[test]
fn nested_folders_become_directory_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    let dir = export_dir(tmp.path());
    write(&dir.join("pages/a/b/c.md"), b"- deep\n");

    let zip = zip_export(&dir, stage.path()).unwrap();

    let all = names(&zip);
    for expected in [
        "outl-export-x/",
        "outl-export-x/pages/",
        "outl-export-x/pages/a/",
        "outl-export-x/pages/a/b/",
        "outl-export-x/pages/a/b/c.md",
    ] {
        assert!(all.iter().any(|n| n == expected), "{expected} in {all:?}");
    }
}

#[test]
fn an_empty_folder_gives_only_the_root_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    let dir = export_dir(tmp.path());

    let zip = zip_export(&dir, stage.path()).unwrap();

    assert_eq!(names(&zip), vec!["outl-export-x/".to_owned()]);
}

#[test]
fn an_empty_subfolder_survives() {
    let tmp = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    let dir = export_dir(tmp.path());
    fs::create_dir_all(dir.join("assets")).unwrap();

    let zip = zip_export(&dir, stage.path()).unwrap();

    assert!(names(&zip).contains(&"outl-export-x/assets/".to_owned()));
}

#[test]
fn a_file_or_missing_path_is_refused_and_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    let file = tmp.path().join("outl-export-file");
    write(&file, b"x");

    for bad in [file, tmp.path().join("outl-export-missing")] {
        let err = zip_export(&bad, stage.path()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }
    assert_eq!(fs::read_dir(stage.path()).unwrap().count(), 0);
}

#[test]
fn no_entry_is_absolute_escaping_or_backslashed() {
    let tmp = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    let dir = export_dir(tmp.path());
    write(&dir.join("pages/a/b.md"), b"- x\n");
    write(&dir.join("assets/c.bin"), b"c");

    let zip = zip_export(&dir, stage.path()).unwrap();

    for n in names(&zip) {
        assert!(n.starts_with("outl-export-x/"), "{n}");
        assert!(!n.starts_with('/'), "{n}");
        assert!(!n.contains(".."), "{n}");
        assert!(!n.contains('\\'), "{n}");
    }
}

#[cfg(unix)]
#[test]
fn symlinks_are_skipped_not_followed() {
    let tmp = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    let secret = tmp.path().join("secret.txt");
    write(&secret, b"nope");
    let dir = export_dir(tmp.path());
    write(&dir.join("pages/a.md"), b"- a\n");
    std::os::unix::fs::symlink(&secret, dir.join("pages/link.md")).unwrap();
    std::os::unix::fs::symlink(tmp.path(), dir.join("loop")).unwrap();

    let zip = zip_export(&dir, stage.path()).unwrap();

    let all = names(&zip);
    assert!(all.contains(&"outl-export-x/pages/a.md".to_owned()));
    assert!(!all
        .iter()
        .any(|n| n.contains("link.md") || n.contains("loop")));
}

#[test]
fn a_second_zip_replaces_the_first_and_never_touches_the_markdown() {
    let ws = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    write(&ws.path().join("pages/a.md"), b"- a\n");
    let first = export_markdown(ws.path(), out.path(), "one").unwrap();
    let second = export_markdown(ws.path(), out.path(), "two").unwrap();
    let keep = stage.path().join("unrelated.zip");
    write(&keep, b"mine");

    let zip_one = zip_export(&first.dir, stage.path()).unwrap();
    assert!(zip_one.exists());
    let zip_two = zip_export(&second.dir, stage.path()).unwrap();

    assert!(!zip_one.exists());
    assert!(zip_two.exists());
    assert!(keep.exists(), "only outl-export-* archives are pruned");
    assert!(first.dir.join("pages/a.md").exists());
    assert!(second.dir.join("pages/a.md").exists());
    assert!(!stage.path().join("outl-export-two.zip.part").exists());
}

#[test]
fn a_staging_dir_inside_the_export_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = export_dir(tmp.path());
    write(&dir.join("pages/a.md"), b"- a\n");

    let err = zip_export(&dir, &dir.join("stage")).unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn resolve_accepts_an_export_folder_directly_under_the_parent() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = export_dir(tmp.path());
    assert_eq!(
        resolve_export_dir(tmp.path(), &dir).unwrap(),
        dir.canonicalize().unwrap()
    );
}

#[test]
fn resolve_rejects_anything_else() {
    let tmp = tempfile::tempdir().unwrap();
    let parent = tmp.path().join("exports");
    let dir = export_dir(&parent);
    let sibling = parent.join("pages");
    fs::create_dir_all(&sibling).unwrap();
    let outside = export_dir(tmp.path());
    let nested = dir.join("outl-export-inner");
    fs::create_dir_all(&nested).unwrap();
    let file = parent.join("outl-export-file");
    write(&file, b"x");
    let dotdot = dir.join("..").join("..");

    for bad in [sibling, outside, nested, file, dotdot, parent.clone()] {
        let err = resolve_export_dir(&parent, &bad).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{bad:?}");
    }
    let missing = resolve_export_dir(&parent, &parent.join("outl-export-gone")).unwrap_err();
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
}
