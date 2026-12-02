//! Runs `tests/fixtures/find_cases.json`, the file
//! `@outl/shared/find` runs too. This side owns the rule, so a case that
//! fails here is a fixture that is wrong; one that fails only on the
//! TypeScript side is a mirror that drifted.

use serde_json::Value;

use super::{find_in_outline, find_in_text, landing_index, FindMatch};
use crate::OutlineNode;

const CASES: &str = include_str!("../../tests/fixtures/find_cases.json");

fn cases(kind: &str) -> Vec<Value> {
    let all: Value = serde_json::from_str(CASES).expect("find_cases.json parses");
    let list = all[kind].as_array().expect("a case list").clone();
    assert!(!list.is_empty(), "no `{kind}` cases");
    list
}

fn num(v: &Value) -> usize {
    usize::try_from(v.as_u64().expect("a non-negative integer")).expect("fits usize")
}

fn pair(v: &Value) -> (usize, usize) {
    (num(&v[0]), num(&v[1]))
}

fn node(v: &Value) -> OutlineNode {
    OutlineNode {
        text: v["text"].as_str().expect("text").to_string(),
        properties: Vec::new(),
        children: v["children"]
            .as_array()
            .expect("children")
            .iter()
            .map(node)
            .collect(),
    }
}

#[test]
fn text_cases() {
    for case in cases("text") {
        let name = case["name"].as_str().expect("name");
        let text = case["text"].as_str().expect("text");
        let query = case["query"].as_str().expect("query");
        let want: Vec<(usize, usize)> = case["ranges"]
            .as_array()
            .expect("ranges")
            .iter()
            .map(pair)
            .collect();
        let got: Vec<(usize, usize)> = find_in_text(text, query)
            .into_iter()
            .map(|r| (r.start, r.end))
            .collect();
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn outline_cases() {
    for case in cases("outline") {
        let name = case["name"].as_str().expect("name");
        let blocks: Vec<OutlineNode> = case["blocks"]
            .as_array()
            .expect("blocks")
            .iter()
            .map(node)
            .collect();
        let want: Vec<(usize, usize, usize)> = case["matches"]
            .as_array()
            .expect("matches")
            .iter()
            .map(|m| (num(&m["flat_index"]), num(&m["start"]), num(&m["end"])))
            .collect();
        let got: Vec<(usize, usize, usize)> =
            find_in_outline(&blocks, case["query"].as_str().expect("query"))
                .into_iter()
                .map(|m| (m.flat_index, m.range.start, m.range.end))
                .collect();
        assert_eq!(got, want, "{name}");
    }
}

/// The landing rule both find bars run: [`landing_index`] here,
/// `landingIndex` on the TypeScript side. `here: null` is no origin.
#[test]
fn landing_cases() {
    for case in cases("landing") {
        let name = case["name"].as_str().expect("name");
        let matches: Vec<FindMatch> = case["at"]
            .as_array()
            .expect("at")
            .iter()
            .map(|a| {
                let (flat_index, start) = pair(a);
                FindMatch {
                    flat_index,
                    range: start..start + 1,
                }
            })
            .collect();
        let hidden: Vec<usize> = case["hidden"]
            .as_array()
            .expect("hidden")
            .iter()
            .map(num)
            .collect();
        let here = (!case["here"].is_null()).then(|| pair(&case["here"]));
        let got = landing_index(&matches, here, |m| !hidden.contains(&m.flat_index));
        let want = case["current"].as_u64().map(|n| n as usize);
        assert_eq!(got, want, "{name}");
    }
}
