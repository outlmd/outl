//! The two rules that decide **what a backlink is**: which keys a
//! block's text mentions, and which keys a page looks itself up
//! under.
//!
//! They live together, apart from the index that stores them, because
//! they are two halves of one agreement — a key emitted by
//! [`mentions_of`] that [`keys_for_page`] never asks for is a mention
//! nobody can find, and the reverse is a page that finds nothing. Read
//! one, read the other.
//!
//! [`crate::backlinks_index`] owns the storage and the traversal;
//! [`crate::backlinks::backlinks_for_page`] / `backlinks_for_target`
//! are thin lookups on top of a freshly built index. None of them
//! re-derive what counts as a mention, which is the drift that once
//! made self-references visible on one client and not another.

use std::collections::HashMap;

use outl_core::workspace::Workspace;

use crate::alias_conflicts::PageClaims;
use crate::mentions::extract_refs_and_tags;
use crate::page::PageMeta;

/// A key a block can be indexed under, mirroring the four channels the
/// old `TargetMatcher` matched on.
///
/// `Ref` is a literal `[[X]]` target (matched verbatim, like the old
/// `needle`); `Tag` is a `#tag` reduced to its slug form (so `#Avelino`
/// and page `avelino` meet); `Namespace` is an **ancestor** of a
/// namespaced mention (`#os/linux` also lands under `os`); `Call` /
/// `Provenance` are the two template channels (a ` ```call:<name> `
/// fence and a `from-template:: <slug>` property).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum TargetKey {
    /// Literal `[[X]]` target.
    Ref(String),
    /// `#tag` reduced via `slugify`.
    Tag(String),
    /// A proper ancestor of a namespaced `#tag` / `[[ref]]`, reduced
    /// via `slugify` — the channel that makes `#os/linux` show up on
    /// the `os` page.
    ///
    /// Kept **separate** from `Tag` rather than folded into it, so the
    /// two questions stay answerable apart: "who tagged exactly `#os`"
    /// and "who tagged anything under `os`". Folding them would also
    /// make a namespace's own page a hit for itself the moment a
    /// deeper page mentions it.
    Namespace(String),
    /// ` ```call:<name> ` fence invocation name.
    Call(String),
    /// `from-template:: <slug>` provenance slug.
    Provenance(String),
}

/// Every key a block mentions — the single source of truth for "does
/// this block reference something".
///
/// `[[X]]` targets and `#tag`s both come out of **one** walk over the
/// inline token tree ([`extract_refs_and_tags`]), so a code span is
/// inert for both and `#avelino-foo` doesn't reduce to `avelino`; they
/// used to be read by two different rules, and one `` `code` `` span
/// then produced two opposite verdicts inside a single block. The
/// callable channel reads the fence invocation name from the text.
///
/// `props` are the block's `key:: value` properties. The workspace build
/// reads them off the tree and the from-disk build off the parsed `.md`,
/// so this one function stays the sole owner of "what counts as a
/// mention" regardless of source. A value is scanned for `[[ref]]` only,
/// **never** for `#tag` (`color:: #ff0000` is a colour, not a tag), and
/// only when it holds `[[` at all. `from-template::` is the exception: its
/// value is a slug, read as the provenance channel and never as a ref.
pub(crate) fn mentions_of(text: &str, props: &[(String, String)]) -> Vec<TargetKey> {
    let mut keys: Vec<TargetKey> = Vec::new();
    let mut from_template: Option<&String> = None;
    let (refs, tags) = extract_refs_and_tags(text);
    // Every mention also claims its namespace ancestors, from both
    // channels: `#os/linux` and `[[os/linux]]` are each a mention of
    // `os` too. Derived from the mention's **spelling**, because that
    // is where the `/` survives — the slug folds it to `-` (see
    // [`crate::namespace`]).
    let mut push = |key: TargetKey, name: &str| {
        // The flat mention is the overwhelmingly common case and has no
        // ancestors, so skip the two allocations `ancestors` would make
        // to tell us that. This runs per mention on the O(blocks) build.
        if name.contains('/') {
            for anc in crate::namespace::ancestors(name) {
                keys.push(TargetKey::Namespace(outl_md::slug::slugify(&anc)));
            }
        }
        keys.push(key);
    };
    for r in &refs {
        push(TargetKey::Ref(r.clone()), r);
    }
    for t in &tags {
        push(TargetKey::Tag(outl_md::slug::slugify(t)), t);
    }
    for (key, value) in props {
        if key == crate::template::FROM_TEMPLATE_KEY {
            from_template = Some(value);
        } else if value.contains("[[") {
            for r in crate::mentions::extract_refs(value) {
                push(TargetKey::Ref(r.clone()), &r);
            }
        }
    }
    if let Some(name) = crate::template::call_target_name(text) {
        keys.push(TargetKey::Call(name));
    }
    if let Some(slug) = from_template {
        keys.push(TargetKey::Provenance(slug.clone()));
    }
    keys
}

