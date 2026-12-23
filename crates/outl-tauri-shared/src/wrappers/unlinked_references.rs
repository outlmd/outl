//! The unlinked references commands. Their own macro because `catalog.rs`
//! sits at its size ceiling; `tests/command_parity.rs` scans every
//! `src/wrappers/*.rs`, so a client dropping this module fails the build.

/// `page_unlinked_references` and `link_unlinked_reference`.
#[macro_export]
macro_rules! unlinked_references_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// The blocks that name a page in plain text. Asked only when
            /// the user opens that list.
            async fn page_unlinked_references(slug: String)
                -> ::std::result::Result<
                    $crate::commands::unlinked_references::PageUnlinkedReferences,
                    String,
                >
                => $crate::commands::unlinked_references::page_unlinked_references;

            /// Turn one plain-text mention into a `[[link]]` and return
            /// the view of the page that holds it.
            fn link_unlinked_reference(
                target_slug: String,
                source_slug: String,
                block_id: String,
            )
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::unlinked_references::link_unlinked_reference;
        }
    };
}
