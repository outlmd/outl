//! Deep-link "add this block" commands.
//!
//! The proposal parsed from `outl://daily/…?append=…` waits in
//! `AppState::pending_link_append`; these three commands answer it by
//! nonce (status, confirm, cancel) and take no content from the webview.
outl_tauri_shared::link_append_commands!(crate::state::AppState);
