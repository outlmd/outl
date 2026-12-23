//! Finding plain-text page names in a block: the single owner of "what is
//! an unlinked mention". The index and the link rewrite both ask it.

use std::collections::HashMap;
use std::ops::Range;

use aho_corasick::{AhoCorasick, MatchKind};
use outl_md::inline::{tokenize, InlineTok};
use tracing::warn;

use crate::link_rewrite::fence::prose_segments;
use crate::link_rewrite::offset_in;

/// Titles and aliases shorter than this never match: they would flood.
const MIN_NAME_CHARS: usize = 3;

/// A page answering to one pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Owner {
    /// Slug of the page the mention is about.
    pub(super) slug: String,
    /// The title or alias exactly as the page declares it.
    pub(super) name: String,
    /// Whether `name` came from `alias::`.
    pub(super) is_alias: bool,
}

/// One valid occurrence, as a byte range of the scanned text.
#[derive(Debug, Clone)]
pub(super) struct Mention {
    pub(super) range: Range<usize>,
    pattern: usize,
}

/// One case-insensitive automaton over every name.
#[derive(Debug, Clone, Default)]
pub(super) struct Matcher {
    automaton: Option<AhoCorasick>,
    owners: Vec<Vec<Owner>>,
}

impl Matcher {
    pub(super) fn new(names: impl IntoIterator<Item = Owner>) -> Self {
        let mut patterns: Vec<String> = Vec::new();
        let mut owners: Vec<Vec<Owner>> = Vec::new();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for owner in names {
            let name = owner.name.trim();
            if name.chars().count() < MIN_NAME_CHARS {
                continue;
            }
            let folded = fold(name).0;
            let at = *seen.entry(folded.clone()).or_insert_with(|| {
                patterns.push(folded);
                owners.push(Vec::new());
                owners.len() - 1
            });
            owners[at].push(owner);
        }
        if patterns.is_empty() {
            return Self::default();
        }
        // `Standard` is what allows overlapping search, so "Rust" and
        // "Rust Book" are both seen in "Rust Book".
        let automaton = AhoCorasick::builder()
            .match_kind(MatchKind::Standard)
            .build(&patterns)
            .map_err(|e| warn!("unlinked references: cannot build the matcher: {e}"))
            .ok();
        Self { automaton, owners }
    }

    pub(super) fn owners(&self, mention: &Mention) -> &[Owner] {
        &self.owners[mention.pattern]
    }

    /// Every valid mention in `text` (a block body), in document order.
    pub(super) fn mentions(&self, text: &str) -> Vec<Mention> {
        let Some(automaton) = &self.automaton else {
            return Vec::new();
        };
        let mut out = Vec::new();
        // Most blocks name no page: skip the tokenizer for them.
        if automaton.find(&fold(text).0).is_none() {
            return out;
        }
        for segment in prose_segments(text) {
            collect(&tokenize(segment), &mut |span| {
                scan_span(automaton, text, span, &mut out);
            });
        }
        out.sort_by_key(|m| (m.range.start, std::cmp::Reverse(m.range.end)));
        out
    }
}

/// DFS to the prose runs. Exhaustive on purpose, like `mentions::collect`:
/// a new `InlineTok` variant must say whether it holds prose.
fn collect<'a>(toks: &[InlineTok<'a>], visit: &mut dyn FnMut(&'a str)) {
    for tok in toks {
        match tok {
            InlineTok::Plain(span) => visit(span),
            InlineTok::Bold { inner }
            | InlineTok::Italic { inner, .. }
            | InlineTok::Strike { inner }
            | InlineTok::Highlight { inner } => collect(inner, visit),
            InlineTok::Code { .. }
            | InlineTok::PageRef { .. }
            | InlineTok::PageEmbed { .. }
            | InlineTok::Tag { .. }
            | InlineTok::Link { .. }
            | InlineTok::Autolink { .. }
            | InlineTok::Image { .. }
            | InlineTok::BlockRef { .. }
            | InlineTok::Embed { .. }
            | InlineTok::Emoji { .. } => {}
        }
    }
}

fn scan_span(automaton: &AhoCorasick, text: &str, span: &str, out: &mut Vec<Mention>) {
    let base = offset_in(text, span);
    let (folded, map) = fold(span);
    for found in automaton.find_overlapping_iter(&folded) {
        let Some(range) = original_range(map.as_deref(), found.start()..found.end()) else {
            continue;
        };
        let range = base + range.start..base + range.end;
        if stands_alone(text, &range) {
            out.push(Mention {
                range,
                pattern: found.pattern().as_usize(),
            });
        }
    }
}

/// Whole word, not a path segment, not inside a URL, and not glued to an
/// opener that would turn the rewritten `[[ ]]` into something else.
fn stands_alone(text: &str, range: &Range<usize>) -> bool {
    let before = &text[..range.start];
    let glued = |c: char| c.is_alphanumeric() || c == '/';
    if before
        .chars()
        .next_back()
        .is_some_and(|c| glued(c) || matches!(c, '#' | '[' | '!'))
        || text[range.end..].chars().next().is_some_and(glued)
    {
        return false;
    }
    let word_start = before
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    let word = text[word_start..range.start].to_ascii_lowercase();
    !word.contains("http://") && !word.contains("https://")
}

/// Lower-case `text` for matching. For non-ASCII text the second value
/// maps each folded byte that starts an original char to its offset
/// (`usize::MAX` elsewhere), since folding can change byte lengths.
fn fold(text: &str) -> (String, Option<Vec<usize>>) {
    if text.is_ascii() {
        return (text.to_ascii_lowercase(), None);
    }
    let mut folded = String::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len() + 1);
    for (at, c) in text.char_indices() {
        let start = folded.len();
        folded.extend(c.to_lowercase());
        map.resize(folded.len(), usize::MAX);
        map[start] = at;
    }
    map.push(text.len());
    (folded, Some(map))
}

/// `None` when the match starts or ends inside one char's expansion.
fn original_range(map: Option<&[usize]>, folded: Range<usize>) -> Option<Range<usize>> {
    let Some(map) = map else {
        return Some(folded);
    };
    let (start, end) = (map[folded.start], map[folded.end]);
    (start != usize::MAX && end != usize::MAX).then_some(start..end)
}
