//! Fixture materialisation for the plain Markdown e2e: the committed
//! text tree plus the files a repo should not carry (binary bytes, a
//! BOM, CRLF, hidden folders).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// A real 1x1 PNG, written from the test instead of committed.
pub const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

/// A second image whose bytes differ from [`PNG`]: assets are
/// content-addressed, so identical bytes would collapse into one file.
pub fn logo_png() -> Vec<u8> {
    let mut bytes = PNG.to_vec();
    bytes.push(0x00);
    bytes
}

pub fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/markdown-docs")
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("mkdir");
    for entry in fs::read_dir(from).expect("read fixture dir") {
        let entry = entry.expect("entry");
        let dest = to.join(entry.file_name());
        if entry.file_type().expect("type").is_dir() {
            copy_tree(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).expect("copy");
        }
    }
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    fs::write(p, bytes).expect("write");
}

/// The committed tree copied into a tempdir, plus the generated files.
pub fn materialise() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    copy_tree(&fixture_dir(), dir.path());
    let root = dir.path();
    put(root, "img/diagram.png", PNG);
    put(root, "notes/img/logo.png", &logo_png());
    put(
        root,
        "legacy/latin1.md",
        b"# Caf\xE9 notes\n\nna\xEFve text\n",
    );
    put(root, "bom.md", b"\xEF\xBB\xBF# With BOM\n\nbody\n");
    put(root, "crlf.md", b"# Windows file\r\n\r\n- one\r\n- two\r\n");
    put(root, "empty.md", b"");
    put(root, "Foo.md", b"upper case file name\n");
    // On a case-insensitive filesystem (APFS and NTFS by default) this
    // overwrites `Foo.md` instead of adding a file; `case_pair_lands`
    // tells a test which of the two trees it got.
    put(root, "foo.md", b"lower case file name\n");
    put(root, ".git/HEAD", b"ref: refs/heads/main\n");
    put(root, ".obsidian/x.md", b"- must never be imported\n");
    put(root, "node_modules/pkg/README.md", b"vendored\n");
    dir
}

/// Whether `Foo.md` and `foo.md` are two files under `root`, which is
/// only true on a case-sensitive filesystem. The slug collision between
/// them is the case the fixture exists to show, and it cannot exist
/// where the second write lands on the first.
pub fn case_pair_lands(root: &Path) -> bool {
    fs::read_dir(root)
        .expect("read root")
        .filter_map(Result::ok)
        .filter(|e| e.file_name().eq_ignore_ascii_case("foo.md"))
        .count()
        == 2
}

/// Every file under `root` mapped to its bytes: a read-only proof is
/// comparing two of these.
pub fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).expect("read dir") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if entry.file_type().expect("type").is_dir() {
                walk(&path, root, out);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .expect("under root")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, fs::read(&path).expect("read"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}
