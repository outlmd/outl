//! Tests for the overlay key router.
//!
//! Split out of `overlay.rs` to keep that file under the size ratchet
//! (`scripts/check-file-size.sh`); the module layout follows
//! `view/outline.rs` + `view/outline/tests.rs`.
//!
//! Both modules press keys through the real router rather than calling
//! `App` methods: an overlay's whole point is its key stream, so a test
//! that skips the routing proves the actions work while the chord that
//! reaches them is misspelled.

/// The open overlay's query, read through `query_buffer_mut`: the one
/// list of which overlays carry a query, so a new one needs no third
/// list here.
#[cfg(test)]
fn query_of(app: &mut crate::state::App) -> String {
    let overlay = app.overlay.as_mut().expect("an overlay is open");
    let name = format!("{overlay:?}");
    crate::input::query_buffer_mut(overlay)
        .unwrap_or_else(|| panic!("expected a query overlay, got {name}"))
        .as_string()
}

#[cfg(test)]
mod properties_overlay_tests {
    //! The `g p` overlay driven through the real key router.
    //!
    //! These press keys rather than calling `App` methods directly:
    //! the overlay's whole point is the key stream (`o`, `Tab`, `dd`,
    //! `p`), and a test that skips the router proves the actions work
    //! while the chord that reaches them is misspelled.

    use crate::input::overlay::handle_overlay_key;
    use crate::state::{App, Overlay, PropertyField, PropertyScope};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use outl_core::{ActorId, Workspace};
    use tempfile::TempDir;

    fn fresh_app() -> (App, TempDir) {
        let dir = TempDir::new().unwrap();
        let actor = ActorId::new();
        let ws = Workspace::open_in_memory(actor).unwrap();
        let mut app = App::new_for_tests(
            dir.path().to_path_buf(),
            ws,
            actor,
            crate::theme::default_theme(),
            false,
        )
        .unwrap();
        app.page.blocks.clear();
        app.page.blocks.push(outl_md::parse::OutlineNode {
            text: "ship it".to_string(),
            children: vec![],
            properties: vec![],
        });
        app.flat_len = 1;
        app.selected = 0;
        (app, dir)
    }

