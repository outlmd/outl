//! Test-only census of full passes over the workspace tree.
//!
//! The journal stream and the batch projection promise "one pass over
//! the node set, one over the property map" per call (root `CLAUDE.md`
//! invariant 15). A timing test cannot hold that, a counter can. The
//! passes in `journal_stream` and `outline::batch` announce themselves
//! here, so a refactor that adds a second scan trips a test instead of
//! a profile. Compiled out of every non-test build.

#[cfg(test)]
use std::cell::Cell;

#[cfg(test)]
thread_local! {
    static NODES: Cell<usize> = const { Cell::new(0) };
    static PROPERTIES: Cell<usize> = const { Cell::new(0) };
}

/// Record one full `iter_nodes` pass.
#[inline]
pub(crate) fn note_node_scan() {
    #[cfg(test)]
    NODES.with(|c| c.set(c.get() + 1));
}

/// Record one full `iter_properties` pass.
#[inline]
pub(crate) fn note_property_scan() {
    #[cfg(test)]
    PROPERTIES.with(|c| c.set(c.get() + 1));
}

/// Zero both counters, run `f`, return `(result, node_scans, property_scans)`.
#[cfg(test)]
pub(crate) fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize) {
    NODES.with(|c| c.set(0));
    PROPERTIES.with(|c| c.set(0));
    let out = f();
    (out, NODES.with(Cell::get), PROPERTIES.with(Cell::get))
}
