//! ENML (XHTML) into a small tree.

use quick_xml::escape::{resolve_html5_entity, resolve_predefined_entity, unescape_with};
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::Reader;

/// Nesting past this is flattened into its ancestor, so a hostile note
/// cannot overflow the stack of the recursive converter.
const MAX_DEPTH: usize = 64;

#[derive(Debug)]
pub(super) enum Node {
    Element(Element),
    Text(String),
}

#[derive(Debug, Default)]
pub(super) struct Element {
    pub tag: String,
    attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// The same element and attributes, with nothing inside.
    pub fn without_children(&self) -> Element {
        Element {
            tag: self.tag.clone(),
            attrs: self.attrs.clone(),
            children: Vec::new(),
        }
    }

    /// Whether the `style` attribute declares `key:value`.
    pub fn has_style(&self, declaration: &str) -> bool {
        self.attr("style").is_some_and(|style| {
            let packed: String = style.chars().filter(|c| !c.is_whitespace()).collect();
            packed.to_ascii_lowercase().contains(declaration)
        })
    }
}

fn resolve(entity: &str) -> Option<&'static str> {
    resolve_predefined_entity(entity).or_else(|| resolve_html5_entity(entity))
}

/// Append what `&…;` stands for, or the reference itself when unknown.
pub(super) fn push_entity(out: &mut String, entity: &BytesRef<'_>) {
    if let Ok(Some(ch)) = entity.resolve_char_ref() {
        out.push(ch);
    } else if let Some(value) = resolve(entity) {
        out.push_str(value);
    } else {
        out.push('&');
        out.push_str(entity);
        out.push(';');
    }
}

fn element(start: &BytesStart<'_>) -> Element {
    let attrs = start
        .attributes()
        .with_checks(false)
        .flatten()
        .map(|a| {
            let value = unescape_with(&a.value, resolve)
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| a.value.to_string());
            (a.key.0.to_ascii_lowercase(), value)
        })
        .collect();
    Element {
        tag: start.name().0.to_ascii_lowercase(),
        attrs,
        children: Vec::new(),
    }
}

fn push_text(parent: &mut Element, text: &str) {
    match parent.children.last_mut() {
        Some(Node::Text(t)) => t.push_str(text),
        _ => parent.children.push(Node::Text(text.to_string())),
    }
}

/// Parse an ENML document. The returned element is a synthetic root.
pub(super) fn parse(enml: &str) -> Result<Element, String> {
    let mut reader = Reader::from_str(enml.trim_start_matches('\u{feff}').trim());
    reader.config_mut().allow_dangling_amp = true;
    let mut stack = vec![Element::default()];
    let mut flattened = 0usize;
    loop {
        let event = reader.read_event().map_err(|e| e.to_string())?;
        let full = flattened > 0 || stack.len() >= MAX_DEPTH;
        let Some(top) = stack.last_mut() else {
            return Err("unbalanced markup".to_string());
        };
        match event {
            Event::Start(_) if full => flattened += 1,
            Event::Start(e) => stack.push(element(&e)),
            Event::Empty(e) => top.children.push(Node::Element(element(&e))),
            Event::End(_) if flattened > 0 => flattened -= 1,
            Event::End(_) => {
                let done = stack.pop().unwrap_or_default();
                match stack.last_mut() {
                    Some(parent) => parent.children.push(Node::Element(done)),
                    None => return Err("unbalanced markup".to_string()),
                }
            }
            Event::Text(e) => push_text(top, &e.xml10_content()),
            Event::CData(e) => push_text(top, &e.xml10_content()),
            Event::GeneralRef(e) => {
                let mut text = String::new();
                push_entity(&mut text, &e);
                push_text(top, &text);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    match stack.pop() {
        Some(root) if stack.is_empty() => Ok(root),
        _ => Err("unclosed element".to_string()),
    }
}