    fn press(app: &mut App, code: KeyCode) {
        handle_overlay_key(app, KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
    }

    fn type_str(app: &mut App, text: &str) {
        for c in text.chars() {
            press(app, KeyCode::Char(c));
        }
    }

    fn state(app: &App) -> &crate::state::PropertiesState {
        match &app.overlay {
            Some(Overlay::Properties(p)) => p,
            other => panic!("expected the properties overlay, got {other:?}"),
        }
    }

    #[test]
    fn o_then_a_key_and_a_value_writes_the_property() {
        // The whole point of the issue: creating the *first* property
        // on a block, without knowing `:prop`.
        let (mut app, _dir) = fresh_app();
        app.open_properties();

        press(&mut app, KeyCode::Char('o'));
        type_str(&mut app, "status");
        press(&mut app, KeyCode::Enter);
        type_str(&mut app, "shipped");
        press(&mut app, KeyCode::Enter);

        assert_eq!(
            app.property_on_current_block("status").as_deref(),
            Some("shipped")
        );
        assert_eq!(state(&app).rows, vec![("status".into(), "shipped".into())]);
    }

    #[test]
    fn tab_completes_the_key_from_what_the_workspace_already_uses() {
        // Keys repeat in a real graph; retyping `related` is the
        // friction this overlay exists to remove.
        let (mut app, _dir) = fresh_app();
        app.open_properties();
        press(&mut app, KeyCode::Char('o'));
        // Seed the catalogue by hand — a fresh in-memory workspace has
        // no properties yet, and the ranking itself is `known_keys`'
        // own tested contract.
        if let Some(Overlay::Properties(ref mut p)) = app.overlay {
            p.known_keys = vec!["related".into(), "remind".into()];
            if let Some(edit) = p.editing.as_mut() {
                edit.key_matches = p.known_keys.clone();
            }
        }

        press(&mut app, KeyCode::Tab);
        assert_eq!(state(&app).editing.as_ref().unwrap().key, "related");

        // Tab again cycles rather than sticking on the first match.
        press(&mut app, KeyCode::Tab);
        assert_eq!(state(&app).editing.as_ref().unwrap().key, "remind");
    }

    #[test]
    fn enter_on_a_row_edits_the_value_and_leaves_the_key_alone() {
        let (mut app, _dir) = fresh_app();
        app.set_property_on_current_block("status", "draft");
        app.open_properties();

        press(&mut app, KeyCode::Enter);
        assert_eq!(
            state(&app).editing.as_ref().unwrap().field,
            PropertyField::Value,
            "editing an existing row must land in the value, not the key"
        );
        for _ in 0..5 {
            press(&mut app, KeyCode::Backspace);
        }
        type_str(&mut app, "shipped");
        press(&mut app, KeyCode::Enter);

        assert_eq!(
            app.property_on_current_block("status").as_deref(),
            Some("shipped")
        );
        assert_eq!(
            app.page.blocks[0].properties.len(),
            1,
            "the edit must replace the pair, not append a second one"
        );
    }

    #[test]
    fn dd_deletes_the_highlighted_property_and_a_single_d_does_not() {
        // Same "arm, then fire" contract the outline's `d d` has: one
        // stray `d` must never destroy a property.
        let (mut app, _dir) = fresh_app();
        app.set_property_on_current_block("status", "draft");
        app.open_properties();

        press(&mut app, KeyCode::Char('d'));
        assert_eq!(
            app.property_on_current_block("status").as_deref(),
            Some("draft"),
            "one `d` only arms the chord"
        );

        press(&mut app, KeyCode::Char('d'));
        assert_eq!(app.property_on_current_block("status"), None);
        assert!(state(&app).rows.is_empty());
    }

    #[test]
    fn moving_the_cursor_disarms_a_pending_delete() {
        // `d` then `j` then `d` must not delete: the second `d` is the
        // first half of a new chord, aimed at a different row.
        let (mut app, _dir) = fresh_app();
        app.set_property_on_current_block("status", "draft");
        app.set_property_on_current_block("icon", "🚀");
        app.open_properties();

        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('d'));

        assert_eq!(app.page.blocks[0].properties.len(), 2, "nothing deleted");
    }

    #[test]
    fn p_switches_to_the_pages_properties_and_writes_there() {
        // `:prop-page` was the only door to these, and it needs you to
        // know the key already.
        let (mut app, _dir) = fresh_app();
        app.open_properties();
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(state(&app).scope, PropertyScope::Page);

        press(&mut app, KeyCode::Char('o'));
        type_str(&mut app, "icon");
        press(&mut app, KeyCode::Enter);
        type_str(&mut app, "🚀");
        press(&mut app, KeyCode::Enter);

        assert!(
            app.page
                .properties
                .iter()
                .any(|(k, v)| k == "icon" && v == "🚀"),
            "expected the page property, got {:?}",
            app.page.properties
        );
        assert!(
            app.page.blocks[0].properties.is_empty(),
            "the block must not have been touched"
        );
    }

    #[test]
    fn a_structural_page_key_is_refused_not_written() {
        // `page-slug` / `page-kind` are the page's identity. Writing
        // one as a property renames the page out from under every ref
        // pointing at it.
        let (mut app, _dir) = fresh_app();
        app.open_properties();
        press(&mut app, KeyCode::Char('p'));
        press(&mut app, KeyCode::Char('o'));
        type_str(&mut app, "page-slug");
        press(&mut app, KeyCode::Enter);

        let s = state(&app);
        assert_eq!(
            s.editing.as_ref().unwrap().field,
            PropertyField::Key,
            "the refusal must keep the caret in the key field"
        );
        assert!(
            s.message
                .as_deref()
                .unwrap_or("")
                .contains("defines the page"),
            "a silent refusal reads as a broken Enter"
        );
        assert!(app.page.properties.iter().all(|(k, _)| k != "page-slug"));
    }

