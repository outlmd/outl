//! The page graph command. Its own macro because `catalog.rs` sits at
//! its size ceiling — the reason `wrappers/trash.rs` exists, and
//! `tests/command_parity.rs` scans every `src/wrappers/*.rs`, so a
//! client dropping this module fails the build.
//!
//! **Both** GUI clients register it. Only the desktop draws a graph
//! today; mobile registers the command so a future sheet needs no
//! backend change, and `Action::OpenGraphView` / `Action::OpenLocalGraph`
//! record mobile as `Missing`, because registering a command is not
//! shipping a feature (see [`super`]).

/// `graph_snapshot`: every page and every link, or the local graph.
#[macro_export]
macro_rules! graph_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// The page graph, or the pages within `depth` hops of
            /// `focus`, journals left out when `journals` is `false`.
            /// Read-only; off the IPC thread.
            async fn graph_snapshot(
                focus: ::std::option::Option<String>,
                depth: ::std::option::Option<u8>,
                journals: ::std::option::Option<bool>,
            )
                -> ::std::result::Result<::outl_actions::PageGraph, String>
                => $crate::commands::graph::graph_snapshot;
        }
    };
}
