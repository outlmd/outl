//! Host-side fetch and readability extraction for read-later captures.
//!
//! A plugin never chooses what gets fetched and never touches the network:
//! the host takes the URL a user captured, downloads the page, extracts the
//! article, stores the cleaned Markdown as a content-addressed asset and
//! hands the plugin a [`ReadLaterEvent`]. `network:<domain>` stays rejected
//! and `ctx.net` is unchanged; this is a separate path with its own rules,
//! which are about **addresses** (nothing non-public is ever connected to)
//! where `ctx.net`'s are about host grants. See "Read-later fetch (host side)"
//! in the crate's `CLAUDE.md`.
//!
//! The API is always compiled. Without the `read-later` feature [`prepare`]
//! reports that the build cannot fetch, so a caller needs no `cfg`.

use std::path::Path;

use crate::model::ReadLaterEvent;

#[cfg(feature = "read-later")]
mod extract;
#[cfg(feature = "read-later")]
mod fetch;
#[cfg(feature = "read-later")]
mod ip;

#[cfg(feature = "read-later")]
use ip::FetchPolicy;

/// The `error` a build without the `read-later` feature reports.
pub const UNSUPPORTED: &str = "read-later fetch is not available in this build";

/// Fetch `url`, extract the article, store its Markdown under
/// `<root>/assets/<sha256>.md` and describe the result.
///
/// **Blocking** (network and DNS, up to 60 s), so it belongs on a worker
/// thread, never a UI one. It never touches a `Workspace`: the only write is
/// the asset file. Every failure comes back as an event with `error` set and
/// `url` preserved, never as a panic or a lost capture.
pub fn prepare(
    root: &Path,
    capture_id: &str,
    url: &str,
    captured_at_ms: i64,
    journal: &str,
) -> ReadLaterEvent {
    let mut event = ReadLaterEvent {
        capture_id: capture_id.to_string(),
        url: url.to_string(),
        captured_at_ms,
        journal: journal.to_string(),
        ..ReadLaterEvent::default()
    };
    #[cfg(feature = "read-later")]
    fill(&mut event, root, FetchPolicy::STRICT);
    #[cfg(not(feature = "read-later"))]
    {
        let _ = root;
        event.error = Some(UNSUPPORTED.to_string());
    }
    event
}

#[cfg(feature = "read-later")]
fn fill(event: &mut ReadLaterEvent, root: &Path, policy: FetchPolicy) {
    match capture(root, &event.url, policy) {
        Ok(done) => {
            event.title = done.article.title;
            event.byline = done.article.byline;
            event.site_name = done.article.site_name;
            event.excerpt = done.article.excerpt;
            event.word_count = Some(done.article.word_count);
            event.asset_path = Some(done.asset_path);
        }
        Err(reason) => {
            // Origin only: the path and query are where tokens ride.
            tracing::warn!(
                origin = %crate::net::log_origin(&event.url),
                "read-later capture failed: {reason}"
            );
            event.error = Some(reason);
        }
    }
}

#[cfg(feature = "read-later")]
struct Captured {
    article: extract::Article,
    asset_path: String,
}

#[cfg(feature = "read-later")]
fn capture(root: &Path, url: &str, policy: FetchPolicy) -> Result<Captured, String> {
    let fetched = fetch::get_html(url, policy)?;
    let html = String::from_utf8_lossy(&fetched.body);
    let article = extract::extract(&html, fetched.final_url.as_str())?;
    let label = article.title.as_deref().unwrap_or("article");
    let asset = outl_actions::asset::import_asset_bytes(
        root,
        article.markdown.as_bytes(),
        "md",
        label,
        crate::net::MAX_RESPONSE_BYTES,
    )
    .map_err(|e| format!("could not store the article: {e}"))?;
    Ok(Captured {
        article,
        asset_path: asset.rel_path,
    })
}

#[cfg(all(test, not(feature = "read-later")))]
mod unsupported_tests {
    use super::*;

    #[test]
    fn a_build_without_the_feature_reports_it_and_keeps_the_url() {
        let dir = tempfile::tempdir().expect("tempdir");
        let ev = prepare(
            dir.path(),
            "01ABC",
            "https://example.com/a",
            7,
            "2026-01-02",
        );
        assert_eq!(ev.error.as_deref(), Some(UNSUPPORTED));
        assert_eq!(ev.url, "https://example.com/a");
        assert_eq!(ev.capture_id, "01ABC");
        assert!(ev.asset_path.is_none());
        assert!(!dir.path().join("assets").exists());
    }
}