    #[test]
    fn a_key_with_no_value_typed_yet_is_refused_rather_than_written_empty() {
        // An empty value is the *delete* path in both writers, so
        // committing a blank key would be a no-op that looks like a
        // successful add.
        let (mut app, _dir) = fresh_app();
        app.open_properties();
        press(&mut app, KeyCode::Char('o'));
        press(&mut app, KeyCode::Enter);

        assert_eq!(
            state(&app).editing.as_ref().unwrap().field,
            PropertyField::Key
        );
        assert!(state(&app)
            .message
            .as_deref()
            .unwrap_or("")
            .contains("cannot be empty"));
    }

    #[test]
    fn two_open_brackets_in_the_value_fire_the_page_picker() {
        // 87% of property values in a real graph are a `[[page]]` or a
        // `#tag`. If the trigger doesn't reach the value field, the
        // overlay is a worse `:prop`.
        let (mut app, _dir) = fresh_app();
        let parsed = outl_md::parse::parse("title:: Avelino\n\n- hi\n");
        app.index
            .patch_page(std::path::Path::new("pages/avelino.md"), &parsed);
        app.open_properties();

        press(&mut app, KeyCode::Char('o'));
        type_str(&mut app, "related");
        press(&mut app, KeyCode::Enter);
        type_str(&mut app, "[[Ave");

        let ac = app
            .autocomplete
            .as_ref()
            .expect("`[[` must open the same popup Insert mode uses");
        assert_eq!(ac.kind, crate::state::AutocompleteKind::PageRef);
        assert!(ac.candidates.iter().any(|c| c == "Avelino"));

        // Tab accepts it into the value, closing the brackets.
        press(&mut app, KeyCode::Tab);
        assert!(app.autocomplete.is_none());
        assert_eq!(
            state(&app).editing.as_ref().unwrap().value,
            "[[Avelino]]",
            "accepting must complete the ref, not append beside it"
        );
    }

    #[test]
    fn closing_the_overlay_takes_the_autocomplete_popup_with_it() {
        // The popup renders from `App::autocomplete`, independent of
        // the overlay. Leaving it set paints a dangling box over the
        // outline with no keystream to close it.
        let (mut app, _dir) = fresh_app();
        let parsed = outl_md::parse::parse("title:: Avelino\n\n- hi\n");
        app.index
            .patch_page(std::path::Path::new("pages/avelino.md"), &parsed);
        app.open_properties();
        press(&mut app, KeyCode::Char('o'));
        type_str(&mut app, "related");
        press(&mut app, KeyCode::Enter);
        type_str(&mut app, "[[Ave");
        assert!(app.autocomplete.is_some());

        // Esc closes the popup, Esc closes the edit, Esc closes the
        // overlay — one level per press, like every modal here.
        press(&mut app, KeyCode::Esc);
        assert!(app.autocomplete.is_none());
        press(&mut app, KeyCode::Esc);
        assert!(state(&app).editing.is_none());
        press(&mut app, KeyCode::Esc);
        assert!(app.overlay.is_none());
        assert!(app.autocomplete.is_none());
    }
}

#[cfg(test)]
mod modifier_guard_tests {
    //! A `Ctrl`-chord must not be typed into an overlay's query.
    //!
    //! crossterm reports `Ctrl+W` as `Char('w')` plus CONTROL, so an
    //! arm matching `Char(c)` and pushing it turns the readline set
    //! into literal letters in the search box (issue #429).
    //!
    //! These press keys through the real router rather than poking the
    //! query string: the bug *is* the routing, so a test that skips it
    //! proves nothing.

