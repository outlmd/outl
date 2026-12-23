//! `outl://` deep links: the cold-start buffer and the warm dispatch.

use parking_lot::Mutex;
use tauri::{Emitter, Manager};

use crate::state::AppState;

/// A deep link that arrived during cold start, before the frontend
/// mounted its `deep-link://navigate` listener. The frontend drains it
/// once on boot via [`take_pending_deep_link`] (issue #98). Mirrors the
/// desktop buffer; only the cold-start launch URL populates it.
pub struct PendingDeepLink(pub Mutex<Option<serde_json::Value>>);

/// Frontend command: take (and clear) the deep link buffered during cold
/// start. Returns `null` when the app launched normally.
#[tauri::command]
pub fn take_pending_deep_link(
    pending: tauri::State<'_, PendingDeepLink>,
) -> Option<serde_json::Value> {
    pending.0.lock().take()
}

/// Warm path: an `outl://` URL opened while the app is running. Emit the
/// navigate event (the frontend listener is up) and focus the window.
///
/// The parse is `outl_actions::deep_link_payload`, shared with
/// `outl-desktop`; an `?append=` link parks its proposal in
/// `AppState::pending_link_append` and the payload carries only its nonce.
pub fn dispatch_deep_link(app: &tauri::AppHandle, raw: &str) {
    let state = app.state::<AppState>();
    let Some(payload) = outl_actions::deep_link_payload(raw, &state.pending_link_append) else {
        return;
    };
    if let Err(err) = app.emit("deep-link://navigate", payload) {
        tracing::warn!("deep link: failed to emit navigate event: {err}");
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_focus();
    }
}
