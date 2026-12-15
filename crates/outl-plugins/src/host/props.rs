//! Which property keys a plugin may write, and what a key or value may look
//! like.
//!
//! A property is a line in the user's `.md` (`key:: value`), so the checks here
//! are the ones that keep a plugin from corrupting the file or from forging a
//! fact outl keeps for itself: the page model's book-keeping, the synced
//! backlinks view, template provenance and the code-block result hash.

use outl_actions::tree::is_page_model_key;

/// Prefix family of the synced backlinks view (filter + order).
const BACKLINKS_PREFIX: &str = "outl-backlinks-";
/// Prefix family of the section fold flags.
const SECTION_FOLD_PREFIX: &str = "outl-section-fold-";
/// Written by `outl_actions::template` to trace a template instance.
const FROM_TEMPLATE_KEY: &str = outl_actions::template::FROM_TEMPLATE_KEY;
/// Written by `outl-exec` on a code-block result (`outl_exec::result_block`).
/// Inlined: this crate does not depend on `outl-exec`.
const SOURCE_HASH_KEY: &str = "source-hash";

/// Whether `key` is one outl keeps for itself, so a plugin may neither write
/// nor clear it. Compared case-insensitively: the `.md` dialect treats
/// `Page-Slug::` and `page-slug::` as one property.
pub(crate) fn is_reserved_prop_key(key: &str) -> bool {
    let k = key.trim().to_ascii_lowercase();
    is_page_model_key(&k)
        || k.starts_with(BACKLINKS_PREFIX)
        || k.starts_with(SECTION_FOLD_PREFIX)
        || k == FROM_TEMPLATE_KEY
        || k == SOURCE_HASH_KEY
}

/// Validate a `SetProp` key and value, returning the refusal text.
///
/// A key is letters, digits, `_` and `-` only, which is narrower than what the
/// `.md` dialect reads back (a `.`, `/`, `:` or a non-ASCII letter all parse
/// somewhere, and not always as the key the plugin wrote). Reading keys outside
/// that set still works; only writing is restricted. A value is one line,
/// because a newline would start a second `.md` line the parser reads as
/// something else.
pub(crate) fn check_key_value(key: &str, value: Option<&str>) -> Result<(), String> {
    let k = key.trim();
    if k.is_empty() {
        return Err("property key must not be empty".into());
    }
    if !k
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(format!(
            "property key `{k}` must be letters, digits, `_` or `-`"
        ));
    }
    if is_reserved_prop_key(k) {
        return Err(format!("property key `{k}` is reserved by outl"));
    }
    if let Some(v) = value {
        if v.contains(['\n', '\r']) {
            return Err(format!("value of property `{k}` must be a single line"));
        }
    }
    Ok(())
}

/// Properties of a block or page as the snapshot shows them: reserved and
/// structured (`List`) values dropped. One predicate shared by the snapshot
/// builder so what a plugin reads matches what it may write.
pub(crate) fn snapshot_value(key: &str, value: &outl_core::property::PropValue) -> Option<String> {
    use outl_core::property::PropValue;
    if is_reserved_prop_key(key) {
        return None;
    }
    match value {
        PropValue::Text(s) | PropValue::PageRef(s) | PropValue::Tag(s) => Some(s.clone()),
        PropValue::List(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reserved_family_is_refused() {
        for k in [
            "page-slug",
            "page-kind",
            "page-source",
            "page-frontmatter",
            "outl-backlinks-filter",
            "outl-backlinks-order",
            "outl-section-fold-backlinks",
            "from-template",
            "source-hash",
            "Page-Slug",
        ] {
            assert!(is_reserved_prop_key(k), "{k} must be reserved");
        }
        assert!(!is_reserved_prop_key("url"));
        assert!(!is_reserved_prop_key("type"));
    }

    #[test]
    fn keys_and_values_that_would_corrupt_the_md_are_refused() {
        assert!(check_key_value("", Some("x")).is_err());
        assert!(check_key_value("a::b", Some("x")).is_err());
        assert!(check_key_value("a b", Some("x")).is_err());
        assert!(check_key_value("a", Some("x\ny")).is_err());
        assert!(check_key_value("a", Some("x\r")).is_err());
        assert!(check_key_value("a\nb", Some("x")).is_err());
        assert!(check_key_value("a", None).is_ok());
        assert!(check_key_value("a", Some("x")).is_ok());
    }

    #[test]
    fn a_key_outside_letters_digits_underscore_and_dash_is_refused() {
        for k in [
            "a.b", "a/b", "título", "a:b", "a b", "a;b", "a=b", "[x]", "😀",
        ] {
            let err = check_key_value(k, Some("x")).unwrap_err();
            assert!(err.contains("letters, digits"), "{k}: {err}");
        }
        for k in ["count", "read_at", "my-key", "K2", " padded "] {
            assert!(check_key_value(k, Some("x")).is_ok(), "{k}");
        }
    }

    #[test]
    fn the_charset_check_does_not_hide_the_reserved_refusal() {
        let err = check_key_value("page-slug", Some("x")).unwrap_err();
        assert!(err.contains("reserved"), "{err}");
    }
}
