//! Find a literal query inside block text: the single owner of "where
//! does this query occur in this text or page".
//!
//! Offsets are **char** offsets, the unit every editor caret in outl
//! uses (`cursor_col`, `EditBuffer.cursor`). Convert to bytes with
//! [`crate::byte_index_for_char`] when slicing.
//!
//! Case is folded **per char** ([`char_eq_ci`]), never by lowercasing
//! the whole string: `'İ'.to_lowercase()` is two chars, so a match found
//! in a lowercased copy lands one char to the right of the text it
//! names. This is why the matcher is not `BlockIndex::search_text`,
//! which searches a lowercased copy and returns blocks, not offsets.
//!
//! `@outl/shared/find` is the desktop's **declared mirror** of this
//! module: the webview has to re-match rendered text to paint it, so it
//! cannot ask this one. Both run `tests/fixtures/find_cases.json`, so a
//! rule changed here and not there fails a test on each side.

use std::ops::Range;

use crate::OutlineNode;

/// One occurrence of a query in an outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindMatch {
    /// The block's position in a depth-first preorder walk of the
    /// outline: the same index `outline_ops::index_for_path` returns.
    pub flat_index: usize,
    /// Half-open char range into that block's `OutlineNode::text`.
    pub range: Range<usize>,
}

/// Do two chars match ignoring case? Per-char, so a caller's char
/// offsets stay aligned with the text it is searching.
pub fn char_eq_ci(a: char, b: char) -> bool {
    if a == b {
        return true;
    }
    if a.is_ascii() && b.is_ascii() {
        return a.eq_ignore_ascii_case(&b);
    }
    a.to_lowercase().eq(b.to_lowercase())
}

/// A query resolved once: its chars and whether case is ignored.
struct Needle {
    chars: Vec<char>,
    ignore_case: bool,
}

impl Needle {
    /// `None` for an empty query, which matches nothing. Smartcase is
    /// decided here, once per query, never per char.
    fn new(query: &str) -> Option<Self> {
        if query.is_empty() {
            return None;
        }
        Some(Needle {
            chars: query.chars().collect(),
            ignore_case: !query.chars().any(char::is_uppercase),
        })
    }

    fn eq(&self, a: char, b: char) -> bool {
        if self.ignore_case {
            char_eq_ci(a, b)
        } else {
            a == b
        }
    }

    /// Emit every non-overlapping match in `hay`, left to right.
    fn scan(&self, hay: &[char], mut emit: impl FnMut(Range<usize>)) {
        let n = self.chars.len();
        let mut i = 0;
        while i + n <= hay.len() {
            let hit = hay[i..i + n]
                .iter()
                .zip(&self.chars)
                .all(|(&h, &q)| self.eq(h, q));
            if hit {
                emit(i..i + n);
                i += n;
            } else {
                i += 1;
            }
        }
    }
}

/// Every non-overlapping occurrence of `query` in `text`, as char
/// ranges, left to right. An empty query matches nothing.
///
/// Case follows vim's smartcase: an all-lowercase query ignores case,
/// and any uppercase char in it makes the whole match case-sensitive.
pub fn find_in_text(text: &str, query: &str) -> Vec<Range<usize>> {
    let Some(needle) = Needle::new(query) else {
        return Vec::new();
    };
    let hay: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    needle.scan(&hay, |r| out.push(r));
    out
}

/// Every occurrence of `query` across `blocks`, in document order
/// (depth-first preorder). Every block is searched, including the
/// children of a folded one: hiding them is the caller's decision.
pub fn find_in_outline(blocks: &[OutlineNode], query: &str) -> Vec<FindMatch> {
    let Some(needle) = Needle::new(query) else {
        return Vec::new();
    };
    let mut walk = Walk {
        needle: &needle,
        flat: 0,
        hay: Vec::new(),
        out: Vec::new(),
    };
    walk.blocks(blocks);
    walk.out
}

