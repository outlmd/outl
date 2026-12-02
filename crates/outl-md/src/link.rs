//! The CommonMark bracket-paren family: `[text](url)` and
//! `![alt](url)`.
//!
//! Both scan the same shape (`[`…`]` immediately followed by `(`…`)`),
//! differ only in the leading `!`, and are the two tokens whose target
//! can leave the workspace (a remote URL) or point at an imported file
//! (`assets/<hash>.<ext>`). `inline::match_one` owns the order they are
//! tried in relative to `((blk-…))` / `!((blk-…))`.
//!
//! [`try_md_link`] is also the matcher `cursor::link_at_cursor` reuses,
//! so "what is a link" stays owned in exactly one place.
//!
//! The same family holds the two link forms with no label:
//! [`try_bare_url`] (`https://x.com` typed as prose) and
//! [`try_angle_url`] (`<https://x.com>`). Both produce
//! [`InlineTok::Autolink`], which re-emits its source verbatim, so the
//! `.md` never gains a `[..](..)` the user did not type.

use crate::token::InlineTok;

pub(crate) fn try_md_link(s: &str) -> Option<(InlineTok<'_>, usize)> {
    if s.starts_with("[[") {
        return None;
    }
    let rest = s.strip_prefix('[')?;
    let bracket_close = rest.find(']')?;
    let text = &rest[..bracket_close];
    let after_bracket = bracket_close + 1;
    if !rest[after_bracket..].starts_with('(') {
        return None;
    }
    let paren_rest = &rest[after_bracket + 1..];
    let paren_close = paren_rest.find(')')?;
    let url = &paren_rest[..paren_close];
    if text.is_empty() || text.contains('\n') || url.contains('\n') {
        return None;
    }
    let consumed = 1 + after_bracket + 1 + paren_close + 1;
    Some((InlineTok::Link { text, url }, consumed))
}

/// `![alt](url)` — markdown image / embedded asset.
///
/// Mirrors [`try_md_link`] with a leading `!`. Unlike a link, the alt
/// text may be empty (`![](url)` is valid CommonMark); the url must be
/// non-empty. `![[…]]` (Obsidian wiki-embed) does not match — the inner
/// `[` is consumed as the first alt char and the `](` shape then fails,
/// leaving that form for the wiki-link rewriter at import time.
pub(crate) fn try_image(s: &str) -> Option<(InlineTok<'_>, usize)> {
    let rest = s.strip_prefix("![")?;
    let bracket_close = rest.find(']')?;
    let alt = &rest[..bracket_close];
    let after_bracket = bracket_close + 1;
    if !rest[after_bracket..].starts_with('(') {
        return None;
    }
    let paren_rest = &rest[after_bracket + 1..];
    let paren_close = paren_rest.find(')')?;
    let url = &paren_rest[..paren_close];
    if url.is_empty() || alt.contains('\n') || url.contains('\n') {
        return None;
    }
    // Consumed: `![` + alt + `]` + `(` + url + `)`.
    let consumed = 2 + after_bracket + 1 + paren_close + 1;
    Some((InlineTok::Image { alt, url }, consumed))
}

/// Characters that may open a bare URL when they sit right before it.
/// Start of text and whitespace open one too (checked separately).
const URL_OPENERS: &[char] = &['(', '[', '"', '\''];

/// Punctuation that ends a sentence rather than a URL. Stripped off the
/// end of a bare URL, repeatedly, so `see https://x.com.` links
/// `https://x.com`.
const URL_TRAILING_PUNCT: &[char] = &['.', ',', ';', ':', '!', '?', '\'', '"'];

/// `https://x.com`, `obsidian://open?vault=v`, any `scheme://…` typed as
/// plain text. The `.md` is never rewritten: [`InlineTok::Autolink`]
/// re-emits exactly the bytes it was cut from.
///
/// `prev` is the char right before `s` in the text being scanned. A URL
/// starts only at the start of the text, after whitespace, or after one
/// of [`URL_OPENERS`], so `foo:https://x` stays prose.
pub(crate) fn try_bare_url(s: &str, prev: Option<char>) -> Option<(InlineTok<'_>, usize)> {
    if !prev.is_none_or(|c| c.is_whitespace() || URL_OPENERS.contains(&c)) {
        return None;
    }
    let len = bare_url_len(s)?;
    Some((
        InlineTok::Autolink {
            url: &s[..len],
            angled: false,
        },
        len,
    ))
}

/// `<https://x.com>` — the CommonMark autolink, restricted to the same
/// `scheme://` shape as a bare URL. The brackets are delimiters: they
/// stay in the source and leave the rendered text.
pub(crate) fn try_angle_url(s: &str) -> Option<(InlineTok<'_>, usize)> {
    let rest = s.strip_prefix('<')?;
    let close = rest.find(|c: char| c == '>' || c == '<' || c.is_whitespace())?;
    if !rest[close..].starts_with('>') {
        return None;
    }
    let url = &rest[..close];
    let body_start = scheme_len(url)?;
    if body_start == url.len() {
        return None;
    }
    Some((InlineTok::Autolink { url, angled: true }, close + 2))
}

/// Byte length of the bare URL at the start of `s`, trailing sentence
/// punctuation excluded, or `None` when `s` does not open with one.
fn bare_url_len(s: &str) -> Option<usize> {
    let body_start = scheme_len(s)?;
    let raw_end = s[body_start..]
        .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '`'))
        .map_or(s.len(), |i| body_start + i);
    let end = trim_url_end(&s[..raw_end]);
    (end > body_start).then_some(end)
}

/// Byte length of `scheme://` at the start of `s`: an ASCII letter, then
/// letters, digits, `+`, `.` or `-`, then `://`.
fn scheme_len(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    if !bytes.first()?.is_ascii_alphabetic() {
        return None;
    }
    let name = bytes
        .iter()
        .position(|b| !(b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-')))?;
    s[name..].starts_with("://").then_some(name + 3)
}

/// Drop what ends the sentence instead of the URL: trailing
/// [`URL_TRAILING_PUNCT`], and a closing `)` / `]` the URL never opened
/// (`(see https://x.com/a)`), while `https://en.wikipedia.org/wiki/Foo_(bar)`
/// keeps its own.
fn trim_url_end(url: &str) -> usize {
    // Counted once, then kept in step as chars drop off the end: the
    // scan stays linear however many `)` the user typed.
    let count = |c: char| url.bytes().filter(|&b| b == c as u8).count();
    let (mut parens, mut brackets) = (
        count('(') as isize - count(')') as isize,
        count('[') as isize - count(']') as isize,
    );
    let mut end = url.len();
    while let Some(last) = url[..end].chars().next_back() {
        let drop = match last {
            ')' if parens < 0 => {
                parens += 1;
                true
            }
            ']' if brackets < 0 => {
                brackets += 1;
                true
            }
            c => URL_TRAILING_PUNCT.contains(&c),
        };
        if !drop {
            break;
        }
        end -= last.len_utf8();
    }
    end
}
