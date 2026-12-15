//! The Reader example's **shipped bundle**, end to end through the real Boa
//! engine and the public `PluginHost` API.
//!
//! Same shape as `page_view_demo.rs`, for the larger consumer of API 1.1: a
//! capture files an article, the bridge writes highlights, notes, progress and
//! the one journal line, and the views read the saved article through
//! `ctx.assets.readText` on both a rich host and a text-only one (the TUI).

mod reader_support;

use outl_actions::backlinks::backlinks_for_page;
use outl_actions::page::{self, PageKind};
use outl_actions::tree;
use outl_plugins::{
    Capability, Permission, PluginError, PluginManifest, ReadLaterEvent, ReadLaterVerdict,
    MAX_BRIDGE_ARGS_BYTES,
};
use reader_support::*;
use serde_json::json;

const OTHER: &str = "01HZZZZZZZZZZZZZZZZZZZEFGH";
const OTHER_SLUG: &str = "another-piece-zzefgh";
const CALM: &str = "not on this device yet";

// --- 1. the manifest ---------------------------------------------------------

#[test]
fn the_example_declares_what_the_tests_below_rely_on() {
    let m = PluginManifest::parse(MANIFEST).unwrap();
    assert_eq!(m.id, ID);
    let views = &m.contributes.page_views;
    let types: Vec<&str> = views.iter().map(|v| v.page_type.as_str()).collect();
    assert_eq!(types, ["article", "reading-queue"]);
    for cap in [
        Capability::PageView,
        Capability::CaptureReadLater,
        Capability::SlashCommand,
    ] {
        assert!(m.capabilities.contains(&cap), "{cap:?}");
    }
    assert!(!m.capabilities.contains(&Capability::ContentTransformerRich));
    // Reader never touches the network and holds no secrets.
    assert_eq!(m.permissions.len(), 4, "{:?}", m.permissions);
    for p in [
        Permission::ReadPage,
        Permission::WritePage,
        Permission::SubmitOp,
    ] {
        assert!(m.permissions.contains(&p), "{p:?}");
    }
    assert!(m.permissions.contains(&Permission::StorageLocal));
    let cmds: Vec<&str> = m
        .contributes
        .commands
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    for c in [
        "highlight",
        "note",
        "remove-highlight",
        "progress",
        "done",
        "prefs",
    ] {
        assert!(cmds.contains(&c), "{c}");
    }
    let root = workspace_root();
    assert_eq!(rich_host(root.path()).page_views().len(), 2);
}

// --- 2 and 3. capture --------------------------------------------------------

#[test]
fn a_read_later_event_files_an_article_page_with_every_property() {
    let root = workspace_root();
    let mut host = rich_host(root.path());
    let (ws, _) = filed(&mut host);

    for (key, want) in [
        ("type", "article"),
        ("reading", "unread"),
        ("url", URL),
        ("title", "Rust Notes"),
        ("author", "Ada Writer"),
        ("site", "Example Review"),
        ("asset", ASSET),
        ("capture-id", CAPTURE),
        ("progress", "0"),
        ("words", "420"),
    ] {
        assert_eq!(prop(&ws, SLUG, key).as_deref(), Some(want), "{key}");
    }
    assert_eq!(prop(&ws, SLUG, "saved"), Some(today()));
    assert_eq!(prop(&ws, SLUG, "error"), None);
    // The article text stays in the asset: the body is the one link line.
    assert_eq!(texts(&ws, SLUG), [format!("[Rust Notes]({URL})")]);
}

#[test]
fn replaying_the_same_event_is_a_no_op_and_another_capture_is_another_page() {
    let (_root, mut host, mut ws, hlc) = filed_rich();
    let (ops, pages) = (ws.log().len(), page::list_all(&ws).len());

    let ev = event(CAPTURE, "Rust Notes");
    let again = host.dispatch_read_later(&mut ws, &hlc, &ev).unwrap();
    assert_eq!(again, ReadLaterVerdict::Fallback);
    assert_eq!(ws.log().len(), ops, "a replay must write nothing");
    assert_eq!(page::list_all(&ws).len(), pages);
    assert_eq!(texts(&ws, SLUG).len(), 1);

    // Same URL and title, another capture: another page, told apart by the id tail.
    capture(&mut host, &mut ws, &hlc, &event(OTHER, "Rust Notes"));
    assert_eq!(page::list_all(&ws).len(), pages + 1);
    assert!(page::find_by_slug(&ws, "rust-notes-zzefgh").is_some());
}

// --- 4. a failed fetch -------------------------------------------------------