/// The keys a page looks itself up under — the lookup-side mirror of
/// [`mentions_of`], matching what `backlinks_for_page` used to scan for.
///
/// For each target string (slug, title, every `alias::` name, and the
/// `@`-alias forms for a person page) the page is found under both the
/// literal `Ref` and the `Tag` slug, exactly like the old
/// `TargetMatcher::refs`. A template page additionally looks itself
/// up under its callable name and its own slug (provenance).
///
/// An alias that another live page already names is **not** a key for
/// this page: navigation sends that name to the other page (titles win
/// over aliases), so the backlinks must too. `claims` answers that, and
/// it covers the `@`-prefixed person forms because they are derived from
/// the same surviving alias list.
pub(crate) fn keys_for_page(
    workspace: &Workspace,
    meta: &PageMeta,
    claims: &PageClaims,
) -> Vec<TargetKey> {
    let mut keys = name_keys_for_page(meta, claims);
    if let Some(name) = template_name_of(workspace, meta) {
        keys.push(TargetKey::Call(name));
        keys.push(TargetKey::Provenance(meta.slug.clone()));
    }
    keys
}

/// [`keys_for_page`] without the template arm: every key the page
/// answers to **by name** (slug, title, live aliases, the `@` person
/// forms and the two namespace roots).
///
/// Split out because it needs no `Workspace`. The template arm asks the
/// tree whether the page carries `template::`, which is a
/// `find_by_slug` per page; the page graph folds every page at once and
/// must not pay that, nor force a lazy vault to load (#179). The graph
/// and the backlinks panel still match by one rule, because this *is*
/// the rule and `keys_for_page` only adds to it.
pub(crate) fn name_keys_for_page(meta: &PageMeta, claims: &PageClaims) -> Vec<TargetKey> {
    let aliases: Vec<&String> = claims.live_aliases(meta).collect();
    let mut keys: Vec<TargetKey> = Vec::new();
    let mut add_target = |t: &str| {
        keys.push(TargetKey::Ref(t.to_string()));
        keys.push(TargetKey::Tag(outl_md::slug::slugify(t)));
    };
    add_target(&meta.slug);
    if meta.title != meta.slug {
        add_target(&meta.title);
    }
    for alias in &aliases {
        add_target(alias);
    }
    if meta.page_type.as_deref() == Some(crate::person::PERSON_TYPE) {
        add_target(&format!("@{}", meta.slug));
        if meta.title != meta.slug {
            add_target(&format!("@{}", meta.title));
        }
        for alias in &aliases {
            add_target(&format!("@{}", alias));
        }
    }
    // A page is also the namespace root of everything nested under it:
    // `os` collects `#os/linux` and `[[os/linux/debian]]`. Looked up on
    // the page's own slug, which is the fold both sides agree on.
    keys.push(TargetKey::Namespace(meta.slug.clone()));
    if meta.title != meta.slug {
        keys.push(TargetKey::Namespace(outl_md::slug::slugify(&meta.title)));
    }
    keys
}

/// `Ref` / `Tag` key -> the indices (into `pages`) of the pages answering
/// to it, built once.
///
/// Several pages can answer to one key (`#foo` reaches both the page
/// titled "Foo" and the page slugged `foo`), the same way the backlinks
/// panel shows that block on both. The one owner of "which pages answer
/// to a mention key": the page graph and the backlinks filter both ask it,
/// so a block cannot be an edge to a page the filter says it does not name.
pub(crate) fn name_key_table(
    pages: &[&PageMeta],
    claims: &PageClaims,
) -> HashMap<TargetKey, Vec<u32>> {
    crate::scan_count::note_name_table_build();
    let mut targets: HashMap<TargetKey, Vec<u32>> = HashMap::new();
    for (meta, i) in pages.iter().zip(0u32..) {
        for key in name_keys_for_page(meta, claims) {
            if !matches!(key, TargetKey::Ref(_) | TargetKey::Tag(_)) {
                continue;
            }
            let slot = targets.entry(key).or_default();
            if !slot.contains(&i) {
                slot.push(i);
            }
        }
    }
    targets
}

