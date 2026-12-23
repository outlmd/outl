//! Evernote `.enex` import, end to end over the fixtures.

mod common;

use std::path::PathBuf;

use common::{import_with, import_with_opts, read};
use outl_import::adapters::EvernoteAdapter;
use outl_import::ImportOptions;

const HASH_LINK: &str = "[hello.txt](assets/";

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/evernote")
}

#[test]
fn imports_notebooks_stacks_tags_links_and_attachments() {
    let opts = ImportOptions {
        preserve_timestamps: true,
        ..ImportOptions::default()
    };
    let (ws, report) = import_with_opts(&EvernoteAdapter, &fixtures(), &opts);
    let page = |name: &str| read(&ws.root.join("pages").join(name));

    let shopping = page("shopping.md");
    for expected in [
        "source:: evernote",
        "notebook:: Inbox",
        "created:: 2024-01-02T03:04:05+00:00",
        "edited:: 2024-02-03T04:05:06+00:00",
        "- # List",
        "- Fruit\n  - Apple\n- Bread",
        "- DONE pay rent",
        "- TODO call **home** today",
        "[[Roadmap]], [Meeting](evernote:///view/1/s1/b/b/) and [Gone](evernote:///view/1/s1/c/c/).",
        HASH_LINK,
    ] {
        assert!(shopping.contains(expected), "{expected:?} in\n{shopping}");
    }
    assert!(!shopping.contains("stack::"), "{shopping}");
    assert!(shopping.contains("| a\\|b"), "{shopping}");

    let tags = shopping
        .lines()
        .find_map(|l| l.strip_prefix("tags:: "))
        .expect("tags");
    assert_eq!(
        outl_md::tags_property_names(tags),
        ["errand", "home/kitchen", "to read"]
    );

    let roadmap = page("roadmap.md");
    assert!(roadmap.contains("notebook:: Projects"), "{roadmap}");
    assert!(roadmap.contains("stack:: Work"), "{roadmap}");

    assert!(page("meeting.md").contains("first"));
    assert!(page("meeting-projects.md").contains("second"));

    assert_eq!(report.refs_resolved, 1);
    assert_eq!(report.refs_unresolved, 2);
    assert_eq!(report.assets_copied, 1);
    assert_eq!(report.tables_converted, 1);
    assert!(report.warnings[0]
        .detail
        .contains("`Meeting` (Inbox, Projects)"));
    assert!(report
        .warnings
        .iter()
        .any(|w| w.page == "Shopping" && w.detail.contains("Gone")));
    let reconciliation = report.reconciliation.as_ref().expect("reconciliation");
    assert!(reconciliation.balanced, "{reconciliation:?}");
    assert_eq!(report.landed_blocks, report.blocks);
}

#[test]
fn no_assets_and_no_timestamps_are_reported_not_written() {
    let opts = ImportOptions {
        import_assets: false,
        ..ImportOptions::default()
    };
    let (ws, report) = import_with_opts(&EvernoteAdapter, &fixtures(), &opts);
    let shopping = read(&ws.root.join("pages/shopping.md"));
    assert!(
        shopping.contains("[Evernote attachment: hello.txt, text/plain, md5 5d41402a"),
        "{shopping}"
    );
    assert!(!shopping.contains("created::"), "{shopping}");
    assert!(!ws.root.join("assets").exists());
    assert_eq!(report.assets_copied, 0);
    assert_eq!(report.timestamps_dropped, 2);
}

#[test]
fn an_oversized_attachment_is_counted_missing() {
    let opts = ImportOptions {
        max_bytes: 2,
        ..ImportOptions::default()
    };
    let file = fixtures().join("Inbox.enex");
    let (_ws, report) = import_with_opts(&EvernoteAdapter, &file, &opts);
    assert_eq!(report.assets_missing, 1);
}

#[test]
fn a_truncated_export_is_refused() {
    let dir = common::fixture_tree(&[("a.enex", "<en-export><note><title>A</title>")]);
    let mut report = outl_import::ImportReport::new("evernote");
    let parsed = outl_import::SourceAdapter::parse(&EvernoteAdapter, dir.path(), &mut report);
    assert!(parsed.is_err());
}

#[test]
fn a_single_file_only_links_within_itself() {
    let (ws, report) = import_with(&EvernoteAdapter, &fixtures().join("Inbox.enex"));
    let shopping = read(&ws.root.join("pages/shopping.md"));
    assert!(shopping.contains("[[Meeting]]"), "{shopping}");
    assert!(shopping.contains("[Roadmap](evernote:///"), "{shopping}");
    assert_eq!(report.refs_resolved, 1);
    assert_eq!(report.refs_unresolved, 2);
}
