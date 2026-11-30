//! Browser-style back / forward stacks over visited locations.
//!
//! `visit(from, to)` pushes `from` on `back` and clears `forward` (a new
//! navigation branches history); `back` / `forward` move the current
//! location to the opposite stack.
//!
//! The **type** is shared; the **instance** is per-client UI state (each
//! device has its own trail, nothing here touches the op log). The
//! location type is the client's: `NavEntry { view, zoom }` on the TUI,
//! `{ kind, slug, focusBlockId }` on the GUIs. The TypeScript mirror is
//! `createNavHistory` in `@outl/shared/navigation`; both run
//! `tests/fixtures/nav_history_scenarios.json`, so a drift fails on
//! either side.

/// What `[` / `]` walk from where the user stands.
///
/// On a journal with no zoom the brackets step journal days, which is
/// what reading a journal is. Anywhere else (a page, a zoomed block,
/// including a zoom inside a journal) they walk the navigation history,
/// because there "the next day" is not where the user came from.
/// Stepping a day still records history, so leaving the journal and
/// coming back works the same either way. `@outl/shared/navigation`'s
/// `bracketWalk` mirrors this, and both read
/// `tests/fixtures/bracket_walk_cases.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BracketWalk {
    /// Previous / next journal day.
    Days,
    /// Back / forward through [`NavHistory`].
    History,
}

impl BracketWalk {
    /// `journal`: a journal day is the open view. `zoomed`: a block is
    /// zoomed into, on any page.
    pub fn at(journal: bool, zoomed: bool) -> Self {
        if journal && !zoomed {
            Self::Days
        } else {
            Self::History
        }
    }
}

/// Default bound for the back stack. A trail longer than this is never
/// walked back, and an unbounded one grows for the whole session.
pub const DEFAULT_NAV_CAP: usize = 100;

/// Back / forward stacks over an arbitrary location type.
#[derive(Debug, Clone)]
pub struct NavHistory<T> {
    back: Vec<T>,
    forward: Vec<T>,
    cap: usize,
}

impl<T> Default for NavHistory<T> {
    fn default() -> Self {
        Self::new(DEFAULT_NAV_CAP)
    }
}

impl<T> NavHistory<T> {
    /// Empty stacks holding at most `cap` entries per side.
    pub fn new(cap: usize) -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
            cap,
        }
    }

    /// Entry `back` would land on, without moving.
    pub fn back_entries(&self) -> &[T] {
        &self.back
    }

    /// Entry `forward` would land on, without moving.
    pub fn forward_entries(&self) -> &[T] {
        &self.forward
    }

    /// Whether `back` has somewhere to go.
    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// Whether `forward` has somewhere to go.
    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Discard the top of `back`: the entry no longer opens, the caller
    /// tries the next one.
    pub fn drop_back(&mut self) -> Option<T> {
        self.back.pop()
    }

    /// Discard the top of `forward`, same reason as [`Self::drop_back`].
    pub fn drop_forward(&mut self) -> Option<T> {
        self.forward.pop()
    }

    /// Forget both stacks (workspace switch).
    pub fn clear(&mut self) {
        self.back.clear();
        self.forward.clear();
    }

    fn push_capped(stack: &mut Vec<T>, cap: usize, item: T) {
        stack.push(item);
        if stack.len() > cap {
            stack.remove(0);
        }
    }
}

impl<T: PartialEq> NavHistory<T> {
    /// Record the move `from` -> `to`. No-op when they are equal. Skips
    /// pushing `from` when it already tops `back`, and clears `forward`.
    pub fn visit(&mut self, from: T, to: &T) {
        if &from == to {
            return;
        }
        if self.back.last() != Some(&from) {
            Self::push_capped(&mut self.back, self.cap, from);
        }
        self.forward.clear();
    }

    /// Pop the previous location, stashing `current` on `forward`.
    pub fn back(&mut self, current: T) -> Option<T> {
        let target = self.back.pop()?;
        Self::push_capped(&mut self.forward, self.cap, current);
        Some(target)
    }

