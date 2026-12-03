//! WebView2 browser accelerators, off in a release build.

/// Turns off WebView2's browser accelerators (`F5`, `Ctrl+R`, `Ctrl+P`,
/// `F12`, `Alt+←`, …), which otherwise reload the webview from inside a
/// textarea and lose the draft. Tauri has no config for it, so this goes
/// through `with_webview`. `src/lib/browser-guard.ts` is the half that
/// covers every platform; this one stops the keys before the page sees them.
///
/// Release only: a dev build keeps `F12` and `Ctrl+Shift+I` for the
/// inspector. A failure is logged and never fatal: the window works without it
/// and the JS guard still runs.
pub(super) fn disable(window: &tauri::WebviewWindow) {
    if cfg!(debug_assertions) {
        return;
    }
    let queued = window.with_webview(|webview| {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
        use windows_core::Interface;
        // SAFETY: COM calls on the controller Tauri hands this closure, on
        // the thread it runs the closure on (the webview's own).
        let applied = unsafe {
            webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.Settings())
                .and_then(|settings| settings.cast::<ICoreWebView2Settings3>())
                .and_then(|settings| settings.SetAreBrowserAcceleratorKeysEnabled(false))
        };
        if let Err(err) = applied {
            log::warn!("could not disable WebView2 browser accelerators: {err}");
        }
    });
    if let Err(err) = queued {
        log::warn!("could not reach the webview to disable browser accelerators: {err}");
    }
}
