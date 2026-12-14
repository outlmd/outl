//! The hop-by-hop GET behind a read-later capture.
//!
//! Same shape as `net::send_chain` — redirects are driven here, never by a
//! reqwest `Policy` — and the same shared pieces (scheme allowlist, downgrade
//! refusal, redirect resolution, hop cap, deadline, capped body reader).
//! What differs is the rule per hop: `ctx.net` asks "is this host granted?",
//! this asks "is this address public?", and connects to the address it
//! vetted rather than letting the client resolve the name a second time.

use std::time::{Duration, Instant};

use reqwest::{StatusCode, Url};

use super::ip::{self, FetchPolicy};
use crate::net::gate::{check_downgrade, check_scheme, MAX_TIMEOUT_MS};
use crate::net::{describe_causes, read_capped, redirect_target, MAX_REDIRECTS};

/// The only header sent. No cookies, no credentials, nothing from the user.
const USER_AGENT: &str = concat!("outl-read-later/", env!("CARGO_PKG_VERSION"));

/// A page that came back, after every hop was vetted.
pub(super) struct Fetched {
    /// Where the chain ended; the base for relative links in the article.
    pub(super) final_url: Url,
    pub(super) body: Vec<u8>,
}

/// GET `raw`, following at most [`MAX_REDIRECTS`] vetted hops inside one
/// 60 s budget, and return the HTML body (capped at `MAX_RESPONSE_BYTES`).
pub(super) fn get_html(raw: &str, policy: FetchPolicy) -> Result<Fetched, String> {
    let mut url = Url::parse(raw).map_err(|_| "invalid url".to_string())?;
    let deadline = Instant::now() + Duration::from_millis(MAX_TIMEOUT_MS);
    let mut hops = 0usize;
    loop {
        let resp = send_hop(&url, policy, deadline)?;
        let Some(next) = redirect_target(&resp, &url) else {
            return finish(resp, url);
        };
        if hops >= MAX_REDIRECTS {
            return Err(format!("too many redirects (limit {MAX_REDIRECTS})"));
        }
        // The next iteration vets the address; this is the scheme half.
        check_scheme(&next)?;
        check_downgrade(&url, &next)?;
        url = next;
        hops += 1;
    }
}

fn send_hop(
    url: &Url,
    policy: FetchPolicy,
    deadline: Instant,
) -> Result<reqwest::blocking::Response, String> {
    let remaining = deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| "request timed out".to_string())?;
    check_scheme(url)?;
    // Userinfo would become an `Authorization` header.
    if !url.username().is_empty() || url.password().is_some() {
        return Err("url carries credentials".to_string());
    }

    // `no_proxy`: a proxy resolves the name itself, which would make the
    // address vetted below a decoration. No cookie store is enabled, and the
    // redirect policy is `none` so this module is the only thing that follows.
    let mut builder = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .user_agent(USER_AGENT);
    if let Some((host, addr)) = ip::vet(url, policy, remaining)? {
        builder = builder.resolve(&host, addr);
    }
    let client = builder.build().map_err(|e| describe_causes(&e))?;
    client
        .get(url.clone())
        .timeout(remaining)
        .send()
        .map_err(|e| describe_causes(&e))
}

fn finish(resp: reqwest::blocking::Response, url: Url) -> Result<Fetched, String> {
    let status = resp.status();
    if status != StatusCode::OK {
        return Err(format!("the server answered HTTP {}", status.as_u16()));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    if !is_html(&content_type) {
        let shown = if content_type.is_empty() {
            "none"
        } else {
            content_type.as_str()
        };
        return Err(format!(
            "content type `{shown}` is not HTML (only text/html and application/xhtml+xml are read)"
        ));
    }
    let body = read_capped(resp)?;
    Ok(Fetched {
        final_url: url,
        body,
    })
}

/// `text/html` or `application/xhtml+xml`, parameters (`; charset=…`) ignored.
fn is_html(content_type: &str) -> bool {
    let essence = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    essence == "text/html" || essence == "application/xhtml+xml"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_html_content_types_are_accepted() {
        for ok in [
            "text/html",
            "text/html; charset=utf-8",
            "TEXT/HTML;charset=UTF-8",
            " application/xhtml+xml ",
        ] {
            assert!(is_html(ok), "{ok}");
        }
        for bad in [
            "",
            "application/pdf",
            "application/json",
            "text/plain",
            "image/png",
            "text/htmlx",
            "application/octet-stream",
        ] {
            assert!(!is_html(bad), "{bad}");
        }
    }

    #[test]
    fn a_redirect_that_downgrades_https_to_http_is_refused() {
        let from = Url::parse("https://example.com/a").expect("valid url");
        let to = Url::parse("http://example.com/b").expect("valid url");
        let err = check_downgrade(&from, &to).expect_err("downgrade");
        assert!(err.contains("downgrade"), "got: {err}");
        // The legitimate direction stays open.
        check_downgrade(&to, &from).expect("an upgrade is fine");
    }

    #[test]
    fn a_url_with_credentials_is_refused_before_any_connection() {
        let url = Url::parse("http://user:pw@127.0.0.1:1/").expect("valid url");
        let deadline = Instant::now() + Duration::from_secs(5);
        let err = send_hop(&url, FetchPolicy::permissive(), deadline)
            .expect_err("credentials never travel");
        assert!(err.contains("credentials"), "got: {err}");
    }
}
