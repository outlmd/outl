//! RFC 0683: the backlinks direction is workspace state. `config.toml` is
//! only the default for a workspace that never set one.

use outl_actions::view_prefs;
use outl_config::BacklinksOrder;
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;

use crate::actions::block::test_support::open_slugs;

fn app() -> (crate::state::App, tempfile::TempDir) {
    open_slugs(
        &[("target", "- body\n"), ("a", "- cites [[target]]\n")],
        "target",
    )
}

#[test]
fn tui_order_comes_from_the_workspace_and_ctrl_o_writes_it() {
    let (mut app, _d) = app();

    // Unset: the config default decides.
    app.backlinks_order_default = BacklinksOrder::Oldest;
    app.apply_workspace_backlinks_order();
    assert!(!app.backlinks_newest_first);
    assert_eq!(view_prefs::backlinks_order(&app.workspace), None);

    // Ctrl+O flips and lands in the workspace, not in config.toml.
    let before = app.workspace.log().len();
    app.toggle_backlinks_order();
    assert!(app.backlinks_newest_first);
    assert_eq!(app.workspace.log().len(), before + 1);
    assert_eq!(
        view_prefs::backlinks_order(&app.workspace),
        Some(BacklinksOrder::Newest)
    );
    assert_eq!(app.status, "backlinks: newest first");

    // Once the workspace has a value, the default no longer matters.
    app.backlinks_order_default = BacklinksOrder::Oldest;
    app.apply_workspace_backlinks_order();
    assert!(app.backlinks_newest_first);
}

#[test]
fn tui_picks_up_a_peer_order_after_reload() {
    let (mut app, _d) = app();
    app.apply_workspace_backlinks_order();
    assert!(app.backlinks_newest_first);

    // A peer's op arrives in the workspace the reload publishes.
    let mut peer = outl_core::workspace::Workspace::open_in_memory(ActorId::new()).unwrap();
    let peer_hlc = HlcGenerator::new(ActorId::new());
    view_prefs::set_backlinks_order(&mut peer, &peer_hlc, BacklinksOrder::Oldest).unwrap();
    let op = peer.log().iter().next().cloned().expect("peer op");
    app.workspace.apply(op).unwrap();

    app.apply_workspace_backlinks_order();
    assert!(!app.backlinks_newest_first);
}
