//! Keeping `#word` literal.
//!
//! In outl a `#word` is a tag anywhere in a block, with no word-boundary
//! check (`reference::try_tag`), so `issue#12`, `#123` and `#include` in
//! a docs file would each create a tag page. outl has no backslash
//! escape for a tag, and a code span is the one inline form its
//! tokenizer leaves alone, so each token that *would* be a tag is
//! wrapped: `#123` becomes `` `#123` ``, `issue#12` becomes
//! ``issue`#12` ``.
//!
//! Only what the tokenizer would really tag is touched. `C#`, `#[derive]`
//! and a heading marker (`# `, `## `) are not tags and stay byte for
//! byte, as does everything the tokenizer consumes before it reaches a
//! tag: link targets, URLs, image paths and existing code spans.
//! The answer comes from `outl_md::inline::tokenize`, the same scan the
//! tag index runs, so the adapter holds no second opinion on what a tag
//! is.

use outl_md::inline::{tokenize, InlineTok};

/// The outcome of [`escape_tags`] for one run of prose.
pub(super) struct Escaped {
    pub text: String,
    /// Tokens wrapped in a code span.
    pub wrapped: usize,
    /// Tags still present in `text`: inside an inline HTML tag, where a
    /// code span would corrupt the attribute, or because wrapping would
    /// have created one (the original text is kept then).
    pub remaining: usize,
}

/// Wrap every `#word` that outl would read as a tag in a code span.
pub(super) fn escape_tags(text: &str) -> Escaped {
    if !text.contains('#') {
        return Escaped {
            text: text.to_string(),
            wrapped: 0,
            remaining: 0,
        };
    }
    let mut spans: Vec<(usize, usize)> = Vec::new();
    collect_tags(text, &tokenize(text), &mut spans);
    let before = spans.len();
    spans.retain(|&(start, _)| !inside_html_tag(text, start));
    let in_html = before - spans.len();
    if spans.is_empty() {
        return Escaped {
            text: text.to_string(),
            wrapped: 0,
            remaining: in_html,
        };
    }
    let mut out = String::with_capacity(text.len() + spans.len() * 2);
    let mut last = 0;
    for &(start, end) in &spans {
        out.push_str(&text[last..start]);
        out.push('`');
        out.push_str(&text[start..end]);
        out.push('`');
        last = end;
    }
    out.push_str(&text[last..]);

    // Safety net: a stray backtick earlier in the text can pair up with
    // the ones just added and expose a tag again. Never trade a literal
    // for a hidden tag; keep the original and say so.
    let mut after = Vec::new();
    collect_tags(&out, &tokenize(&out), &mut after);
    if after.len() > in_html {
        let mut original = Vec::new();
        collect_tags(text, &tokenize(text), &mut original);
        return Escaped {
            text: text.to_string(),
            wrapped: 0,
            remaining: original.len(),
        };
    }
    Escaped {
        text: out,
        wrapped: spans.len(),
        remaining: after.len(),
    }
}

/// How many `#word` tokens outl would read as tags in `text`. For code,
/// which is kept byte for byte: the tags in it are counted, not wrapped.
pub(super) fn count_tags(text: &str) -> usize {
    if !text.contains('#') {
        return 0;
    }
    let mut spans = Vec::new();
    collect_tags(text, &tokenize(text), &mut spans);
    spans.len()
}

/// Byte ranges (`#` included) of every tag token, walking the emphasis
/// tokens the tokenizer re-tokenizes. A tag's `name` borrows from
/// `text`, so its offset is pointer arithmetic, not a search.
fn collect_tags(text: &str, toks: &[InlineTok<'_>], out: &mut Vec<(usize, usize)>) {
    for tok in toks {
        match tok {
            InlineTok::Tag { name } => {
                let name_start = name.as_ptr() as usize - text.as_ptr() as usize;
                out.push((name_start - 1, name_start + name.len()));
            }
            InlineTok::Bold { inner }
            | InlineTok::Italic { inner, .. }
            | InlineTok::Strike { inner }
            | InlineTok::Highlight { inner } => collect_tags(text, inner, out),
            _ => {}
        }
    }
}

/// Whether byte `at` sits between a `<tag` and its closing `>`, such as
/// `<a href="#top">`. Raw HTML is the reader's markup, not prose.
fn inside_html_tag(text: &str, at: usize) -> bool {
    let before = &text[..at];
    let Some(open) = before.rfind('<') else {
        return false;
    };
    let opens_a_tag = text[open + 1..]
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '/');
    opens_a_tag && !before[open..].contains('>')
}
