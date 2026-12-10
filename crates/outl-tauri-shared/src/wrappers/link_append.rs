//! The deep-link "add this block" commands. Its own macro because
//! `catalog.rs` sits at its size ceiling. **Both** GUI clients register
//! it, and `tests/command_parity.rs` fails the build if one does not.
//!
//! None of the three takes content: the proposal is parked in the host's
//! `PendingLinkAppend` and the webview holds only its nonce.

/// `deep_link_append_status` / `_confirm` / `_cancel`: ask, yes, no.
#[macro_export]
macro_rules! link_append_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// What to do with a deep link that proposed a block: ask the
            /// user, navigate to what it already wrote, or say it was
            /// deleted. Writes nothing.
            fn deep_link_append_status(nonce: String)
                -> ::std::result::Result<$crate::commands::link_append::LinkAppendStatus, String>
                => $crate::commands::link_append::deep_link_append_status;

            /// The user said yes: write the proposed block.
            fn deep_link_append_confirm(nonce: String)
                -> ::std::result::Result<$crate::commands::link_append::LinkAppendLanded, String>
                => $crate::commands::link_append::deep_link_append_confirm;

            /// The user said no: drop the proposal, write nothing.
            fn deep_link_append_cancel(nonce: String)
                -> ::std::result::Result<(), String>
                => $crate::commands::link_append::deep_link_append_cancel;
        }
    };
}
