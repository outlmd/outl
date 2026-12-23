//! Turning one unlinked mention into a `[[link]]`.

use std::ops::Range;

use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use super::matcher::{Matcher, Owner};
use crate::alias_conflicts::PageClaims;
use crate::backlinks_keys::{keys_for_page, mentions_of, TargetKey};
use crate::block::edit_text;
use crate::error::ActionError;
use crate::link_rewrite::{slug_ladder_hit, spell_ref, PageNames, RefForm};
use crate::outline::prop_value_to_string;
use crate::page::{find_by_slug, list_all, PageMeta, SLUG_KEY};
use crate::todo::split_todo;

/// Rewrite the first unlinked mention of `meta`'s page in `text` (raw
/// block text, task marker included) into `[[…]]`. `None` when there is
/// none.
///
/// `aliases` are the page's live aliases. A title mention is spelled with
/// the canonical title, an alias mention with the alias as declared, since
/// backlinks match `[[ref]]` verbatim. `resolves_to_other` answers whether
/// navigation would send a name to another page, in which case the slug is
/// written instead.
pub fn rewrite_unlinked_mention(
    text: &str,
    meta: &PageMeta,
    aliases: &[String],
    resolves_to_other: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let (_, body) = split_todo(text);
    let owner = |name: &String, is_alias| Owner {
        slug: meta.slug.clone(),
        name: name.clone(),
        is_alias,
    };
    let matcher = Matcher::new(
        std::iter::once(owner(&meta.title, false)).chain(aliases.iter().map(|a| owner(a, true))),
    );
    let prefix = text.len() - body.len();
    matcher.mentions(body).into_iter().find_map(|mention| {
        let owner = matcher.owners(&mention).first()?;
        let name = if resolves_to_other(&owner.name) {
            &meta.slug
        } else if owner.is_alias {
            &owner.name
        } else {
            &meta.title
        };
        let range: Range<usize> = prefix + mention.range.start..prefix + mention.range.end;
        splice(text, range, name, &meta.slug)
    })
}

/// `text` with `range` replaced by a ref to `name` (or `slug`), only when
/// the result really tokenizes back as that link.
fn splice(text: &str, range: Range<usize>, name: &str, slug: &str) -> Option<String> {
    let names = PageNames {
        slug: slug.to_string(),
        title: name.to_string(),
        person: false,
    };
    let spelled = spell_ref(&names, false, RefForm::Link)?;
    let inner = spelled.strip_prefix("[[")?.strip_suffix("]]")?;
    let mut out = text.to_string();
    out.replace_range(range, &spelled);
    crate::mentions::extract_refs(&out)
        .iter()
        .any(|r| r == inner)
        .then_some(out)
}

/// Link the first unlinked mention of `meta`'s page inside `block`, as one
/// `Op::Edit`. Returns the new text.
///
/// `Ok(None)` when the block has no such mention, belongs to the page
/// itself, or already links it. Projects nothing: the caller must first
/// refuse a `.md` that is ahead of the log, since the edit is computed
/// from the logged text, and then commit through [`crate::commit_page`].
pub fn link_unlinked_mention(
    workspace: &mut Workspace,
    hlc: &HlcGenerator,
    block: NodeId,
    meta: &PageMeta,
) -> Result<Option<String>, ActionError> {
    if !crate::tree::is_live(workspace, block) {
        return Err(ActionError::NotInTree(block.to_string()));
    }
    let target = find_by_slug(workspace, &meta.slug);
    if workspace.tree().property(block, SLUG_KEY).is_some()
        || crate::tree::enclosing_page_id(workspace, block) == target
    {
        return Ok(None);
    }
    let pages = list_all(workspace);
    let claims = PageClaims::from_metas(&pages);
    let text = workspace.block_text(block).unwrap_or_default();

    let properties =
        crate::tree::group_properties_of(workspace, &[block], |v| Some(prop_value_to_string(v)));
    let props = properties.get(&block).map_or(&[][..], Vec::as_slice);
    let keys = keys_for_page(workspace, meta, &claims);
    let already_linked = mentions_of(&text, props)
        .iter()
        .any(|k| !matches!(k, TargetKey::Namespace(_)) && keys.contains(k));
    if already_linked {
        return Ok(None);
    }

    let aliases: Vec<String> = claims.live_aliases(meta).cloned().collect();
    let resolves_to_other =
        |name: &str| slug_ladder_hit(workspace, name).is_some_and(|id| Some(id) != target);
    let Some(new_text) = rewrite_unlinked_mention(&text, meta, &aliases, &resolves_to_other) else {
        return Ok(None);
    };
    edit_text(workspace, hlc, block, &new_text)?;
    Ok(Some(new_text))
}
