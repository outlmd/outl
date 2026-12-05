//! The single owner of "does this text match a search query, and how well".
//!
//! Every search surface wraps this module: block search, page search, person
//! search, the query DSL `text:`, the plugin `textContains` and registry
//! search, the TUI template picker.
//! `@outl/shared/search` is its declared TS mirror (the matching half only),
//! pinned by `tests/fixtures/search_cases.json`.
//!
//! The rules, in one place:
//!
//! - Matching ignores case: the query and the haystack are both lowercased
//!   with `str::to_lowercase`, never case-folded (`ß` stays `ß`).
//! - A query is split on Unicode whitespace into terms.
//!   Every term must occur in the haystack, in any order.
//! - A query that occurs as one contiguous phrase ranks above one whose terms
//!   are scattered.

use std::borrow::Cow;

use crate::index::PageEntry;

/// Lowercase `s` for matching, borrowing when it is already lowercase.
///
/// Uses `str::to_lowercase` (not a per-char map) so final-sigma handling
/// agrees with the block index's pre-folded text.
pub fn fold(s: &str) -> Cow<'_, str> {
    let unchanged = s.chars().all(|c| {
        let mut lower = c.to_lowercase();
        lower.next() == Some(c) && lower.next().is_none()
    });
    if unchanged {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(s.to_lowercase())
    }
}

/// How well a haystack matched.
/// The declaration order IS the ranking: `Exact` sorts first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    /// The haystack equals the whole phrase.
    Exact,
    /// The haystack starts with the whole phrase.
    Prefix,
    /// The whole phrase occurs somewhere after the start.
    Contains,
    /// Every term occurs, but not as one contiguous phrase.
    Scattered,
}

/// A match's quality: tier first, then position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rank {
    /// The match tier.
    pub tier: Tier,
    /// Byte offset into the folded haystack: of the phrase, or for
    /// `Scattered` of the earliest term.
    pub pos: usize,
}

/// A parsed search query: lowercased phrase plus its distinct terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    phrase: String,
    /// Distinct terms in the order the user typed them.
    terms: Vec<String>,
    /// The same terms, longest first: the most selective test runs first.
    check: Vec<String>,
}

impl SearchQuery {
    /// Parse `raw`; `None` when it is blank.
    pub fn new(raw: &str) -> Option<Self> {
        let lowered = raw.trim().to_lowercase();
        let tokens: Vec<&str> = lowered.split_whitespace().collect();
        if tokens.is_empty() {
            return None;
        }
        let phrase = tokens.join(" ");
        let mut terms: Vec<String> = Vec::with_capacity(tokens.len());
        for t in tokens {
            if !terms.iter().any(|x| x == t) {
                terms.push(t.to_owned());
            }
        }
        let mut check = terms.clone();
        check.sort_by_key(|t| std::cmp::Reverse(t.len()));
        Some(Self {
            phrase,
            terms,
            check,
        })
    }

    /// The lowercased query with inner whitespace normalized to single spaces.
    pub fn phrase(&self) -> &str {
        &self.phrase
    }

    /// Distinct lowercased terms, in the order typed.
    pub fn terms(&self) -> &[String] {
        &self.terms
    }

    /// Whether every term occurs in `folded` (already lowercased).
    pub fn matches(&self, folded: &str) -> bool {
        self.check.iter().all(|t| folded.contains(t.as_str()))
    }

    /// Whether every term occurs in at least one of `folded`.
    pub fn matches_any(&self, folded: &[&str]) -> bool {
        self.check
            .iter()
            .all(|t| folded.iter().any(|f| f.contains(t.as_str())))
    }

    /// Rank `folded` (already lowercased), or `None` when a term is missing.
    /// Terms are tested before the phrase, so a miss costs one scan.
    pub fn rank(&self, folded: &str) -> Option<Rank> {
        let mut first_pos = usize::MAX;
        for t in &self.check {
            first_pos = first_pos.min(folded.find(t.as_str())?);
        }
        let phrase_pos = if self.terms.len() == 1 && self.phrase == self.terms[0] {
            Some(first_pos)
        } else {
            folded.find(self.phrase.as_str())
        };
        Some(self.classify(folded, phrase_pos, first_pos))
    }

    /// Like [`rank`](Self::rank) over several fields: each term may sit in a
    /// different field, and the phrase tier is the best any single field gets.
    pub fn rank_any(&self, folded: &[&str]) -> Option<Rank> {
        let mut first_pos = usize::MAX;
        for t in &self.check {
            let best = folded.iter().filter_map(|f| f.find(t.as_str())).min()?;
            first_pos = first_pos.min(best);
        }
        let best_phrase = folded
            .iter()
            .filter_map(|f| {
                let pos = f.find(self.phrase.as_str())?;
                Some(self.classify(f, Some(pos), first_pos))
            })
            .min();
        Some(best_phrase.unwrap_or(Rank {
            tier: Tier::Scattered,
            pos: first_pos,
        }))
    }

    fn classify(&self, folded: &str, phrase_pos: Option<usize>, first_pos: usize) -> Rank {
        match phrase_pos {
            Some(0) if folded == self.phrase => Rank {
                tier: Tier::Exact,
                pos: 0,
            },
            Some(0) => Rank {
                tier: Tier::Prefix,
                pos: 0,
            },
            Some(pos) => Rank {
                tier: Tier::Contains,
                pos,
            },
            None => Rank {
                tier: Tier::Scattered,
                pos: first_pos,
            },
        }
    }
}

/// The names a page answers to.
pub struct PageNames<'a> {
    /// User-visible title.
    pub title: &'a str,
    /// Slug.
    pub slug: &'a str,
    /// `alias::` names.
    pub aliases: &'a [String],
}

/// Anything [`rank_pages`] can rank.
pub trait PageNamed {
    /// The title, slug and aliases to match against.
    fn page_names(&self) -> PageNames<'_>;
}

impl<T: PageNamed + ?Sized> PageNamed for &T {
    fn page_names(&self) -> PageNames<'_> {
        (**self).page_names()
    }
}

impl PageNamed for PageEntry {
    fn page_names(&self) -> PageNames<'_> {
        PageNames {
            title: &self.title,
            slug: &self.slug,
            aliases: &self.aliases,
        }
    }
}

/// Rank `pages` against `query` and keep the best `limit`.
///
/// Order is tier, then folded title (case-insensitive, like `browse_order`),
/// then slug.
/// `Rank::pos` is deliberately ignored, so single-term results keep the old
/// tier-then-title order.
pub fn rank_pages<T: PageNamed>(
    pages: impl IntoIterator<Item = T>,
    query: &SearchQuery,
    limit: usize,
) -> Vec<T> {
    let mut hits: Vec<(Tier, String, T)> = Vec::new();
    for page in pages {
        let names = page.page_names();
        let mut folded: Vec<Cow<str>> = Vec::with_capacity(2 + names.aliases.len());
        folded.push(fold(names.title));
        folded.push(fold(names.slug));
        folded.extend(names.aliases.iter().map(|a| fold(a)));
        let refs: Vec<&str> = folded.iter().map(|f| f.as_ref()).collect();
        let Some(rank) = query.rank_any(&refs) else {
            continue;
        };
        let title = folded.swap_remove(0).into_owned();
        hits.push((rank.tier, title, page));
    }
    hits.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.page_names().slug.cmp(b.2.page_names().slug))
    });
    hits.truncate(limit);
    hits.into_iter().map(|(_, _, p)| p).collect()
}
