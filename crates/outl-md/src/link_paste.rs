//! Paste a URL over selected text and get a `[text](url)` link.
//!
//! This module owns the rule; the desktop and mobile webviews keep a
//! TypeScript mirror (`@outl/shared/paste/link`) because `preventDefault`
//! has to be decided synchronously in the `paste` event. Both are pinned
//! by `tests/link-paste-cases.json`: add a case there, never to one
//! suite alone.
//!
//! The contract is string-in, string-out. [`link_over_selection`]
//! returns the text that replaces **only the selected range**, so each
//! client splices in its own units (UTF-16 in a webview, chars in the
//! TUI) and no offset ever crosses this boundary.

/// URL schemes that never become a link target, because following one
/// runs code instead of opening a resource.
pub const BLOCKED_LINK_SCHEMES: &[&str] = &["javascript", "data", "vbscript"];

/// Turn clipboard text into a link target, or `None` when it is not a
/// single pasteable URL.
///
/// Accepts `scheme://rest` for any RFC 3986 scheme and `mailto:rest`,
/// after trimming Unicode `White_Space`. Anything with inner whitespace
/// or control characters, a blocked scheme (see [`BLOCKED_LINK_SCHEMES`])
/// or no scheme is `None`. `(`, `)`, `_`, `*` and `~` are percent-encoded: the link
/// matcher ends a URL at the first `)`, and the others can close an
/// emphasis run opened before the selection.
pub fn pasteable_url(clipboard: &str) -> Option<String> {
    let url = clipboard.trim_matches(char::is_whitespace);
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (scheme, rest) = url.split_once(':')?;
    if !is_scheme(scheme) {
        return None;
    }
    if BLOCKED_LINK_SCHEMES
        .iter()
        .any(|blocked| scheme.eq_ignore_ascii_case(blocked))
    {
        return None;
    }
    let accepted = if scheme.eq_ignore_ascii_case("mailto") {
        !rest.is_empty()
    } else {
        rest.strip_prefix("//").is_some_and(|tail| !tail.is_empty())
    };
    accepted.then(|| encode_url(url))
}

/// Percent-encode what would end the URL (`)`) or close an emphasis run
/// opened before the selection (`_`, `*`, `~`), so the link survives a
/// surrounding `_text_`, `*text*` or `~~text~~`.
fn encode_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        match c {
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '_' => out.push_str("%5F"),
            '*' => out.push_str("%2A"),
            '~' => out.push_str("%7E"),
            c => out.push(c),
        }
    }
    out
}

/// The replacement for `selected` when `clipboard` is pasted over it, or
/// `None` when the paste should proceed normally.
///
/// `before` and `after` are the text on either side of the selection.
/// Surrounding whitespace of the selection stays outside the link, and
/// the answer is `None` whenever the result would not tokenize as
/// exactly one new link: a selection holding markup (`[`, `]`, `#`,
/// `((`) or a newline, a selection that is itself a URL, or a caret
/// context inside an open wikilink, block ref, link label, code span or
/// fence.
pub fn link_over_selection(
    before: &str,
    selected: &str,
    after: &str,
    clipboard: &str,
) -> Option<String> {
    let url = pasteable_url(clipboard)?;
    let core = selected.trim_matches(char::is_whitespace);
    if core.is_empty()
        || core.contains(['\n', '\r', '[', ']', '#'])
        || core.contains("((")
        || pasteable_url(core).is_some()
        || !context_allows_link(before, after, &url)
    {
        return None;
    }
    // Both trims are whitespace-only, so `core` sits inside `selected`.
    let lead_len = selected.len() - selected.trim_start_matches(char::is_whitespace).len();
    let trail_len = selected.len() - selected.trim_end_matches(char::is_whitespace).len();
    let lead = &selected[..lead_len];
    let trail = &selected[selected.len() - trail_len..];
    Some(format!("{lead}[{core}]({url}){trail}"))
}

fn is_scheme(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

/// Whether a link inserted between `before` and `after` stays a link.
fn context_allows_link(before: &str, after: &str, url: &str) -> bool {
    !(unclosed(before, "[", "]")
        // The selection sits in the `(...)` target of an existing link.
        || unclosed(before, "](", ")")
        || in_open_tag(before)
        // `=` cannot be encoded in a query, so refuse instead.
        || (url.contains("==") && before.matches("==").count() % 2 == 1)
        || unclosed(before, "((", "))")
        // `!` + link tokenizes as an image, `#` as a tag, `(` can
        // swallow the link into a surrounding paren pair.
        || before.ends_with(['(', '!'])
        || ["](", "]]", "))"].iter().any(|s| after.starts_with(s))
        || before.matches("```").count() % 2 == 1
        || before.matches('`').count() % 2 == 1)
}

/// `before` ends inside a `#tag` (or right after the `#`), so a link
/// would cut the tag short and mint a different one.
fn in_open_tag(before: &str) -> bool {
    let head =
        before.trim_end_matches(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '/'));
    head.ends_with('#')
}

/// `open` appears in `before` with no `close` after its last occurrence.
fn unclosed(before: &str, open: &str, close: &str) -> bool {
    before
        .rfind(open)
        .is_some_and(|i| !before[i..].contains(close))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_scheme_urls_and_mailto() {
        assert_eq!(
            pasteable_url("https://x.com").as_deref(),
            Some("https://x.com")
        );
        assert_eq!(
            pasteable_url("HTTPS://X.COM").as_deref(),
            Some("HTTPS://X.COM")
        );
        assert_eq!(
            pasteable_url("mailto:a@b.co").as_deref(),
            Some("mailto:a@b.co")
        );
        assert_eq!(
            pasteable_url("obsidian://open?x=1").as_deref(),
            Some("obsidian://open?x=1")
        );
    }

    #[test]
    fn trims_unicode_whitespace_but_not_bom() {
        assert_eq!(
            pasteable_url("\u{a0} https://x.com\n").as_deref(),
            Some("https://x.com")
        );
        assert_eq!(pasteable_url("\u{feff}https://x.com"), None);
    }

    #[test]
    fn encodes_parens() {
        assert_eq!(
            pasteable_url("https://w/Foo_(bar)").as_deref(),
            Some("https://w/Foo%5F%28bar%29")
        );
    }

    #[test]
    fn rejects_non_urls() {
        for s in [
            "",
            "  ",
            "hello",
            "www.x.com",
            "localhost:3000",
            "tel:123",
            "https://",
            "mailto:",
            "http:/x.com",
            "1http://x.com",
            "://x.com",
            "https://a.com b",
            "https://a\nb",
            "https://a.com/\u{7}",
        ] {
            assert_eq!(pasteable_url(s), None, "{s:?}");
        }
    }

    #[test]
    fn rejects_blocked_schemes_in_any_case() {
        for s in [
            "javascript:alert(1)",
            "JavaScript:x",
            "javascript://%0aalert(1)",
            "data:text/html,x",
            "vbscript:x",
        ] {
            assert_eq!(pasteable_url(s), None, "{s:?}");
        }
    }

    #[test]
    fn whitespace_stays_outside_the_link() {
        assert_eq!(
            link_over_selection("", " word ", "", "https://u.io").as_deref(),
            Some(" [word](https://u.io) ")
        );
    }
}
