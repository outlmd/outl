//! Post-quantum key exchange for every peer connection (issue #653).
//!
//! The provider cannot be PQ-only: iroh shares it with relay HTTPS, QAD, pkarr
//! and DoH, and stock relays speak ring (no ML-KEM). So peers are held to
//! X25519MLKEM768 by the `after_handshake` hook, which runs for peer
//! connections only. A classical peer completes the TLS handshake but never
//! gets a `Connection`, so no outl byte moves.
//!
//! Never call `into_0rtt`: a 0-RTT connection is handed out before the hook
//! runs. `no_endpoint_uses_zero_rtt` pins it.

use std::sync::Arc;

use iroh::endpoint::{AfterHandshakeOutcome, ConnectError, ConnectingError, Connection, VarInt};
use rustls::crypto::aws_lc_rs::{self, kx_group};
use rustls::crypto::CryptoProvider;
use rustls::NamedGroup;
use tracing::{debug, warn};

use crate::protocol::CLOSE_PQ_REQUIRED;

/// Close reason written to a peer that did not negotiate X25519MLKEM768.
pub(crate) const PQ_CLOSE_REASON: &[u8] = b"post-quantum key exchange required; update outl";

/// What the user is told when the other device runs a build without
/// post-quantum sync.
pub(crate) const PEER_NEEDS_UPDATE: &str =
    "peer runs an outl build without post-quantum sync; update outl on that device";

/// The aws-lc-rs provider with the hybrid group first, so a new peer offers it
/// whether or not rustls' `prefer-post-quantum` feature is on.
///
/// X25519 stays in the list because relay HTTPS and pkarr share this provider
/// and a stock relay cannot do ML-KEM; the hook, not the list, is what keeps
/// it out of peer connections.
pub(crate) fn provider() -> Arc<CryptoProvider> {
    Arc::new(CryptoProvider {
        kx_groups: vec![
            kx_group::X25519MLKEM768,
            kx_group::X25519,
            kx_group::SECP256R1,
            kx_group::SECP384R1,
        ],
        ..aws_lc_rs::default_provider()
    })
}

/// The key-exchange group this connection negotiated, `None` when it cannot be
/// read.
pub(crate) fn negotiated_group(conn: &Connection) -> Option<NamedGroup> {
    conn.handshake_data()?
        .downcast::<noq::crypto::rustls::HandshakeData>()
        .ok()?
        .negotiated_key_exchange_group
}

/// Fails closed: an unreadable group is not post-quantum.
pub(crate) fn is_post_quantum(group: Option<NamedGroup>) -> bool {
    group == Some(NamedGroup::X25519MLKEM768)
}

/// Refuses every peer connection that did not negotiate X25519MLKEM768.
#[derive(Debug)]
pub(crate) struct RequirePostQuantum;

impl iroh::endpoint::EndpointHooks for RequirePostQuantum {
    async fn after_handshake<'a>(&'a self, conn: &'a Connection) -> AfterHandshakeOutcome {
        let group = negotiated_group(conn);
        if is_post_quantum(group) {
            debug!(
                "negotiated X25519MLKEM768 with {}",
                conn.remote_id().fmt_short()
            );
            return AfterHandshakeOutcome::Accept;
        }
        warn!(
            "refusing {}: negotiated {group:?}, not X25519MLKEM768",
            conn.remote_id().fmt_short()
        );
        AfterHandshakeOutcome::Reject {
            error_code: VarInt::from_u32(CLOSE_PQ_REQUIRED),
            reason: PQ_CLOSE_REASON.to_vec(),
        }
    }
}

/// Whether a dial was refused by [`RequirePostQuantum`] on this side.
///
/// It is the only hook installed on any endpoint here, so `LocallyRejected`
/// means this device refused the peer for not offering the hybrid group.
pub(crate) fn refused(err: &ConnectError) -> bool {
    matches!(
        err,
        ConnectError::Connecting {
            source: ConnectingError::LocallyRejected { .. },
            ..
        }
    )
}

