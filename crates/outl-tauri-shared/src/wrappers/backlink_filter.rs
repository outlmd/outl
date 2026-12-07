//! The backlinks filter commands. Their own macro because `catalog.rs`
//! sits at its size ceiling (the reason `graph.rs` and `trash.rs` exist);
//! `tests/command_parity.rs` scans every `src/wrappers/*.rs`, so a client
//! dropping this module fails the build.
//!
//! **Both** GUI clients register it. The filter is synced, and the phone
//! shows it and removes a clause but cannot add one;
//! `Capability::BacklinkFilter` records mobile as `Partial`, because
//! registering a command is not shipping a feature (see [`super`]).

/// `set_backlinks_filter` and `backlink_facets`.
#[macro_export]
macro_rules! backlink_filter_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Merge an edit of a page's synced backlinks filter (`base` is
            /// what the client was looking at, `filter` what it made of it)
            /// and return the re-filtered backlinks.
            async fn set_backlinks_filter(
                slug: String,
                base: ::outl_actions::BacklinkFilter,
                filter: ::outl_actions::BacklinkFilter,
            )
                -> ::std::result::Result<$crate::state::BacklinksReply, String>
                => $crate::commands::backlink_filter::set_backlinks_filter;

            /// Candidate pages (with counts) for the backlinks filter
            /// popover.
            async fn backlink_facets(slug: String)
                -> ::std::result::Result<::std::vec::Vec<::outl_actions::BacklinkFacet>, String>
                => $crate::commands::backlink_filter::backlink_facets;
        }
    };
}