#[test]
fn a_failed_capture_is_filed_unread_with_the_error_and_the_view_says_what_to_do() {
    let root = workspace_root();
    let mut host = rich_host(root.path());
    let (mut ws, hlc) = workspace();
    let ev = ReadLaterEvent {
        capture_id: CAPTURE.into(),
        url: "https://example.org/gone".into(),
        error: Some("HTTP 404".into()),
        captured_at_ms: 1_700_000_000_000,
        journal: today(),
        ..ReadLaterEvent::default()
    };
    capture(&mut host, &mut ws, &hlc, &ev);

    // No title: the host name stands in for it in the slug.
    let slug = "example-org-zzabcd";
    assert_eq!(prop(&ws, slug, "reading").as_deref(), Some("unread"));
    assert_eq!(prop(&ws, slug, "error").as_deref(), Some("HTTP 404"));
    assert_eq!(prop(&ws, slug, "asset"), None);

    let html = rich_html(host.render_page_view(&ws, ID, slug).unwrap());
    for want in ["could not be saved", "outl capture --read", "HTTP 404"] {
        assert!(html.contains(want), "{want}: {html}");
    }
    let text = tui_text(root.path(), &ws, slug);
    assert!(
        text.contains("could not be saved") && text.contains("(HTTP 404)"),
        "{text}"
    );
}

// --- 5. highlights -----------------------------------------------------------

#[test]
fn a_highlight_is_a_quote_block_with_its_position_and_posting_it_twice_adds_nothing() {
    let (_root, mut host, mut ws, hlc) = filed_rich();
    highlight(&mut host, &mut ws, &hlc);

    let ids = highlight_ids(&ws, SLUG);
    assert_eq!(ids.len(), 1);
    assert_eq!(ws.block_text(ids[0]).as_deref(), Some("> First paragraph"));
    assert_eq!(
        page::read_text_prop(&ws, ids[0], "at").as_deref(),
        Some("0:0-15")
    );
    let ops = ws.log().len();
    highlight(&mut host, &mut ws, &hlc);
    assert_eq!(ws.log().len(), ops);
}

#[test]
fn outl_markup_in_a_quote_is_written_literal_and_tokenizes_to_no_reference() {
    let (_root, mut host, mut ws, hlc) = filed_rich();
    let quote = "see [[x]] #tag ![[page]] ((blk-abc123)) !((blk-abc123)) [[@person]], C# is $5";
    let args = json!({ "quote": quote, "at": "0:0-15" });
    let out = call(&mut host, &mut ws, &hlc, "highlight", args);
    assert!(out.run.errors.is_empty(), "{:?}", out.run.errors);

    let ids = highlight_ids(&ws, SLUG);
    assert_eq!(ids.len(), 1);
    let text = ws.block_text(ids[0]).expect("highlight text");
    let toks = format!("{:?}", outl_md::inline::tokenize(&text));
    for kind in ["PageRef", "BlockRef", "Embed", "PageEmbed", "Tag"] {
        assert!(!toks.contains(kind), "{kind} in {text:?}: {toks}");
    }
    assert!(
        text.starts_with("> see `[[x]]` `#tag` `![[page]]`"),
        "{text}"
    );
    assert!(text.ends_with("`[[@person]]`, C# is $5"), "{text}");
    assert_eq!(
        page::read_text_prop(&ws, ids[0], "at").as_deref(),
        Some("0:0-15")
    );
}

#[test]
fn a_note_is_a_child_of_its_highlight_and_removing_the_highlight_trashes_it() {
    let (_root, mut host, mut ws, hlc) = filed_rich();
    highlight(&mut host, &mut ws, &hlc);
    let hl = highlight_ids(&ws, SLUG)[0];

    let args = json!({ "highlight": hl.to_string(), "text": "worth keeping" });
    let out = call(&mut host, &mut ws, &hlc, "note", args);
    assert!(out.run.errors.is_empty(), "{:?}", out.run.errors);
    let kids = tree::children_of(&ws, hl);
    let kids: Vec<_> = kids
        .iter()
        .map(|(id, _)| ws.block_text(*id).unwrap())
        .collect();
    assert_eq!(kids, ["worth keeping"]);
    assert!(rich_html(out.view).contains("worth keeping"));

    let args = json!({ "highlight": hl.to_string() });
    let out = call(&mut host, &mut ws, &hlc, "remove-highlight", args);
    assert!(out.run.errors.is_empty(), "{:?}", out.run.errors);
    assert!(tree::is_trashed(&ws, hl), "delete is a move to the trash");
    assert!(highlight_ids(&ws, SLUG).is_empty());
    assert!(!rich_html(out.view).contains("<mark"));
}

