//! Refs written inside a property value: how a client draws them, and
//! which page-level keys carry them.
//!
//! A value is not block text. Only `[[ref]]` / `![[ref]]` is live in it
//! (the rule of `crate::backlinks_keys::mentions_of`), so everything else,
//! `#tag` included, stays literal source text. What looks like a link is
//! exactly what counts as a backlink.

use std::collections::BTreeMap;

use outl_md::inline::InlineTok;
use outl_md::InlineToken;

use crate::page::{ALIAS_KEY, TITLE_KEY};
use crate::template::FROM_TEMPLATE_KEY;
use crate::tree::{is_page_model_key, sort_in_presentation_order};

/// `value` as `Plain` runs and `Ref`s, or `None` when it holds no ref.
///
/// The `!` of a page embed stays in the plain run before its ref.
pub fn property_value_tokens(value: &str) -> Option<Vec<InlineToken>> {
    if !value.contains("[[") {
        return None;
    }
    let mut names = Vec::new();
    collect_ref_names(&outl_md::inline::tokenize(value), &mut names);
    if names.is_empty() {
        return None;
    }
    let plain = |text: &str| InlineToken::Plain {
        value: text.to_string(),
    };
    let mut out = Vec::new();
    let mut done = 0;
    for name in names {
        // Every name borrows from `value`, so its offset is where it sits.
        let at = name.as_ptr() as usize - value.as_ptr() as usize;
        let (start, end) = (at - "[[".len(), at + name.len() + "]]".len());
        if start > done {
            out.push(plain(&value[done..start]));
        }
        out.push(InlineToken::Ref {
            value: name.to_string(),
        });
        done = end;
    }
    if done < value.len() {
        out.push(plain(&value[done..]));
    }
    Some(out)
}

/// Exhaustive like `crate::mentions`' walk: a new wrapper variant must say
/// whether a ref inside it is live.
fn collect_ref_names<'a>(toks: &[InlineTok<'a>], out: &mut Vec<&'a str>) {
    for tok in toks {
        match tok {
            InlineTok::PageRef { name } | InlineTok::PageEmbed { name } => out.push(name),
            InlineTok::Bold { inner }
            | InlineTok::Italic { inner, .. }
            | InlineTok::Strike { inner }
            | InlineTok::Highlight { inner } => collect_ref_names(inner, out),
            InlineTok::Plain(_)
            | InlineTok::Tag { .. }
            | InlineTok::Code { .. }
            | InlineTok::Link { .. }
            | InlineTok::Autolink { .. }
            | InlineTok::Image { .. }
            | InlineTok::BlockRef { .. }
            | InlineTok::Embed { .. }
            | InlineTok::Emoji { .. } => {}
        }
    }
}

/// [`property_value_tokens`] for every value of `props` that holds a ref,
/// keyed by the value: the tokens depend on nothing else, so two keys (or a
/// repeated key) cannot collide.
pub fn property_tokens(props: &[(String, String)]) -> BTreeMap<String, Vec<InlineToken>> {
    props
        .iter()
        .filter_map(|(_, value)| Some((value.clone(), property_value_tokens(value)?)))
        .collect()
}

/// Whether a `[[ref]]` under this **page-level** key is a link.
///
/// Page-model keys are not the user's text. `title` and `alias` are names
/// the page answers to, where `[[Smith, John]]` is comma escaping and not a
/// link: respelling it would drop the redirect a merge just wrote.
/// `from-template` holds a slug.
pub(crate) fn is_page_link_key(key: &str) -> bool {
    !(is_page_model_key(key) || key == TITLE_KEY || key == ALIAS_KEY || key == FROM_TEMPLATE_KEY)
}

/// The page-level properties that hold a ref, in presentation order.
pub(crate) fn page_props_with_refs(props: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = props
        .iter()
        .filter(|(key, value)| is_page_link_key(key) && property_value_tokens(value).is_some())
        .cloned()
        .collect();
    sort_in_presentation_order(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(value: &str) -> Vec<String> {
        property_value_tokens(value)
            .unwrap_or_default()
            .into_iter()
            .map(|t| match t {
                InlineToken::Plain { value } => value,
                InlineToken::Ref { value } => format!("<{value}>"),
                other => panic!("unexpected token {other:?}"),
            })
            .collect()
    }

    #[test]
    fn only_refs_are_live() {
        assert_eq!(
            shape("by [[Ana]], #red ![[Bo]]"),
            ["by ", "<Ana>", ", #red !", "<Bo>"]
        );
        assert_eq!(shape("**[[Ana]]**"), ["**", "<Ana>", "**"]);
        assert_eq!(shape("`[[x]]` [[x]]"), ["`[[x]]` ", "<x>"]);
    }

    #[test]
    fn a_value_without_a_ref_has_no_tokens() {
        for value in ["", "#tag", "`[[x]]`", "[[open"] {
            assert_eq!(property_value_tokens(value), None, "{value}");
        }
    }
}
