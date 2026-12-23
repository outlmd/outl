use std::path::Path;

use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;

use super::matcher::{Matcher, Owner};
use super::rewrite_unlinked_mention;
use crate::page::{open_or_create, page_meta, PageKind, ALIAS_KEY};
use crate::{append_block, edit_text, set_property, PageMeta};

/// What the matcher for one page named `name` finds in `text`.
fn found(name: &str, text: &str) -> Vec<String> {
    let matcher = Matcher::new([Owner {
        slug: "p".into(),
        name: name.into(),
        is_alias: false,
    }]);
    matcher
        .mentions(text)
        .into_iter()
        .map(|m| text[m.range].to_string())
        .collect()
}

#[test]
fn matching_ignores_case_beyond_ascii() {
    assert_eq!(found("Data", "DATA and data"), ["DATA", "data"]);
    assert_eq!(found("Ação", "uma AÇÃO agora"), ["AÇÃO"]);
    // `İ` lower-cases to more bytes than it has; offsets must survive.
    assert_eq!(found("data", "İİ then Data."), ["Data"]);
}

#[test]
fn only_whole_words_match() {
    for text in ["database", "metadata", "dataç", "data2", "édata"] {
        assert!(found("data", text).is_empty(), "{text}");
    }
    for text in [
        "(data)", "data.", "**data**", "*data*", "~~data~~", "==data==",
    ] {
        assert_eq!(found("data", text), ["data"], "{text}");
    }
}

#[test]
fn short_names_are_ignored() {
    assert!(found("go", "go now").is_empty());
    assert_eq!(found("rio", "rio now"), ["rio"]);
}

#[test]
fn code_links_tags_urls_and_paths_are_skipped() {
    for text in [
        "`data`",
        "```\ndata\n```",
        "~~~\ndata\n~~~",
        "[[data]]",
        "![[data]]",
        "[[a/b/data]]",
        "#data",
        "a/b/data",
        "data/raw",
        "https://x.com/?q=data",
        "http://data.example",
        "see:https://x.com/?data",
        "[data](https://x.com)",
        "[x](data)",
        "![data](a.png)",
    ] {
        assert!(found("data", text).is_empty(), "{text}");
    }
    assert_eq!(found("data", "```\ndata\n```\nmore data"), ["data"]);
}

#[test]
fn overlapping_names_are_both_seen() {
    let owners = ["Rust", "Rust Book"].map(|name| Owner {
        slug: name.into(),
        name: name.into(),
        is_alias: false,
    });
    assert_eq!(Matcher::new(owners).mentions("the Rust Book").len(), 2);
}

fn meta(title: &str, slug: &str) -> PageMeta {
    PageMeta {
        id: String::new(),
        slug: slug.into(),
        title: title.into(),
        kind: PageKind::Page,
        icon: None,
        pinned: false,
        page_type: None,
        aliases: Vec::new(),
    }
}

fn rewrite(text: &str, title: &str, aliases: &[&str]) -> Option<String> {
    let aliases: Vec<String> = aliases.iter().map(|a| a.to_string()).collect();
    rewrite_unlinked_mention(text, &meta(title, "the-slug"), &aliases, &|_| false)
}

#[test]
fn rewrite_links_only_the_first_mention() {
    assert_eq!(
        rewrite("TODO `data` data and data", "Data", &[]).as_deref(),
        Some("TODO `data` [[Data]] and data")
    );
    assert_eq!(rewrite("nothing here", "Data", &[]), None);
}

#[test]
fn rewrite_keeps_the_declared_alias() {
    assert_eq!(
        rewrite("ping ANINHA", "Ana Maria", &["Aninha"]).as_deref(),
        Some("ping [[Aninha]]")
    );
}

#[test]
fn rewrite_falls_back_to_the_slug() {
    assert_eq!(
        rewrite("see a]]b", "a]]b", &[]).as_deref(),
        Some("see [[the-slug]]")
    );
    let taken = rewrite_unlinked_mention("see data", &meta("Data", "other"), &[], &|_| true);
    assert_eq!(taken.as_deref(), Some("see [[other]]"));
}

#[test]
fn task_marker_is_not_a_mention() {
    assert_eq!(rewrite("TODO write", "todo", &[]), None);
}

struct Lab {
    ws: Workspace,
    hlc: HlcGenerator,
}

impl Lab {
    fn new() -> Self {
        let actor = ActorId::new();
        Self {
            ws: Workspace::open_in_memory(actor).expect("workspace"),
            hlc: HlcGenerator::new(actor),
        }
    }