/// The template invocation name of `meta`'s page, when it is a template
/// (has a non-empty `template::` property).
fn template_name_of(workspace: &Workspace, meta: &PageMeta) -> Option<String> {
    let id = crate::page::find_by_slug(workspace, &meta.slug)?;
    let name = crate::page::read_text_prop(workspace, id, crate::template::TEMPLATE_KEY)?;
    (!name.trim().is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{find_by_slug, open_or_create, page_meta, set_property, PageKind};
    use outl_core::hlc::HlcGenerator;
    use outl_core::id::ActorId;
    use outl_core::property::PropValue;
    use std::collections::HashSet;

    fn set(keys: Vec<TargetKey>) -> HashSet<TargetKey> {
        keys.into_iter().collect()
    }

    /// The page graph matches by `name_keys_for_page`, the backlinks panel
    /// by `keys_for_page`. They are one rule only while the second is the
    /// first plus the template arm, so pin exactly that, for a plain page,
    /// a person with aliases and a template.
    #[test]
    fn keys_for_page_is_the_name_keys_plus_the_template_arm() {
        let actor = ActorId::new();
        let hlc = HlcGenerator::new(actor);
        let mut w = Workspace::open_in_memory(actor).unwrap();
        open_or_create(&mut w, &hlc, "plain", "Plain Page", PageKind::Page).unwrap();
        let ana = open_or_create(&mut w, &hlc, "ana", "Ana", PageKind::Page).unwrap();
        set_property(
            &mut w,
            &hlc,
            ana,
            crate::person::TYPE_KEY,
            Some(PropValue::Text("person".into())),
        )
        .unwrap();
        set_property(
            &mut w,
            &hlc,
            ana,
            crate::page::ALIAS_KEY,
            Some(PropValue::Text("Aninha, os/linux".into())),
        )
        .unwrap();
        let tpl = open_or_create(&mut w, &hlc, "weekly", "Weekly", PageKind::Page).unwrap();
        set_property(
            &mut w,
            &hlc,
            tpl,
            crate::template::TEMPLATE_KEY,
            Some(PropValue::Text("weekly".into())),
        )
        .unwrap();

        let metas: Vec<PageMeta> = ["plain", "ana", "weekly"]
            .iter()
            .map(|s| page_meta(&w, find_by_slug(&w, s).unwrap()).unwrap())
            .collect();
        let claims = PageClaims::from_metas(&metas);
        for meta in &metas {
            let full = set(keys_for_page(&w, meta, &claims));
            let mut expected = set(name_keys_for_page(meta, &claims));
            if meta.slug == "weekly" {
                expected.insert(TargetKey::Call("weekly".into()));
                expected.insert(TargetKey::Provenance("weekly".into()));
            }
            assert_eq!(full, expected, "key set drifted for {:?}", meta.slug);
            assert!(
                !name_keys_for_page(meta, &claims)
                    .iter()
                    .any(|k| matches!(k, TargetKey::Call(_) | TargetKey::Provenance(_))),
                "the name keys must carry no template channel",
            );
        }
        // Not vacuous: the person forms and the alias reached the set.
        let ana_keys = set(name_keys_for_page(&metas[1], &claims));
        assert!(ana_keys.contains(&TargetKey::Ref("@ana".into())));
        assert!(ana_keys.contains(&TargetKey::Ref("Aninha".into())));
    }
}

#[cfg(test)]
mod property_value_tests {
    use super::*;

    fn props(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn property_value_link_is_a_backlink() {
        let p = props(&[("scheduled", "[[2026-12-20]]")]);
        assert_eq!(
            mentions_of("buy milk", &p),
            vec![TargetKey::Ref("2026-12-20".into())]
        );
    }

    #[test]
    fn property_value_tag_is_not_a_backlink() {
        let p = props(&[("color", "#ff0000"), ("tags", "#a")]);
        assert!(mentions_of("paint", &p).is_empty());
    }

    #[test]
    fn property_value_with_unbalanced_link_is_ignored() {
        let p = props(&[
            ("scheduled", "[[2026-12-20"),
            ("due", "[[]]"),
            ("x", "]] [["),
        ]);
        assert!(mentions_of("t", &p).is_empty());
    }

    #[test]
    fn property_value_namespaced_link_also_claims_its_ancestor() {
        let p = props(&[("area", "[[os/linux]]")]);
        let keys = mentions_of("t", &p);
        assert!(keys.contains(&TargetKey::Ref("os/linux".into())));
        assert!(keys.contains(&TargetKey::Namespace("os".into())));
    }

    #[test]
    fn from_template_stays_a_provenance_key_only() {
        let p = props(&[("from-template", "[[weekly]]")]);
        let keys = mentions_of("t", &p);
        assert_eq!(keys, vec![TargetKey::Provenance("[[weekly]]".into())]);
    }
}