    /// Pop the next location, stashing `current` on `back`.
    pub fn forward(&mut self, current: T) -> Option<T> {
        let target = self.forward.pop()?;
        Self::push_capped(&mut self.back, self.cap, current);
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[test]
    fn visit_to_same_location_is_a_noop() {
        let mut h = NavHistory::default();
        h.visit("a", &"a");
        assert!(!h.can_back());
    }

    #[test]
    fn visit_clears_forward_and_dedups_top() {
        let mut h = NavHistory::default();
        h.visit("a", &"b");
        assert_eq!(h.back("b"), Some("a"));
        assert!(h.can_forward());
        h.visit("a", &"c");
        assert!(!h.can_forward());
        h.visit("a", &"d");
        assert_eq!(h.back_entries(), &["a"]);
    }

    #[test]
    fn back_and_forward_swap_current() {
        let mut h = NavHistory::default();
        h.visit("a", &"b");
        h.visit("b", &"c");
        assert_eq!(h.back("c"), Some("b"));
        assert_eq!(h.back("b"), Some("a"));
        assert_eq!(h.back("a"), None);
        assert_eq!(h.forward("a"), Some("b"));
        assert_eq!(h.forward("b"), Some("c"));
        assert_eq!(h.forward("c"), None);
    }

    #[test]
    fn cap_drops_oldest() {
        let mut h = NavHistory::new(2);
        h.visit(1, &2);
        h.visit(2, &3);
        h.visit(3, &4);
        assert_eq!(h.back_entries(), &[2, 3]);
    }

    #[derive(Deserialize)]
    struct Step {
        op: String,
        from: Option<String>,
        to: Option<String>,
        current: Option<String>,
        back: Vec<String>,
        forward: Vec<String>,
        #[serde(default)]
        result: serde_json::Value,
    }

    #[derive(Deserialize)]
    struct Scenario {
        name: String,
        cap: usize,
        steps: Vec<Step>,
    }

    #[derive(Deserialize)]
    struct WalkCase {
        journal: bool,
        zoomed: bool,
        walk: String,
    }

    #[test]
    fn bracket_walk_cases() {
        let raw = include_str!("../tests/fixtures/bracket_walk_cases.json");
        let cases: Vec<WalkCase> = serde_json::from_str(raw).expect("fixture parses");
        assert_eq!(cases.len(), 4, "every (journal, zoomed) pair is pinned");
        for c in cases {
            let want = match c.walk.as_str() {
                "days" => BracketWalk::Days,
                "history" => BracketWalk::History,
                other => panic!("unknown walk {other}"),
            };
            assert_eq!(
                BracketWalk::at(c.journal, c.zoomed),
                want,
                "journal={} zoomed={}",
                c.journal,
                c.zoomed
            );
        }
    }

    #[test]
    fn fixture_scenarios() {
        let raw = include_str!("../tests/fixtures/nav_history_scenarios.json");
        let scenarios: Vec<Scenario> = serde_json::from_str(raw).expect("fixture parses");
        assert!(!scenarios.is_empty());
        for sc in scenarios {
            let mut h: NavHistory<String> = NavHistory::new(sc.cap);
            for (i, st) in sc.steps.iter().enumerate() {
                let at = format!("{} step {} ({})", sc.name, i, st.op);
                let got: Option<Option<String>> = match st.op.as_str() {
                    "visit" => {
                        h.visit(st.from.clone().expect("from"), &st.to.clone().expect("to"));
                        None
                    }
                    "back" => Some(h.back(st.current.clone().expect("current"))),
                    "forward" => Some(h.forward(st.current.clone().expect("current"))),
                    "drop_back" => Some(h.drop_back()),
                    "drop_forward" => Some(h.drop_forward()),
                    "clear" => {
                        h.clear();
                        None
                    }
                    other => panic!("unknown op {other}"),
                };
                let got = got.map_or(serde_json::Value::Null, |r| {
                    r.map_or(serde_json::Value::Null, serde_json::Value::String)
                });
                assert_eq!(got, st.result, "{at}: result");
                assert_eq!(h.back_entries(), st.back.as_slice(), "{at}: back");
                assert_eq!(h.forward_entries(), st.forward.as_slice(), "{at}: forward");
            }
        }
    }
}
