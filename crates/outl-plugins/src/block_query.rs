//! The `{ page?, todo?, textContains? }` filter behind `ctx.blocks.query`.

use outl_md::search::{fold, SearchQuery};
use serde_json::Value;

use crate::model::BlockView;

/// Apply a `{ page?, todo?, textContains? }` filter to a block.
///
/// `text` is the parsed `textContains`, built once per query by the caller:
/// every word must occur in the block text, in any order, ignoring case.
/// `None` (absent or blank) matches every block.
/// `page` and `todo` run first because they are cheap string compares.
pub(crate) fn block_matches(b: &BlockView, filter: &Value, text: Option<&SearchQuery>) -> bool {
    if let Some(page) = filter.get("page").and_then(Value::as_str) {
        if b.page != page {
            return false;
        }
    }
    if let Some(todo) = filter.get("todo").and_then(Value::as_str) {
        if b.todo.as_deref() != Some(todo) {
            return false;
        }
    }
    text.is_none_or(|q| q.matches(&fold(&b.text)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn block(text: &str, page: &str, todo: Option<&str>) -> BlockView {
        BlockView {
            id: "b".into(),
            text: text.into(),
            todo: todo.map(Into::into),
            parent: None,
            page: page.into(),
            props: Default::default(),
        }
    }

    fn hit(b: &BlockView, filter: Value) -> bool {
        let q = filter
            .get("textContains")
            .and_then(Value::as_str)
            .and_then(SearchQuery::new);
        block_matches(b, &filter, q.as_ref())
    }

    #[test]
    fn text_contains_ignores_case() {
        let b = block("Ship termA", "p", None);
        assert!(hit(&b, json!({"textContains": "terma"})));
    }

    #[test]
    fn text_contains_matches_words_in_any_order() {
        let b = block("TermA TermB TermC", "p", None);
        assert!(hit(&b, json!({"textContains": "termc terma"})));
    }

    #[test]
    fn text_contains_requires_every_word() {
        let b = block("TermA TermB", "p", None);
        assert!(!hit(&b, json!({"textContains": "terma termz"})));
    }

    #[test]
    fn blank_text_contains_matches_every_block() {
        let b = block("anything", "p", None);
        assert!(hit(&b, json!({"textContains": ""})));
        assert!(hit(&b, json!({"textContains": "   "})));
        assert!(hit(&b, json!({})));
    }

    #[test]
    fn page_and_todo_filters_are_unchanged() {
        let b = block("x", "home", Some("TODO"));
        assert!(hit(&b, json!({"page": "home", "todo": "TODO"})));
        assert!(!hit(&b, json!({"page": "other"})));
        assert!(!hit(&b, json!({"todo": "DONE"})));
        assert!(!hit(&b, json!({"page": "home", "textContains": "zzz"})));
    }
}