#[cfg(all(test, feature = "read-later"))]
mod tests {
    use super::*;
    use crate::net::MAX_RESPONSE_BYTES;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;

    /// A loopback server that answers every request with `reply` and reports
    /// each request head it saw.
    fn spawn(reply: Vec<u8>) -> (u16, Receiver<String>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { break };
                if tx.send(read_head(&mut s)).is_err() {
                    break;
                }
                let _ = s.write_all(&reply);
                let _ = s.flush();
            }
        });
        (port, rx)
    }

    fn read_head(s: &mut TcpStream) -> String {
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            match s.read(&mut byte) {
                Ok(1) => head.push(byte[0]),
                _ => break,
            }
        }
        String::from_utf8_lossy(&head).into_owned()
    }

    fn reply(content_type: &str, body: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    fn redirect(location: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\
             Connection: close\r\n\r\n"
        )
        .into_bytes()
    }

    fn run(url: &str) -> ReadLaterEvent {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut ev = ReadLaterEvent {
            url: url.to_string(),
            ..ReadLaterEvent::default()
        };
        fill(&mut ev, dir.path(), FetchPolicy::permissive());
        ev
    }

    fn error_of(ev: &ReadLaterEvent) -> &str {
        ev.error.as_deref().expect("the capture must fail")
    }

    #[test]
    fn prepare_end_to_end_stores_the_article_as_an_asset() {
        let (port, seen) = spawn(reply("text/html; charset=utf-8", extract::SAMPLE_ARTICLE));
        let root = tempfile::tempdir().expect("tempdir");
        let mut ev = ReadLaterEvent {
            capture_id: "01CAPTURE".into(),
            url: format!("http://127.0.0.1:{port}/post"),
            captured_at_ms: 1_700_000_000_000,
            journal: "2026-01-02".into(),
            ..ReadLaterEvent::default()
        };
        fill(&mut ev, root.path(), FetchPolicy::permissive());

        assert_eq!(ev.error, None, "got: {ev:?}");
        assert_eq!(ev.title.as_deref(), Some("Rust lifetimes explained"));
        assert_eq!(ev.byline.as_deref(), Some("Ada Example"));
        assert_eq!(ev.site_name.as_deref(), Some("Example Blog"));
        assert!(ev.word_count.unwrap_or(0) > 40);
        let asset = ev.asset_path.as_deref().expect("asset path");
        assert!(
            asset.starts_with("assets/") && asset.ends_with(".md"),
            "got: {asset}"
        );
        let stored = std::fs::read_to_string(root.path().join(asset)).expect("asset on disk");
        assert!(stored.contains("Lifetimes describe how long"), "{stored}");

        // Only a fixed User-Agent goes out: no cookies, no credentials.
        let head = seen
            .recv_timeout(Duration::from_secs(5))
            .expect("the server saw the request")
            .to_lowercase();
        assert!(head.starts_with("get "), "{head}");
        assert!(head.contains("user-agent: outl-read-later/"), "{head}");
        assert!(
            !head.contains("cookie:") && !head.contains("authorization:"),
            "{head}"
        );
    }

    #[test]
    fn prepare_is_strict_and_a_failure_keeps_the_url() {
        // The public entry point carries no loopback exemption.
        let (port, seen) = spawn(reply("text/html", extract::SAMPLE_ARTICLE));
        let root = tempfile::tempdir().expect("tempdir");
        let url = format!("http://127.0.0.1:{port}/post");
        let ev = prepare(root.path(), "01X", &url, 5, "2026-01-02");
        assert_eq!(ev.url, url);
        assert_eq!(ev.capture_id, "01X");
        assert_eq!(ev.captured_at_ms, 5);
        assert!(error_of(&ev).contains("blocked"), "{ev:?}");
        assert!(ev.asset_path.is_none() && ev.title.is_none());
        assert!(
            seen.recv_timeout(Duration::from_millis(300)).is_err(),
            "the strict policy must not even connect to loopback"
        );
        assert!(!root.path().join("assets").exists());
    }

    #[test]
    fn a_fetch_failure_returns_the_error_and_the_url() {
        // Bind then drop: nothing listens on this port any more.
        let port = TcpListener::bind(("127.0.0.1", 0))
            .expect("bind")
            .local_addr()
            .expect("addr")
            .port();
        let url = format!("http://127.0.0.1:{port}/gone");
        let ev = run(&url);
        assert_eq!(ev.url, url);
        assert!(!error_of(&ev).is_empty());
        assert!(ev.asset_path.is_none());
    }

    #[test]
    fn a_redirect_to_a_private_address_is_refused() {
        let (port, seen) = spawn(redirect("http://169.254.169.254/latest/meta-data"));
        let ev = run(&format!("http://127.0.0.1:{port}/start"));
        let err = error_of(&ev);
        assert!(
            err.contains("169.254.169.254") && err.contains("blocked"),
            "got: {err}"
        );
        // The first hop was served; the second was never attempted (nothing
        // listens there, so the refusal is the only way to get this error).
        seen.recv_timeout(Duration::from_secs(5))
            .expect("first hop");
    }

    #[test]
    fn a_redirect_to_a_non_http_scheme_is_refused() {
        let (port, _seen) = spawn(redirect("ftp://127.0.0.1/x"));
        let err = run(&format!("http://127.0.0.1:{port}/"))
            .error
            .expect("error");
        assert!(err.contains("only http"), "got: {err}");
    }

    #[test]
    fn a_redirect_chain_that_never_ends_is_cut_off() {
        // A relative `Location` pointing back at the same server, forever.
        let (port, seen) = spawn(redirect("/again"));
        let err = run(&format!("http://127.0.0.1:{port}/start"))
            .error
            .expect("error");
        assert!(err.contains("too many redirects"), "got: {err}");
        let served =
            std::iter::from_fn(|| seen.recv_timeout(Duration::from_millis(200)).ok()).count();
        assert_eq!(served, crate::net::MAX_REDIRECTS + 1);
    }

    #[test]
    fn a_non_html_response_is_refused() {
        for ct in ["application/pdf", "application/json", "text/plain"] {
            let (port, _seen) = spawn(reply(ct, "%PDF-1.7 not a page"));
            let ev = run(&format!("http://127.0.0.1:{port}/doc"));
            assert!(error_of(&ev).contains("not HTML"), "{ct}: {ev:?}");
            assert!(ev.asset_path.is_none());
        }
    }

    #[test]
    fn a_non_200_answer_is_an_error() {
        let (port, _seen) = spawn(
            b"HTTP/1.1 404 Not Found\r\nContent-Type: text/html\r\nContent-Length: 0\r\n\
              Connection: close\r\n\r\n"
                .to_vec(),
        );
        let ev = run(&format!("http://127.0.0.1:{port}/missing"));
        assert!(error_of(&ev).contains("404"), "{ev:?}");
    }

    #[test]
    fn a_body_over_the_cap_is_refused() {
        // Declared length: refused before a byte is read.
        let over = MAX_RESPONSE_BYTES + 1;
        let declared = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {over}\r\n\
             Connection: close\r\n\r\n"
        )
        .into_bytes();
        let (port, _seen) = spawn(declared);
        let ev = run(&format!("http://127.0.0.1:{port}/big"));
        assert!(error_of(&ev).contains("cap"), "{ev:?}");

        // Undeclared length: the capped reader is what stops it.
        let mut streamed =
            b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n".to_vec();
        streamed.resize(streamed.len() + MAX_RESPONSE_BYTES as usize + 1, b'a');
        let (port, _seen) = spawn(streamed);
        let ev = run(&format!("http://127.0.0.1:{port}/big"));
        assert!(error_of(&ev).contains("cap"), "{ev:?}");
    }

    #[test]
    fn a_page_with_nothing_to_read_is_an_error_and_stores_nothing() {
        let (port, _seen) = spawn(reply("text/html", "<html><body></body></html>"));
        let root = tempfile::tempdir().expect("tempdir");
        let mut ev = ReadLaterEvent {
            url: format!("http://127.0.0.1:{port}/empty"),
            ..ReadLaterEvent::default()
        };
        fill(&mut ev, root.path(), FetchPolicy::permissive());
        assert!(ev.error.is_some(), "{ev:?}");
        assert!(!root.path().join("assets").exists());
    }

    #[test]
    fn an_unsupported_scheme_and_a_malformed_url_are_errors() {
        for url in ["ftp://example.com/a", "file:///etc/passwd", "not a url", ""] {
            let ev = run(url);
            assert!(ev.error.is_some(), "{url}");
            assert_eq!(ev.url, url);
        }
    }
}
