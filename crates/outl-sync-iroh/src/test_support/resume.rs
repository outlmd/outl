//! Hooks for breaking a **running** transport underneath itself, so a test can
//! prove `resume_network` brings it back.

use crate::engine::IrohSyncTransport;
use crate::lease::EndpointLease;
use crate::peer_conn::PeerConnections;

/// The pool of the running session, `None` while there is no live endpoint.
pub fn live_pool(transport: &IrohSyncTransport) -> Option<PeerConnections> {
    transport.live_conns.lock().ok()?.clone()
}

/// Close the running endpoint behind the transport's back, as a dead QUIC
/// driver would leave it. `false` when there is none.
pub async fn close_live_endpoint(transport: &IrohSyncTransport) -> bool {
    let Some(conns) = live_pool(transport) else {
        return false;
    };
    conns.endpoint().close().await;
    true
}

/// Hand `lease` to a transport before `start()`, as `build_transport` does, on
/// a transport whose relay the test chooses.
pub fn with_endpoint_lease(
    transport: IrohSyncTransport,
    lease: EndpointLease,
) -> IrohSyncTransport {
    transport.with_endpoint_lease(lease)
}
