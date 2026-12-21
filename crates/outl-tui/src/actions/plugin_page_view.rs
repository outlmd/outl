//! A plugin's view of the open page, and the read-later handoff.
//!
//! Both are things the plugin host does for the terminal outside a command
//! the user ran, so the state they need lives in one struct,
//! [`PluginViewState`], held by `App::plugin_view`.
//!
//! **Page views.** A plugin declares a view for a `type::` value; the host
//! renders the open page through it. The terminal draws only the `text`
//! kind (`Capability::PluginPageView` → `Partial` in the catalog): HTML
//! has no meaning in a terminal, so a rich-only view leaves the outline
//! alone and says so in one line.
//!
//! The view is rendered when a page is opened or reloaded and cached per
//! slug, because the frame renderer only has `&App` and must never run a
//! plugin. `g w` (`Action::TogglePluginPageView`) hides and shows it.
//!
//! **Read-later.** The launch drain asks the host whether any plugin
//! handles `capture:read-later`. If so, the fetch (`read_later::prepare`,
//! blocking, up to a minute) runs on a worker thread and the result comes
//! back over a channel the event loop polls, so launch is never blocked.
//! The plugin hook then runs on the main thread, the only one that may
//! touch the workspace and the plugin host.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, TryRecvError};

use outl_plugins::{PageViewResult, ReadLaterEvent};
use outl_shortcuts::{capability_support, Capability};

use crate::state::{App, Mode, ToastKind};

/// The one-line note a rich-only view leaves on the outline's title.
pub(crate) const RICH_ONLY_NOTE: &str = "rich view, open in desktop/mobile";

/// What the host rendered for one page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PageView {
    /// Plain text/markdown: the part a terminal can draw.
    Text(String),
    /// HTML only. Nothing to draw here.
    RichOnly,
}

/// A prepared fetch coming back from the worker thread.
pub(crate) struct Prepared {
    /// The capture's ULID, which names its inbox file.
    pub(crate) capture_id: String,
    pub(crate) event: ReadLaterEvent,
}

/// State behind `App::plugin_view`.
#[derive(Default)]
pub(crate) struct PluginViewState {
    /// Rendered view per page slug. Absent: no plugin renders this page.
    views: HashMap<String, PageView>,
    /// Slugs whose view the user toggled off.
    hidden: HashSet<String>,
    /// Fetch results from the read-later worker, while it runs.
    pub(crate) read_later: Option<Receiver<Prepared>>,
}

impl PluginViewState {
    /// The text to draw above `slug`'s outline, or `None` when there is
    /// no text view or the user hid it.
    pub(crate) fn visible_text(&self, slug: &str) -> Option<&str> {
        match self.views.get(slug) {
            Some(PageView::Text(text)) if !self.hidden.contains(slug) => Some(text),
            _ => None,
        }
    }

    /// Whether `slug` has a view only a GUI client can draw.
    pub(crate) fn is_rich_only(&self, slug: &str) -> bool {
        matches!(self.views.get(slug), Some(PageView::RichOnly))
    }

    fn set(&mut self, slug: &str, view: Option<PageView>) {
        match view {
            Some(v) => {
                self.views.insert(slug.to_string(), v);
            }
            None => {
                self.views.remove(slug);
            }
        }
    }
}

impl App {
    /// Render the open page through the plugin registered for its
    /// `type::`, and cache the answer under its slug.
    ///
    /// Called from `load_current_no_autorun`, the sink of every reload, so
    /// the cache is as fresh as the outline. Cheap when it has nothing to
    /// do: no host or no declared view returns before the workspace is
    /// projected, and a page with another `type::` never reaches the
    /// engine.
    pub(crate) fn refresh_plugin_page_view(&mut self) {
        let slug = self.current_slug();
        let Some(mut host) = self.plugin_host.take() else {
            self.plugin_view.set(&slug, None);
            return;
        };
        let page_type = self
            .page
            .properties
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("type"))
            .map(|(_, v)| v.trim().to_lowercase());
        let entry =
            page_type.and_then(|t| host.page_views().into_iter().find(|e| e.page_type == t));
        let view = match entry {
            None => None,
            Some(entry) => match host.render_page_view(&self.workspace, &entry.plugin_id, &slug) {
                Ok(Some(PageViewResult::Text { content })) => Some(PageView::Text(content)),
                Ok(Some(PageViewResult::Rich { .. })) => Some(PageView::RichOnly),
                Ok(None) => None,
                Err(e) => {
                    tracing::warn!("page view for `{slug}` failed: {e}");
                    None
                }
            },
        };
        self.plugin_host = Some(host);
        self.plugin_view.set(&slug, view);
    }

    /// `g w`: show or hide the plugin's view of the open page.
    ///
    /// A page no plugin renders, or one whose view is rich-only, says so
    /// instead of doing nothing: a chord that resolves and stays silent
    /// reads as a broken one.
    pub(crate) fn toggle_plugin_page_view(&mut self) {
        let slug = self.current_slug();
        if self.plugin_view.is_rich_only(&slug) {
            self.status = capability_support(Capability::PluginPageView)
                .tui
                .nudge()
                .unwrap_or(RICH_ONLY_NOTE)
                .to_string();
            return;
        }
        if !self.plugin_view.views.contains_key(&slug) {
            self.status = "no plugin view for this page".to_string();
            return;
        }
        if !self.plugin_view.hidden.remove(&slug) {
            self.plugin_view.hidden.insert(slug);
            self.status = "plugin view hidden (g w to show)".to_string();
        } else {
            self.status = "plugin view shown (g w to hide)".to_string();
        }
    }

    /// Take the read-later fetches that finished since the last tick and
    /// hand each to the plugin hook.
    ///
    /// Never while an Insert is open: landing a capture reloads the view
    /// from disk, which would replace the buffer the user is typing in
    /// (the same deferral `run_plugin_op_hooks` makes). The results wait
    /// in the channel.
    pub(crate) fn poll_read_later(&mut self) {
        if matches!(self.mode, Mode::Insert { .. }) {
            return;
        }
        while let Some(rx) = &self.plugin_view.read_later {
            match rx.try_recv() {
                Ok(done) => self.finish_read_later(done),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    // A capture whose fetch never reported stays in the
                    // inbox, so the next launch asks again.
                    self.plugin_view.read_later = None;
                }
            }
        }
    }

    fn finish_read_later(&mut self, done: Prepared) {
        let Some(mut host) = self.plugin_host.take() else {
            return;
        };
        let result = host.dispatch_read_later(&mut self.workspace, &self.hlc, &done.event);
        self.plugin_host = Some(host);
        let verdict = match result {
            Ok(outl_plugins::ReadLaterVerdict::Handled) => {
                outl_actions::capture::ReadLaterVerdict::Handled
            }
            Ok(outl_plugins::ReadLaterVerdict::Fallback) => {
                outl_actions::capture::ReadLaterVerdict::Fallback
            }
            Err(e) => {
                // The file stays; the next launch retries.
                self.toast(ToastKind::Warning, format!("read-later failed: {e}"));
                return;
            }
        };
        let handled = verdict == outl_actions::capture::ReadLaterVerdict::Handled;
        self.drain_one_capture(&done.capture_id, verdict);
        if handled {
            // The plugin may have touched any page.
            self.reproject_after_plugin(None);
            self.toast(ToastKind::Info, "saved a read-later link");
        }
    }
}

#[cfg(test)]
mod tests;
