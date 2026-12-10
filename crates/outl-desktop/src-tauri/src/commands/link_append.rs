//! Deep-link "add this block" (`outl://daily/…?append=…`).
//!
//! The proposal is parked in `AppState::pending_link_append` when the URL
//! arrives; these three commands take only its nonce, so the webview can
//! ask, confirm or cancel but never supply the markdown that gets written.
outl_tauri_shared::link_append_commands!(crate::state::AppState);
