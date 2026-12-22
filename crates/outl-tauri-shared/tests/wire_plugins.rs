//! The plugin surface, pinned.
//!
//! These eight carried an `UNPINNED` row each in `wire_types.rs`, all
//! saying the same thing: *"needs a live PluginService to construct"*.
//! None of them did. Seven are plain `pub` structs with `pub` fields and
//! the eighth holds an `Option<PageView>`; the premise belonged to
//! `PluginRunDto`, a **ninth** type with a `pub(crate)` field — and that
//! one never crosses the wire, so it has no TypeScript mirror to pin in
//! the first place.
//!
//! That is root `CLAUDE.md` invariant 10's "exemptions that outlived
//! their premise", eight rows deep. Nobody re-checked the argument,
//! because writing a reason down reads the same as the reason being
//! true.

mod ts_parser;
mod wire_fixtures;
mod wire_pin;

use outl_plugins::{PageViewEntry, PageViewResult};
use outl_tauri_shared::commands::plugin::{
    PluginPageCommandReply, PluginRunReply, PluginSyncHooksReply,
};
use outl_tauri_shared::plugin_dto::{
    PluginCommandDto, PluginPageViewDto, ToolbarButtonDto, TransformResultDto, TransformerDto,
};

use wire_fixtures::page_view;
use wire_pin::assert_wire_shape;

#[test]
fn plugin_command_matches_its_interface() {
    let dto = PluginCommandDto {
        plugin_id: "app.outl.demo".into(),
        command_id: "demo.run".into(),
        title: "Run the demo".into(),
    };
    assert_wire_shape(&dto, "PluginCommand", &[]);
}

#[test]
fn plugin_toolbar_button_matches_its_interface() {
    let dto = ToolbarButtonDto {
        plugin_id: "app.outl.demo".into(),
        command_id: "demo.run".into(),
        icon: "✨".into(),
        title: Some("Run the demo".into()),
    };
    assert_wire_shape(&dto, "PluginToolbarButton", &[]);
}

#[test]
fn plugin_transformer_matches_its_interface() {
    let dto = TransformerDto {
        plugin_id: "app.outl.demo".into(),
        lang: "mermaid".into(),
        kind: "rich".into(),
    };
    assert_wire_shape(&dto, "PluginTransformer", &[]);
}

#[test]
fn plugin_transform_result_matches_its_interface() {
    let dto = TransformResultDto {
        kind: "rich".into(),
        content: "<svg/>".into(),
    };
    assert_wire_shape(&dto, "PluginTransformResult", &[]);
}

#[test]
fn plugin_run_reply_matches_its_interface() {
    let dto = PluginRunReply {
        applied: 2,
        notifications: vec!["done".into()],
        errors: Vec::new(),
        view: Some(page_view()),
        views: vec!["<p>hi</p>".into()],
    };
    assert_wire_shape(&dto, "PluginRunReply", &[]);
}

#[test]
fn plugin_sync_hooks_reply_matches_its_interface() {
    let dto = PluginSyncHooksReply {
        view: Some(page_view()),
        views: vec!["<p>hi</p>".into()],
        errors: vec!["projection refused".into()],
    };
    assert_wire_shape(&dto, "PluginSyncHooksReply", &[]);
}

#[test]
fn plugin_settings_field_matches_its_interface() {
    let dto = outl_plugins::SettingsField {
        key: "relay_url".into(),
        title: "Relay URL".into(),
        description: Some("Where the plugin posts".into()),
        kind: outl_plugins::FieldKind::String,
        secret: false,
        default: Some(serde_json::json!("https://example.test")),
        value: Some(serde_json::json!("https://relay.test")),
        is_set: false,
    };
    assert_wire_shape(&dto, "PluginSettingsField", &[]);
}

#[test]
fn registry_item_matches_its_interface() {
    let dto = outl_plugins::MarketplaceItem {
        id: "app.outl.demo".into(),
        name: "Demo".into(),
        description: "A demo plugin".into(),
        author: Some("avelino".into()),
        category: Some("utilities".into()),
        capabilities: vec!["ui-render".into()],
        permissions: vec!["workspace:read".into()],
        latest: Some("0.1.0".into()),
        installed: true,
        installed_version: Some("0.0.9".into()),
        update: Some("0.1.0".into()),
        enabled: true,
        compatible: true,
        incompatible_reason: None,
        paused: Some("Demo (app.outl.demo) is paused: it crashed twice.".into()),
    };
    assert_wire_shape(&dto, "RegistryItem", &[]);
}

#[test]
fn plugin_update_matches_its_interface() {
    let dto = outl_plugins::PluginUpdate {
        id: "app.outl.demo".into(),
        name: "Demo".into(),
        installed: "0.0.9".into(),
        latest: "0.1.0".into(),
        new_permissions: vec!["network:api.demo.test".into()],
    };
    assert_wire_shape(&dto, "PluginUpdate", &[]);
}

fn page_view_entry() -> PageViewEntry {
    PageViewEntry {
        plugin_id: "app.outl.demo".into(),
        page_type: "reading".into(),
        commands: vec!["demo.archive".into()],
    }
}

#[test]
fn plugin_page_view_matches_its_interface() {
    // A real view carries `html` or `content`, never both, so the shape is
    // pinned from a literal that sets every field the interface declares.
    let dto = PluginPageViewDto {
        plugin_id: "app.outl.demo".into(),
        page_type: "reading".into(),
        kind: "rich".into(),
        html: Some("<p>hi</p>".into()),
        content: Some("hi".into()),
        commands: vec!["demo.archive".into()],
    };
    assert_wire_shape(&dto, "PluginPageViewDto", &[]);
}

#[test]
fn a_page_view_carries_only_the_field_its_kind_uses() {
    let rich = PluginPageViewDto::new(
        page_view_entry(),
        PageViewResult::Rich {
            html: "<p>hi</p>".into(),
        },
    );
    let rich = serde_json::to_value(&rich).unwrap();
    assert_eq!(rich["kind"], "rich");
    assert_eq!(rich["html"], "<p>hi</p>");
    assert!(rich.get("content").is_none(), "None is omitted, not null");
    assert_eq!(rich["commands"], serde_json::json!(["demo.archive"]));

    let text = PluginPageViewDto::new(
        page_view_entry(),
        PageViewResult::Text {
            content: "hi".into(),
        },
    );
    let text = serde_json::to_value(&text).unwrap();
    assert_eq!(text["kind"], "text");
    assert_eq!(text["content"], "hi");
    assert!(text.get("html").is_none());
}

#[test]
fn plugin_page_command_reply_matches_its_interface() {
    let run = PluginRunReply {
        applied: 1,
        notifications: Vec::new(),
        errors: Vec::new(),
        view: Some(page_view()),
        views: Vec::new(),
    };
    let dto = PluginPageCommandReply {
        run,
        view: Some(PluginPageViewDto::new(
            page_view_entry(),
            PageViewResult::Text {
                content: "hi".into(),
            },
        )),
    };
    assert_wire_shape(&dto, "PluginPageCommandReply", &[]);
}

#[test]
fn a_reply_without_a_view_says_null() {
    // The interface types it `PluginPageViewDto | null`, so absent would
    // reach the client as `undefined` and miss its `=== null` branch.
    let dto = PluginPageCommandReply {
        run: PluginRunReply {
            applied: 0,
            notifications: Vec::new(),
            errors: Vec::new(),
            view: None,
            views: Vec::new(),
        },
        view: None,
    };
    assert!(serde_json::to_value(&dto).unwrap()["view"].is_null());
}
