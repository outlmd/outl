//! Which `peers.json` entries this device dials.
//!
//! A sibling of `peers.rs` because that file sits under the size ratchet.

use super::{PeerEntry, PeersStore};

impl PeersStore {
    /// Every stored peer except this device itself, cloned so a caller can
    /// drop the store (or its lock) before dialing.
    ///
    /// A workspace's `peers.json` can list the device reading it. Two
    /// identities share a workspace on one machine (a `cargo run` build with
    /// its own `$OUTL_DEVICE_DIR` is a separate device), so an entry that is a
    /// real peer for one of them is *self* for the other. Dialing it fails
    /// with `Connecting to ourself is not supported`, and before issue #711 the
    /// catch-up loop did that on every tick. Every reader that dials (boot
    /// sync, catch-up, the forced pass, gossip bootstrap, the `outl peer
    /// status` probe) goes through here.
    ///
    /// An entry whose node id does not parse is kept: the caller's address
    /// builder already skips it, and this filter answers only "is it us".
    pub(crate) fn dial_targets(&self, own: iroh::EndpointId) -> Vec<PeerEntry> {
        self.list()
            .iter()
            .filter(|p| p.iroh_node_id().ok() != Some(own))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_with(ids: &[iroh::EndpointId]) -> (tempfile::TempDir, PeersStore) {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut store =
            PeersStore::load_or_default(&dir.path().join("peers.json")).expect("empty store");
        for id in ids {
            store
                .add(PeerEntry {
                    node_id: id.to_string(),
                    alias: None,
                    relay_url: None,
                    endpoint_addr: None,
                    added_at: "2026-12-06T00:00:00Z".to_string(),
                })
                .expect("add peer");
        }
        (dir, store)
    }

    #[test]
    fn our_own_id_is_never_a_dial_target() {
        let me = iroh::SecretKey::generate().public();
        let phone = iroh::SecretKey::generate().public();
        let (_dir, store) = store_with(&[phone, me]);
        let targets: Vec<_> = store
            .dial_targets(me)
            .iter()
            .map(|p| p.iroh_node_id().expect("parse"))
            .collect();
        assert_eq!(targets, vec![phone]);
    }

    #[test]
    fn every_other_peer_is_a_dial_target() {
        let me = iroh::SecretKey::generate().public();
        let (a, b) = (
            iroh::SecretKey::generate().public(),
            iroh::SecretKey::generate().public(),
        );
        let (_dir, store) = store_with(&[a, b]);
        assert_eq!(store.dial_targets(me).len(), 2);
    }
}
