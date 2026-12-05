//! Page-name search over [`PageMeta`].
//!
//! The ranking itself is [`outl_md::search::rank_pages`], the one owner of
//! "which pages answer this query" (every word, any order, case-insensitive).
//! This module only adapts `PageMeta` to it, so the desktop and mobile
//! switchers and the `@` autocomplete cannot grow a scorer of their own.

use outl_md::search::{PageNamed, PageNames};

use crate::page::PageMeta;

/// Most results a page-name search returns, so a floating list stays cheap
/// to render.
pub const PAGE_SEARCH_LIMIT: usize = 25;

impl PageNamed for PageMeta {
    fn page_names(&self) -> PageNames<'_> {
        PageNames {
            title: &self.title,
            slug: &self.slug,
            aliases: &self.aliases,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{list_all, open_or_create, PageKind};
    use outl_core::hlc::HlcGenerator;
    use outl_core::id::ActorId;
    use outl_core::workspace::Workspace;
    use outl_md::search::{rank_pages, SearchQuery};

    #[test]
    fn rank_pages_over_page_metas_matches_terms_in_any_order() {
        let actor = ActorId::new();
        let mut w = Workspace::open_in_memory(actor).unwrap();
        let hlc = HlcGenerator::new(actor);
        open_or_create(&mut w, &hlc, "trip-2024", "Trip 2024", PageKind::Page).unwrap();
        open_or_create(&mut w, &hlc, "other", "Other", PageKind::Page).unwrap();

        let q = SearchQuery::new("2024 TRIP").unwrap();
        let hits = rank_pages(list_all(&w), &q, PAGE_SEARCH_LIMIT);
        let slugs: Vec<&str> = hits.iter().map(|p| p.slug.as_str()).collect();
        assert_eq!(slugs, ["trip-2024"]);
    }
}