/// Preorder walk state: one char buffer reused across every block.
struct Walk<'n> {
    needle: &'n Needle,
    flat: usize,
    hay: Vec<char>,
    out: Vec<FindMatch>,
}

impl Walk<'_> {
    fn blocks(&mut self, blocks: &[OutlineNode]) {
        for block in blocks {
            self.hay.clear();
            self.hay.extend(block.text.chars());
            let flat_index = self.flat;
            let out = &mut self.out;
            self.needle
                .scan(&self.hay, |range| out.push(FindMatch { flat_index, range }));
            self.flat += 1;
            self.blocks(&block.children);
        }
    }
}

/// The first match accepted by `ok` at or after `here`, a `(flat_index,
/// char offset)` position, wrapping to the first accepted one. The step
/// [`landing_index`] takes twice.
pub fn first_match_from(
    matches: &[FindMatch],
    here: (usize, usize),
    ok: impl Fn(&FindMatch) -> bool,
) -> Option<usize> {
    let at = |m: &FindMatch| (m.flat_index, m.range.start);
    matches
        .iter()
        .position(|m| ok(m) && at(m) >= here)
        .or_else(|| matches.iter().position(&ok))
}

/// Where a find bar lands when it opens or its query changes: the first
/// `visible` match at or after `here`, else the first match at all from
/// there (it is counted, and waits for the bar to reveal it). `None` for
/// `here` is "no origin on the searched rows", which lands from the top.
///
/// Every find bar asks this one function, so the TUI and the desktop's
/// mirror (`landingIndex`) cannot pick a different first match.
pub fn landing_index(
    matches: &[FindMatch],
    here: Option<(usize, usize)>,
    visible: impl Fn(&FindMatch) -> bool,
) -> Option<usize> {
    let here = here.unwrap_or((0, 0));
    first_match_from(matches, here, &visible).or_else(|| first_match_from(matches, here, |_| true))
}