    use super::query_of;
    use crate::actions::page_test_support::fresh_app;
    use crate::input::overlay::handle_overlay_key;
    use crate::state::App;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn chord(app: &mut App, c: char, mods: KeyModifiers) {
        handle_overlay_key(app, KeyEvent::new(KeyCode::Char(c), mods)).unwrap();
    }

    #[test]
    fn ctrl_w_is_not_typed_into_the_quick_switcher() {
        let (mut app, _d) = fresh_app();
        app.open_quick_switch();
        chord(&mut app, 'w', KeyModifiers::CONTROL);
        assert_eq!(
            query_of(&mut app),
            "",
            "Ctrl+W landed in the query; the readline set is being read as text"
        );
    }

    #[test]
    fn ctrl_w_is_not_typed_into_the_search_box() {
        let (mut app, _d) = fresh_app();
        app.open_search();
        chord(&mut app, 'w', KeyModifiers::CONTROL);
        assert_eq!(query_of(&mut app), "");
    }

    #[test]
    fn ctrl_u_is_not_typed_into_the_command_palette() {
        let (mut app, _d) = fresh_app();
        app.open_command();
        chord(&mut app, 'u', KeyModifiers::CONTROL);
        assert_eq!(query_of(&mut app), "");
    }

    #[test]
    fn ctrl_a_is_not_typed_into_the_slash_menu() {
        let (mut app, _d) = fresh_app();
        app.open_slash();
        chord(&mut app, 'a', KeyModifiers::CONTROL);
        assert_eq!(query_of(&mut app), "");
    }

    #[test]
    fn plain_and_shifted_characters_still_reach_the_query() {
        let (mut app, _d) = fresh_app();
        app.open_quick_switch();
        chord(&mut app, 'o', KeyModifiers::NONE);
        chord(&mut app, 'K', KeyModifiers::SHIFT);
        assert_eq!(
            query_of(&mut app),
            "oK",
            "the guard must not swallow ordinary typing"
        );
    }
}

#[cfg(test)]
mod query_editing_tests {
    //! Every query field edits like a line, through the real router.
    //!
    //! One loop over all six overlays, because "five handlers each
    //! with their own copy of the editing arms" is what left them
    //! append-only.

    use super::query_of;
    use crate::actions::page_test_support::fresh_app;
    use crate::input::overlay::handle_overlay_key;
    use crate::state::{App, Overlay, SearchHit, SwitchCandidate, SwitchKind};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(app: &mut App, code: KeyCode, mods: KeyModifiers) {
        handle_overlay_key(app, KeyEvent::new(code, mods)).unwrap();
    }

    fn press(app: &mut App, code: KeyCode) {
        key(app, code, KeyModifiers::NONE);
    }

    fn ctrl(app: &mut App, c: char) {
        key(app, KeyCode::Char(c), KeyModifiers::CONTROL);
    }

    fn type_str(app: &mut App, text: &str) {
        text.chars().for_each(|c| press(app, KeyCode::Char(c)));
    }