/// The error for a refused dial. A refusal is the other build, not the
/// network, so callers return it instead of retrying or blaming reachability.
pub(crate) fn needs_update() -> anyhow::Error {
    anyhow::anyhow!(PEER_NEEDS_UPDATE)
}

/// [`refused`] for an error that may be wrapped in context.
pub(crate) fn is_refusal(err: &anyhow::Error) -> bool {
    err.chain()
        .any(|e| e.downcast_ref::<ConnectError>().is_some_and(refused))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use iroh::endpoint::{presets, ConnectionError};
    use iroh::RelayMode;
    use outl_actions::SyncProgress;
    use outl_core::id::ActorId;
    use outl_core::WorkspaceId;

    use super::*;
    use crate::protocol::SYNC_ALPN;
    use crate::{test_support, IrohIdentity};

    const STEP: Duration = Duration::from_secs(20);

    fn identity() -> (tempfile::TempDir, IrohIdentity) {
        let dir = tempfile::tempdir().expect("tempdir");
        let id = IrohIdentity::load_or_generate(&dir.path().join("identity.key"))
            .expect("generate identity");
        (dir, id)
    }

    /// What a ring-only build offers: X25519 and nothing else, and no hook.
    async fn bind_legacy() -> iroh::Endpoint {
        let provider = CryptoProvider {
            kx_groups: vec![kx_group::X25519],
            ..aws_lc_rs::default_provider()
        };
        iroh::Endpoint::builder(presets::Minimal)
            .crypto_provider(Arc::new(provider))
            .relay_mode(RelayMode::Disabled)
            .clear_ip_transports()
            // Not 127.0.0.1: a loopback-only dialer is never answered by a
            // production endpoint, which hangs the accept side before the hook.
            .bind_addr("0.0.0.0:0")
            .expect("valid socket address")
            .alpns(vec![SYNC_ALPN.to_vec()])
            .bind()
            .await
            .expect("bind legacy endpoint")
    }

    #[test]
    fn the_provider_offers_the_hybrid_group_first_and_keeps_x25519() {
        let provider = provider();
        assert_eq!(provider.kx_groups[0].name(), NamedGroup::X25519MLKEM768);
        // Relay HTTPS and pkarr share this provider, and a stock relay has no ML-KEM.
        assert!(provider
            .kx_groups
            .iter()
            .any(|g| g.name() == NamedGroup::X25519));
    }

    #[test]
    fn only_the_hybrid_group_is_post_quantum() {
        assert!(is_post_quantum(Some(NamedGroup::X25519MLKEM768)));
        for group in [
            None,
            Some(NamedGroup::X25519),
            Some(NamedGroup::secp256r1),
            // Pure ML-KEM is not the decided hybrid.
            Some(NamedGroup::MLKEM768),
        ] {
            assert!(!is_post_quantum(group), "{group:?} must be refused");
        }
    }

    #[tokio::test]
    async fn two_endpoints_negotiate_the_hybrid_group() {
        let (_da, ida) = identity();
        let (_db, idb) = identity();
        let ep_a = test_support::bind_sync_endpoint(&ida)
            .await
            .expect("bind a");
        let ep_b = test_support::bind_sync_endpoint(&idb)
            .await
            .expect("bind b");

        let b = ep_b.clone();
        let accepted =
            tokio::spawn(
                async move { b.accept().await.expect("incoming").await.expect("accepted") },
            );
        let dialed = tokio::time::timeout(STEP, ep_a.connect(ep_b.addr(), SYNC_ALPN))
            .await
            .expect("connect timed out")
            .expect("connect");
        let accepted = tokio::time::timeout(STEP, accepted)
            .await
            .expect("accept timed out")
            .expect("accept task");

        assert_eq!(negotiated_group(&dialed), Some(NamedGroup::X25519MLKEM768));
        assert_eq!(
            negotiated_group(&accepted),
            Some(NamedGroup::X25519MLKEM768)
        );
    }

    #[tokio::test]
    async fn a_legacy_dialer_is_closed_with_the_pq_code_and_never_served() {
        let (_db, idb) = identity();
        let ep_b = test_support::bind_sync_endpoint(&idb)
            .await
            .expect("bind b");
        let legacy = bind_legacy().await;

        let b = ep_b.clone();
        let server = tokio::spawn(async move { b.accept().await.expect("incoming").await });
        let conn = tokio::time::timeout(STEP, legacy.connect(ep_b.addr(), SYNC_ALPN))
            .await
            .expect("connect timed out")
            .expect("a classical client still completes the TLS handshake");

        let closed = tokio::time::timeout(STEP, conn.closed())
            .await
            .expect("close timed out");
        let ConnectionError::ApplicationClosed(close) = closed else {
            panic!("expected an application close, got {closed:?}");
        };
        assert_eq!(close.error_code, VarInt::from_u32(CLOSE_PQ_REQUIRED));
        assert_eq!(&close.reason[..], PQ_CLOSE_REASON);

        let served = tokio::time::timeout(STEP, server)
            .await
            .expect("accept timed out")
            .expect("accept task");
        assert!(served.is_err(), "our side must never yield a Connection");
    }

    #[tokio::test]
    async fn dialing_a_legacy_peer_is_a_pq_refusal() {
        let (_da, ida) = identity();
        let ep_a = test_support::bind_sync_endpoint(&ida)
            .await
            .expect("bind a");
        let legacy = bind_legacy().await;

        let l = legacy.clone();
        tokio::spawn(async move {
            if let Some(incoming) = l.accept().await {
                let _ = incoming.await;
            }
        });
        let err = tokio::time::timeout(STEP, ep_a.connect(legacy.addr(), SYNC_ALPN))
            .await
            .expect("connect timed out")
            .expect_err("a classical peer must be refused");
        assert!(is_refusal(&anyhow::Error::from(err)));
    }

    #[test]
    fn an_unrelated_connect_failure_is_not_a_pq_refusal() {
        assert!(!is_refusal(&anyhow::anyhow!(
            "connect for delta sync timed out"
        )));
    }

    #[tokio::test]
    async fn a_sync_against_a_legacy_peer_tells_the_user_to_update() {
        let (_da, ida) = identity();
        let ep_a = test_support::bind_sync_endpoint(&ida)
            .await
            .expect("bind a");
        let legacy = bind_legacy().await;
        let l = legacy.clone();
        tokio::spawn(async move {
            while let Some(incoming) = l.accept().await {
                let _ = incoming.await;
            }
        });

        let dir = tempfile::tempdir().expect("tempdir");
        let (ready_tx, _ready_rx) = std::sync::mpsc::channel::<()>();
        let (progress_tx, progress_rx) = std::sync::mpsc::channel::<SyncProgress>();
        let result = tokio::time::timeout(
            STEP * 2,
            test_support::run_delta_sync_with_progress(
                &ep_a,
                legacy.addr(),
                dir.path(),
                &WorkspaceId::new(),
                ActorId::new(),
                ready_tx,
                progress_tx,
            ),
        )
        .await
        .expect("delta sync did not finish");
        let err = result.expect_err("a legacy peer must fail the sync");
        assert!(
            err.to_string().contains(PEER_NEEDS_UPDATE),
            "the top-level error is what the CLI and `outl serve` print: {err:#}"
        );

        let failures: Vec<String> = progress_rx
            .try_iter()
            .filter_map(|p| match p {
                SyncProgress::Failed { error, .. } => Some(error),
                _ => None,
            })
            .collect();
        assert_eq!(failures, vec![PEER_NEEDS_UPDATE.to_string()]);
    }

    #[test]
    fn no_endpoint_uses_zero_rtt() {
        let needle = "into_0rtt";
        let mut scanned = 0usize;
        for (rel, text) in crate::bind::tests::rust_sources() {
            // This file names the call in order to forbid it.
            if rel == "pq.rs" {
                continue;
            }
            scanned += 1;
            assert!(
                !text.contains(needle),
                "{rel} calls `{needle}`: a 0-RTT connection is handed out before the \
                 post-quantum hook runs",
            );
        }
        assert!(
            scanned > 1,
            "the scan found no sources, it would pass vacuously"
        );
    }
}