#[cfg(test)]
mod fixture;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline_ops::index_for_path;
    use proptest::prelude::*;

    fn node(text: &str, children: Vec<OutlineNode>) -> OutlineNode {
        OutlineNode {
            text: text.to_string(),
            properties: Vec::new(),
            children,
        }
    }

    #[test]
    fn empty_query_matches_nothing() {
        assert!(find_in_text("anything", "").is_empty());
        assert!(find_in_text("", "").is_empty());
        assert!(find_in_outline(&[node("a", vec![])], "").is_empty());
    }

    #[test]
    fn query_longer_than_text_matches_nothing() {
        assert!(find_in_text("ab", "abc").is_empty());
    }

    #[test]
    fn a_lowercase_query_matches_every_case() {
        assert_eq!(find_in_text("Foo foo FOO", "foo"), vec![0..3, 4..7, 8..11]);
    }

    #[test]
    fn an_uppercase_query_compares_exactly() {
        assert_eq!(find_in_text("Foo foo FOO", "FOO"), vec![8..11]);
    }

    #[test]
    fn smartcase_lowercase_query_ignores_case() {
        assert_eq!(find_in_text("FOO", "foo"), vec![0..3]);
    }

    #[test]
    fn smartcase_uppercase_query_is_sensitive() {
        assert!(find_in_text("foo", "Foo").is_empty());
        assert_eq!(find_in_text("foo Foo", "Foo"), vec![4..7]);
    }

    #[test]
    fn matches_do_not_overlap() {
        assert_eq!(find_in_text("aaa", "aa"), vec![0..2]);
        assert_eq!(find_in_text("aaaa", "aa"), vec![0..2, 2..4]);
    }

    #[test]
    fn offsets_are_chars_not_bytes() {
        assert_eq!(find_in_text("café café", "é"), vec![3..4, 8..9]);
        assert_eq!(find_in_text("CAFÉ", "é"), vec![3..4]);
    }

    #[test]
    fn dotted_capital_i_does_not_shift_offsets() {
        // `'İ'.to_lowercase()` is "i̇" (two chars). Searching a lowercased
        // copy would report the lone `i` at 10..11; the per-char fold
        // keeps it on the char it names.
        let text = "İstanbul i";
        assert_eq!(find_in_text(text, "i"), vec![9..10]);
        assert_eq!(find_in_text(text, "İ"), vec![0..1]);
        assert_eq!(find_in_text(text, "stanbul"), vec![1..8]);
    }

    #[test]
    fn char_eq_ci_folds_ascii_and_unicode() {
        assert!(char_eq_ci('a', 'A'));
        assert!(char_eq_ci('Z', 'z'));
        assert!(char_eq_ci('é', 'É'));
        assert!(char_eq_ci('x', 'x'));
        assert!(!char_eq_ci('a', 'b'));
        assert!(!char_eq_ci('İ', 'i'));
        // The Kelvin sign lowercases to an ASCII `k`, so the ASCII fast
        // path must not short-circuit a mixed pair.
        assert!(char_eq_ci('\u{212A}', 'k'));
    }

    /// Every `(path, text)` in preorder, built without the module under
    /// test so the flat index has an independent oracle.
    fn paths(blocks: &[OutlineNode], prefix: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, String)>) {
        for (i, b) in blocks.iter().enumerate() {
            prefix.push(i);
            out.push((prefix.clone(), b.text.clone()));
            paths(&b.children, prefix, out);
            prefix.pop();
        }
    }

    #[test]
    fn flat_index_agrees_with_index_for_path() {
        // The `collapsed` child is what a folded block hides in a client;
        // the matcher still reports it.
        let blocks = vec![
            node("alpha needle", vec![node("child needle", vec![])]),
            node(
                "beta",
                vec![node(
                    "folded parent",
                    vec![node("collapsed needle needle", vec![])],
                )],
            ),
            node("needle tail", vec![]),
        ];
        let got = find_in_outline(&blocks, "needle");

        let mut all = Vec::new();
        paths(&blocks, &mut Vec::new(), &mut all);
        let mut expected = Vec::new();
        for (path, text) in &all {
            let flat = index_for_path(&blocks, path).expect("path from the walk resolves");
            for range in find_in_text(text, "needle") {
                expected.push(FindMatch {
                    flat_index: flat,
                    range,
                });
            }
        }
        assert_eq!(got.len(), 5);
        assert_eq!(got, expected);
        assert_eq!(
            got.iter().map(|m| m.flat_index).collect::<Vec<_>>(),
            vec![0, 1, 4, 4, 5]
        );
    }

    #[test]
    fn outline_respects_smartcase() {
        let blocks = vec![node("Todo", vec![]), node("todo", vec![])];
        assert_eq!(find_in_outline(&blocks, "todo").len(), 2);
        assert_eq!(
            find_in_outline(&blocks, "Todo"),
            vec![FindMatch {
                flat_index: 0,
                range: 0..4
            }]
        );
    }

    proptest! {
        /// On ASCII the matcher must agree with the obvious
        /// implementation: `match_indices` over lowercased copies for a
        /// lowercase query, over the text as it is for any other.
        #[test]
        fn ascii_agrees_with_lowercased_match_indices(
            text in "[aAbB ]{0,24}",
            query in "[aAbB]{1,3}",
        ) {
            let lower_text = text.to_lowercase();
            let lower_query = query.to_lowercase();
            let oracle: Vec<Range<usize>> = lower_text
                .match_indices(&lower_query)
                .map(|(i, m)| i..i + m.len())
                .collect();
            let exact: Vec<Range<usize>> = text
                .match_indices(&query)
                .map(|(i, m)| i..i + m.len())
                .collect();
            let expected = if query.chars().any(char::is_uppercase) {
                exact
            } else {
                oracle
            };
            prop_assert_eq!(find_in_text(&text, &query), expected);
        }
    }
}