    fn page(&mut self, slug: &str, title: &str) -> NodeId {
        open_or_create(&mut self.ws, &self.hlc, slug, title, PageKind::Page).expect("page")
    }

    fn block(&mut self, page: NodeId, text: &str) -> NodeId {
        append_block(&mut self.ws, &self.hlc, Some(page), Some(text)).expect("block")
    }

    fn meta(&self, page: NodeId) -> PageMeta {
        page_meta(&self.ws, page).expect("meta")
    }

    fn link(&mut self, block: NodeId, page: NodeId) -> Option<String> {
        let meta = self.meta(page);
        super::link_unlinked_mention(&mut self.ws, &self.hlc, block, &meta).expect("link")
    }
}

#[test]
fn linking_writes_one_edit_and_is_idempotent() {
    let mut lab = Lab::new();
    let target = lab.page("data", "Data");
    let notes = lab.page("notes", "Notes");
    let block = lab.block(notes, "raw data");

    let before = lab.ws.log().len();
    assert_eq!(lab.link(block, target).as_deref(), Some("raw [[Data]]"));
    assert_eq!(lab.ws.log().len(), before + 1);
    assert_eq!(lab.link(block, target), None);
    assert_eq!(lab.ws.log().len(), before + 1);

    let index = crate::build_backlink_index_with_unlinked(&lab.ws, Path::new("/nowhere"));
    let meta = lab.meta(target);
    assert_eq!(index.for_page(&lab.ws, &meta).len(), 1);
    assert!(index.unlinked_for_page(&lab.ws, &meta).is_empty());
}

#[test]
fn linking_skips_self_and_already_linked_blocks() {
    let mut lab = Lab::new();
    let target = lab.page("data", "Data");
    let notes = lab.page("notes", "Notes");
    let own = lab.block(target, "data about data");
    let tagged = lab.block(notes, "#data is data");
    assert_eq!(lab.link(own, target), None);
    assert_eq!(lab.link(tagged, target), None);
}

#[test]
fn a_shadowed_alias_is_not_a_name() {
    let mut lab = Lab::new();
    let alpha = lab.page("alpha", "Alpha");
    lab.page("beta", "Beta");
    let alias = Some(PropValue::Text("Beta".into()));
    set_property(&mut lab.ws, &lab.hlc, alpha, ALIAS_KEY, alias).expect("alias");
    let notes = lab.page("notes", "Notes");
    let block = lab.block(notes, "about beta");

    assert_eq!(lab.link(block, alpha), None);
    let index = crate::build_backlink_index_with_unlinked(&lab.ws, Path::new("/nowhere"));
    assert!(index
        .unlinked_for_page(&lab.ws, &lab.meta(alpha))
        .is_empty());
    edit_text(&mut lab.ws, &lab.hlc, block, "about alpha").expect("edit");
    assert!(lab.link(block, alpha).is_some());
}

#[test]
fn plain_builders_scan_nothing() {
    let mut lab = Lab::new();
    let target = lab.page("data", "Data");
    let notes = lab.page("notes", "Notes");
    lab.block(notes, "data");
    let index = crate::build_backlink_index(&lab.ws, Path::new("/nowhere"));
    assert!(index.unlinked.is_none());
    assert!(index
        .unlinked_for_page(&lab.ws, &lab.meta(target))
        .is_empty());
}

/// Invariant 15: a block edit re-scans its page only, and the automaton
/// is rebuilt only when a name changes.
#[test]
fn only_a_name_change_rebuilds_the_automaton() {
    let mut lab = Lab::new();
    let target = lab.page("data", "Data");
    let notes = lab.page("notes", "Notes");
    lab.block(target, "one");
    lab.block(notes, "two");
    lab.block(notes, "three");
    let root = tempfile::TempDir::new().expect("tempdir");
    crate::apply_all_pages_md(&lab.ws, root.path());
    let mut index = crate::build_backlink_index_from_disk_with_unlinked(
        &crate::list_pages(&lab.ws),
        root.path(),
    );
    let counts = |index: &crate::BacklinkIndex| {
        let u = index.unlinked.as_ref().expect("unlinked");
        (u.automaton_builds, u.blocks_scanned)
    };
    assert_eq!(counts(&index), (1, 3));

    index.reindex_page_from_disk(&lab.meta(notes), root.path());
    assert_eq!(counts(&index), (1, 5));

    let alias = Some(PropValue::Text("facts".into()));
    set_property(&mut lab.ws, &lab.hlc, target, ALIAS_KEY, alias).expect("alias");
    index.reindex_page_from_disk(&lab.meta(target), root.path());
    assert_eq!(counts(&index), (2, 8));
}
