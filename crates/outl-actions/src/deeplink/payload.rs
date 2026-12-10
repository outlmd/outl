//! The `{kind, …}` event payload both GUI clients emit for a deep link.
//!
//! It used to be written twice, once per client's `lib.rs`, from the same
//! `match` on [`DeepLinkTarget`]. One owner now, so a variant added to the
//! parser cannot be mapped on one client and forgotten on the other.
//!
//! **The payload never carries the proposed markdown.** A `daily-append`
//! link is parked in a [`PendingLinkAppend`] and only its nonce crosses to
//! the webview, which is how "the webview cannot write what it likes" is
//! kept true (see `link_append::pending`).

use super::{parse_deep_link, DeepLinkTarget};
use crate::link_append::PendingLinkAppend;

/// Parse `raw` and map it to the payload the frontend's
/// `deep-link://navigate` listener understands.
///
/// A malformed URL is logged at `warn` and returns `None`: never a crash,
/// never a stray page (issue #98). Parsing a `daily-append` link **stashes**
/// it in `pending`, replacing any earlier one.
pub fn deep_link_payload(raw: &str, pending: &PendingLinkAppend) -> Option<serde_json::Value> {
    match parse_deep_link(raw) {
        Ok(DeepLinkTarget::Today) => Some(serde_json::json!({ "kind": "today" })),
        Ok(DeepLinkTarget::Capture) => Some(serde_json::json!({ "kind": "capture" })),
        Ok(DeepLinkTarget::Daily(date)) => Some(serde_json::json!({
            "kind": "daily",
            "date": date.format("%Y-%m-%d").to_string(),
        })),
        Ok(DeepLinkTarget::Page(slug)) => Some(serde_json::json!({
            "kind": "page",
            "slug": slug,
        })),
        Ok(DeepLinkTarget::DailyAppend(append)) => Some(serde_json::json!({
            "kind": "daily-append",
            "nonce": pending.stash(append),
        })),
        Err(err) => {
            // The URL can hold the markdown a link proposed, so it stays
            // out of the log; the reason is enough to debug an integrator.
            tracing::warn!("deep link ignored: {err}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(raw: &str, pending: &PendingLinkAppend) -> Option<serde_json::Value> {
        deep_link_payload(raw, pending)
    }

    #[test]
    fn navigation_kinds_map_as_they_always_did() {
        let p = PendingLinkAppend::default();
        assert_eq!(
            payload("outl://daily/today", &p),
            Some(serde_json::json!({ "kind": "today" }))
        );
        assert_eq!(
            payload("outl://daily/2026-12-10", &p),
            Some(serde_json::json!({ "kind": "daily", "date": "2026-12-10" }))
        );
        assert_eq!(
            payload("outl://page/ai-agent/learning", &p),
            Some(serde_json::json!({ "kind": "page", "slug": "ai-agent/learning" }))
        );
        assert_eq!(
            payload("outl://capture", &p),
            Some(serde_json::json!({ "kind": "capture" }))
        );
        assert_eq!(payload("https://example.com", &p), None);
        assert_eq!(payload("outl://daily/nope", &p), None);
    }

    #[test]
    fn an_append_link_carries_only_a_nonce_and_stashes_the_proposal() {
        let p = PendingLinkAppend::default();
        let v = payload(
            "outl://daily/2026-12-10?append=Weekly%20sync&key=k1&source=calblend",
            &p,
        )
        .expect("payload");
        assert_eq!(v["kind"], "daily-append");
        assert_eq!(v.as_object().map(|o| o.len()), Some(2), "{v}");
        assert!(!v.to_string().contains("Weekly"), "markdown leaked: {v}");

        let nonce = v["nonce"].as_str().expect("nonce").to_string();
        let held = p.peek(&nonce).expect("stashed");
        assert_eq!(held.markdown, "Weekly sync");
        assert_eq!(held.source.as_deref(), Some("calblend"));
    }

    #[test]
    fn a_rejected_append_link_stashes_nothing() {
        let p = PendingLinkAppend::default();
        assert_eq!(payload("outl://daily/today?append=x", &p), None);
        assert!(p.peek("anything").is_none());
    }
}