    type Opener = (&'static str, fn(&mut App));

    /// The six query overlays, by name and opener.
    fn openers() -> [Opener; 6] {
        [
            ("quick switch", App::open_quick_switch),
            ("search", App::open_search),
            ("command", App::open_command),
            ("slash", App::open_slash),
            ("templates", App::open_template_picker),
            ("find", App::open_find),
        ]
    }

    #[test]
    fn a_char_typed_after_left_lands_before_the_last_one() {
        for (name, open) in openers() {
            let (mut app, _d) = fresh_app();
            open(&mut app);
            type_str(&mut app, "abc");
            press(&mut app, KeyCode::Left);
            type_str(&mut app, "X");
            assert_eq!(query_of(&mut app), "abXc", "{name}");
        }
    }

    #[test]
    fn ctrl_w_deletes_the_word_before_the_caret() {
        for (name, open) in openers() {
            let (mut app, _d) = fresh_app();
            open(&mut app);
            type_str(&mut app, "foo bar");
            ctrl(&mut app, 'w');
            assert_eq!(query_of(&mut app), "foo ", "{name}");
        }
    }

    #[test]
    fn ctrl_u_kills_to_the_start_and_home_end_bracket_the_rest() {
        for (name, open) in openers() {
            let (mut app, _d) = fresh_app();
            open(&mut app);
            type_str(&mut app, "foo bar");
            (0..3).for_each(|_| press(&mut app, KeyCode::Left));
            ctrl(&mut app, 'u');
            assert_eq!(query_of(&mut app), "bar", "{name}: Ctrl+U");
            press(&mut app, KeyCode::End);
            type_str(&mut app, "Y");
            press(&mut app, KeyCode::Home);
            type_str(&mut app, "X");
            assert_eq!(query_of(&mut app), "XbarY", "{name}: Home / End");
        }
    }

    #[test]
    fn the_quick_switcher_widens_again_after_ctrl_w() {
        let (mut app, _d) = fresh_app();
        let page = |label: &str| SwitchCandidate {
            label: label.into(),
            key: label.into(),
            aliases: Vec::new(),
            kind: SwitchKind::Page,
            score: 0,
        };
        app.open_quick_switch();
        if let Some(Overlay::QuickSwitch(ref mut qs)) = app.overlay {
            qs.all_candidates = vec![page("foo"), page("food"), page("bar")];
        }
        type_str(&mut app, "food");
        let shown = |app: &App| match &app.overlay {
            Some(Overlay::QuickSwitch(qs)) => qs.candidates.len(),
            _ => unreachable!(),
        };
        assert_eq!(shown(&app), 1);
        ctrl(&mut app, 'w');
        assert_eq!(shown(&app), 3, "an edit must re-filter, not only typing");
    }

    #[test]
    fn moving_the_caret_does_not_re_run_the_search() {
        // `refresh_search` scores the whole block index; a caret move
        // must not pay for it. A planted hit survives a move and is
        // dropped by a real edit, which proves the test can tell.
        let (mut app, _d) = fresh_app();
        app.open_search();
        type_str(&mut app, "abc");
        let hits = |app: &App| match &app.overlay {
            Some(Overlay::Search(s)) => s.hits.len(),
            _ => unreachable!(),
        };
        if let Some(Overlay::Search(ref mut s)) = app.overlay {
            s.hits.push(SearchHit {
                page_label: "p".into(),
                page_icon: None,
                md_path: "pages/p.md".into(),
                snippet: "abc".into(),
                block_path: vec![0],
                score: 1,
            });
        }
        for code in [KeyCode::Left, KeyCode::Home, KeyCode::End] {
            press(&mut app, code);
        }
        press(&mut app, KeyCode::Delete); // at the end: nothing to delete
        assert_eq!(hits(&app), 1, "a move re-ran the search");
        type_str(&mut app, "d");
        assert_eq!(hits(&app), 0, "an edit must re-run it");
    }

    #[test]
    fn a_paste_with_a_query_open_fills_the_query_not_the_page() {
        let (mut app, _d) = fresh_app();
        let page_before = format!("{:?}", app.page.blocks);
        let log_before = app.workspace.log().len();
        app.open_search();
        type_str(&mut app, "x");
        press(&mut app, KeyCode::Home);
        app.paste_external("hello\nworld ".into());
        assert_eq!(
            query_of(&mut app),
            "hello world x",
            "at the caret, as one line"
        );
        assert_eq!(format!("{:?}", app.page.blocks), page_before);
        assert_eq!(app.workspace.log().len(), log_before, "no op was written");
    }

    #[test]
    fn a_pasted_carriage_return_is_a_line_break_too() {
        // Terminals send pasted newlines as CR; a CR left in the query
        // matches nothing and shows in the field.
        for (name, open) in openers() {
            let (mut app, _d) = fresh_app();
            open(&mut app);
            app.paste_external("foo\rbar\r\nbaz\r".into());
            assert_eq!(query_of(&mut app), "foo bar baz", "{name}");
        }
    }
}