#[test]
fn a_bad_page_position_or_target_is_refused_with_a_notice_and_writes_nothing() {
    let (_root, mut host, mut ws, hlc) = filed_rich();
    page::open_or_create(&mut ws, &hlc, "plain", "plain", PageKind::Page).unwrap();
    let ops = ws.log().len();

    let cases = [
        json!({ "quote": "x", "at": "not a position" }),
        json!({ "quote": "x", "at": "5:9-3" }),
        json!({ "quote": "x", "at": 7 }),
        json!({ "quote": "", "at": "0" }),
        json!({ "at": "0" }),
    ];
    for args in cases {
        let out = call(&mut host, &mut ws, &hlc, "highlight", args.clone());
        assert_eq!(out.run.applied, 0, "{args}");
        assert!(!out.run.notifications.is_empty(), "{args} says why");
    }
    // A note or a removal naming a block that is not a highlight of this page.
    let body = blocks(&ws, SLUG)[0].0.to_string();
    for command in ["note", "remove-highlight"] {
        let args = json!({ "highlight": body, "text": "x" });
        let out = call(&mut host, &mut ws, &hlc, command, args);
        assert_eq!(out.run.applied, 0, "{command}");
        assert!(!out.run.notifications.is_empty(), "{command} says why");
    }
    // `call` forces the article page, so name another page by hand.
    for page in ["plain", "missing"] {
        let raw = format!(r#"{{"page":"{page}","quote":"x","at":"0"}}"#);
        let out = host.run_bridge_command(&mut ws, &hlc, ID, SLUG, "highlight", &raw);
        let out = out.expect("runs, but refuses");
        assert_eq!(out.run.applied, 0, "{page}");
        assert!(!out.run.notifications.is_empty(), "{page}");
    }
    assert_eq!(ws.log().len(), ops, "a refusal writes nothing");

    // From the palette there is no selection to act on.
    let run = host.run_command(&mut ws, &hlc, ID, "highlight").unwrap();
    assert_eq!((run.applied, run.notifications.is_empty()), (0, false));
}

#[test]
fn args_over_the_bridge_limit_or_not_an_object_are_refused_and_run_nothing() {
    let (_root, mut host, mut ws, hlc) = filed_rich();
    let ops = ws.log().len();

    let big = format!(
        r#"{{"quote":"{}","at":"0"}}"#,
        "a".repeat(MAX_BRIDGE_ARGS_BYTES)
    );
    for (command, args) in [
        ("highlight", big.as_str()),
        ("highlight", "[1]"),
        ("rm-rf", "{}"),
    ] {
        let r = host.run_bridge_command(&mut ws, &hlc, ID, SLUG, command, args);
        assert!(
            matches!(r, Err(PluginError::Refused(_))),
            "{command} {}",
            args.len()
        );
    }
    assert_eq!(ws.log().len(), ops);
}

// --- 6. done and the journal -------------------------------------------------

#[test]
fn done_twice_leaves_one_journal_line_that_is_a_backlink_of_the_article() {
    let (root, mut host, mut ws, hlc) = filed_rich();
    // A client opens today's journal before anything runs.
    page::open_today(&mut ws, &hlc).expect("today's journal");
    highlight(&mut host, &mut ws, &hlc);
    assert!(
        texts(&ws, &today()).is_empty(),
        "no journal line on capture or highlight"
    );

    call(&mut host, &mut ws, &hlc, "done", json!({}));
    call(&mut host, &mut ws, &hlc, "done", json!({}));
    assert_eq!(prop(&ws, SLUG, "reading").as_deref(), Some("done"));
    let line = format!("Finished reading [[{SLUG}]] (1 highlight)");
    assert_eq!(texts(&ws, &today()), [line]);

    // Reading it again and finishing it again is still the same day's line.
    call(
        &mut host,
        &mut ws,
        &hlc,
        "set-reading",
        json!({ "state": "reading" }),
    );
    assert_eq!(prop(&ws, SLUG, "reading").as_deref(), Some("reading"));
    call(&mut host, &mut ws, &hlc, "done", json!({}));
    assert_eq!(texts(&ws, &today()).len(), 1);

    // The link resolves: the line is a backlink of the article page.
    let meta = page::page_meta(&ws, page::find_by_slug(&ws, SLUG).unwrap()).unwrap();
    let links = backlinks_for_page(&ws, root.path(), &meta);
    assert_eq!(links.len(), 1);
    let source = links[0].source_page.as_ref().map(|p| p.slug.clone());
    assert_eq!(source, Some(today()));
    assert!(links[0].block_text.starts_with("Finished reading"));
}

#[test]
fn an_article_finished_without_highlights_says_so_and_progress_never_writes_the_journal() {
    let (_root, mut host, mut ws, hlc) = filed_rich();
    page::open_today(&mut ws, &hlc).expect("today's journal");

    for value in [10, 40, 70] {
        call(
            &mut host,
            &mut ws,
            &hlc,
            "progress",
            json!({ "value": value }),
        );
    }
    assert!(
        texts(&ws, &today()).is_empty(),
        "progress does not touch the journal"
    );
    call(&mut host, &mut ws, &hlc, "done", json!({}));
    let line = format!("Finished reading [[{SLUG}]] (no highlights)");
    assert_eq!(texts(&ws, &today()), [line]);
}

// --- 7. progress -------------------------------------------------------------

#[test]
fn progress_is_written_every_ten_points_at_the_end_and_when_final() {
    let (_root, mut host, mut ws, hlc) = filed_rich();
    let mut send = |ws: &mut outl_core::workspace::Workspace, args: serde_json::Value| {
        let ops = ws.log().len();
        call(&mut host, ws, &hlc, "progress", args);
        ws.log().len() != ops
    };

    assert!(!send(&mut ws, json!({ "value": 9 })), "under 10 points");
    assert!(!send(&mut ws, json!({ "value": 0 })));
    assert!(send(&mut ws, json!({ "value": 10 })));
    assert_eq!(prop(&ws, SLUG, "progress").as_deref(), Some("10"));
    // Scrolling an unread article is reading it.
    assert_eq!(prop(&ws, SLUG, "reading").as_deref(), Some("reading"));
    assert!(!send(&mut ws, json!({ "value": 19 })));
    assert!(send(&mut ws, json!({ "value": 17, "final": true })));
    assert_eq!(prop(&ws, SLUG, "progress").as_deref(), Some("17"));
    assert!(send(&mut ws, json!({ "value": 100 })));
    assert_eq!(prop(&ws, SLUG, "progress").as_deref(), Some("100"));
    assert!(!send(&mut ws, json!({ "value": 100, "final": true })));
    assert!(!send(&mut ws, json!({ "value": "50" })), "not a number");
}

// --- 8. views ----------------------------------------------------------------

#[test]
fn the_rich_view_marks_the_highlight_and_escapes_the_article() {
    let (_root, mut host, mut ws, hlc) = filed_rich();
    highlight(&mut host, &mut ws, &hlc);

    let html = rich_html(host.render_page_view(&ws, ID, SLUG).unwrap());
    assert!(html.starts_with("<!doctype html>"));
    for want in [
        "<mark",
        "Second paragraph with",
        "Rust Notes",
        "Example Review",
    ] {
        assert!(html.contains(want), "{want}: {html}");
    }
    // Article text is data, not markup.
    assert!(!html.contains("<script>alert(1)"), "{html}");
    assert!(html.contains("&lt;script&gt;alert(1)"), "{html}");
}

#[test]
fn the_text_form_lists_title_state_progress_and_highlights() {
    let root = workspace_root();
    let mut rich = rich_host(root.path());
    let (mut ws, hlc) = filed(&mut rich);
    highlight(&mut rich, &mut ws, &hlc);
    let hl = highlight_ids(&ws, SLUG)[0].to_string();
    call(
        &mut rich,
        &mut ws,
        &hlc,
        "note",
        json!({ "highlight": hl, "text": "a note" }),
    );
    call(&mut rich, &mut ws, &hlc, "progress", json!({ "value": 30 }));

    let text = tui_text(root.path(), &ws, SLUG);
    for want in [
        "Rust Notes",
        "State: reading",
        "Progress: 30%",
        "Highlights (1)",
        "0: First paragraph",
        "a note",
        "Second paragraph with <script>alert(1)</script> inside.",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
}

#[test]
fn the_queue_lists_the_articles_in_both_forms() {
    let (root, mut host, mut ws, hlc) = filed_rich();
    capture(&mut host, &mut ws, &hlc, &event(OTHER, "Another Piece"));
    let args = json!({ "page": OTHER_SLUG, "state": "reading" });
    let raw = args.to_string();
    host.run_bridge_command(&mut ws, &hlc, ID, SLUG, "set-reading", &raw)
        .unwrap();
    let q = page::open_or_create(&mut ws, &hlc, "reading-queue", "Queue", PageKind::Page).unwrap();
    set(&mut ws, &hlc, q, "type", "reading-queue");

    let html = rich_html(host.render_page_view(&ws, ID, "reading-queue").unwrap());
    assert!(
        html.contains("Rust Notes") && html.contains("Another Piece"),
        "{html}"
    );

    let mut tui = text_host(root.path());
    let text = text_view(tui.render_page_view(&ws, ID, "reading-queue").unwrap());
    assert!(text.starts_with("Reading queue"), "{text}");
    for want in [
        "Reading (1)",
        "Unread (1)",
        "Done (0)",
        &format!("Rust Notes [[{SLUG}]]"),
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    assert!(text.contains(&format!("[[{OTHER_SLUG}]]")), "{text}");

    // A finished article moves to Done and carries its highlight count.
    highlight(&mut host, &mut ws, &hlc);
    call(&mut host, &mut ws, &hlc, "done", json!({}));
    let text = text_view(tui.render_page_view(&ws, ID, "reading-queue").unwrap());
    assert!(
        text.contains("Done (1)") && text.contains("1 highlight"),
        "{text}"
    );
}

#[test]
fn an_article_whose_asset_is_not_here_yet_shows_the_calm_note() {
    let root = tempfile::tempdir().unwrap();
    let mut host = rich_host(root.path());
    let (ws, _) = filed(&mut host);

    let html = rich_html(host.render_page_view(&ws, ID, SLUG).unwrap());
    assert!(html.contains(CALM), "{html}");
    let text = tui_text(root.path(), &ws, SLUG);
    assert!(text.contains(CALM), "{text}");
}

#[test]
fn an_asset_path_that_is_not_an_article_is_refused_and_the_view_stays_calm() {
    let root = workspace_root();
    std::fs::write(root.path().join("secret.md"), "do not show").unwrap();
    let mut host = rich_host(root.path());
    let (mut ws, hlc) = workspace();
    let paths = [
        "../../etc/passwd",
        "assets/../secret.md",
        "secret.md",
        "/etc/passwd",
    ];
    for (i, asset) in paths.into_iter().enumerate() {
        let slug = format!("odd-{i}");
        article_page(&mut ws, &hlc, &slug, asset);
        let html = rich_html(host.render_page_view(&ws, ID, &slug).expect("never throws"));
        assert!(html.contains(CALM), "{asset}: {html}");
        assert!(!html.contains("do not show"), "{asset}");
    }
    // A host that was never told where the workspace is behaves the same.
    let mut blind = host_with(rich_caps(), None, None);
    let html = rich_html(
        blind
            .render_page_view(&ws, ID, "odd-0")
            .expect("never throws"),
    );
    assert!(html.contains(CALM), "{html}");
}

// --- 9. prefs ----------------------------------------------------------------

#[test]
fn prefs_are_kept_on_the_device_and_the_next_render_uses_them() {
    let root = workspace_root();
    let store = tempfile::tempdir().unwrap();
    let mut host = host_with(rich_caps(), Some(root.path()), Some(store.path()));
    let (mut ws, hlc) = filed(&mut host);
    let html = rich_html(host.render_page_view(&ws, ID, SLUG).unwrap());
    assert!(html.contains(r#"data-theme="auto""#), "{html}");

    let ops = ws.log().len();
    let out = call(
        &mut host,
        &mut ws,
        &hlc,
        "prefs",
        json!({ "theme": "sepia" }),
    );
    assert!(out.run.errors.is_empty(), "{:?}", out.run.errors);
    assert_eq!(ws.log().len(), ops, "preferences never reach the op log");
    let html = rich_html(out.view);
    assert!(
        html.contains(r#"data-theme="sepia""#) && html.contains("theme-sepia"),
        "{html}"
    );

    // A new process on the same device reads the same value.
    let mut next = host_with(rich_caps(), Some(root.path()), Some(store.path()));
    let html = rich_html(next.render_page_view(&ws, ID, SLUG).unwrap());
    assert!(html.contains(r#"data-theme="sepia""#), "{html}");

    // An unknown theme is dropped and the stored one stays.
    call(
        &mut next,
        &mut ws,
        &hlc,
        "prefs",
        json!({ "theme": "neon" }),
    );
    let html = rich_html(next.render_page_view(&ws, ID, SLUG).unwrap());
    assert!(
        html.contains(r#"data-theme="sepia""#) && !html.contains("neon"),
        "{html}"
    );
}

// The fence is gone on purpose: transformers run against an empty read model, so a
// `reading` fence could never see a page. A text transformer is not declared.
#[test]
fn the_reader_declares_no_content_transformer() {
    let m = PluginManifest::parse(MANIFEST).unwrap();
    assert!(m.contributes.transformers.is_empty());
    assert!(!m.capabilities.contains(&Capability::ContentTransformerText));
}
