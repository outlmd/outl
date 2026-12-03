//! The body of the delta-sync exchange carried on [`SYNC_ALPN`](super::SYNC_ALPN).
//!
//! One bi stream carries, in order: the initiator's [`SyncRequest`], the
//! responder's [`SyncResponse`], an ops blob each way, and the responder's
//! [`ACK_DURABLE`]. Everything here is one side of that conversation — the
//! vector clock the two sides compare, the op batch that closes the gap, and
//! the byte that says the batch is on disk.
//!
//! The framing underneath is in [`super::frame`]; this module owns what the
//! bytes mean, not where the body stops.

use anyhow::Result;
use outl_core::hlc::Hlc;
use outl_core::id::ActorId;
use outl_core::LogOp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tracing::warn;

use super::frame::ops_blob_len;

/// What one side knows about one actor's ops: the highest HLC it holds and
/// how many DISTINCT ops (by HLC) it holds for that actor — all `<= max` by
/// definition.
///
/// The `count` is what turns the max-HLC watermark into a gap detector: a
/// bare max assumes in-order, gapless delivery, so an op landing AHEAD of a
/// pending backlog permanently hid everything below the watermark (the
/// sender assumed the receiver had it). With the count, the sender can tell
/// "receiver holds fewer ops below its own max than I do" and fall back to a
/// full-log resend for that actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ActorClock {
    /// Highest HLC held for this actor.
    pub(crate) max: Hlc,
    /// Number of distinct ops (by HLC) held for this actor.
    pub(crate) count: u64,
}

/// The body of a sync request.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct SyncRequest {
    /// Workspace slug identifier.
    pub(crate) workspace_id: String,
    /// Per-actor max-HLC + distinct-op count. Missing actors imply "never
    /// seen" (HLC zero, zero ops).
    pub(crate) vector_clock: HashMap<ActorId, ActorClock>,
    /// The sender's own actor id, so the receiver knows which log in
    /// `vector_clock` the sender alone writes and refuses to take from
    /// anyone else (see [`SyncResponse::origin`]). `None` from a peer that
    /// predates the field, which keeps the old selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) origin: Option<ActorId>,
    /// The sender's own home relay, and only one it is connected to right
    /// now. The receiver stores it as the way to reach the sender
    /// (`peers::relay`). `None` from an old build, or from an endpoint not
    /// registered with any relay yet, and `None` means "keep what you
    /// stored", never "clear it".
    ///
    /// A `String` read by [`lenient_relay`], so a malformed claim never fails
    /// the decode. Additive, no ALPN bump.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_relay"
    )]
    pub(crate) home_relay: Option<String>,
}

/// Reads `home_relay` as the claim if it is a string, and as no claim if it is
/// anything else.
///
/// `Option<String>` alone tolerates a malformed *string* only: a number, an
/// object, or a list (the natural shape for a later build announcing several
/// relays) would fail the decode, and the decode failing is the whole exchange
/// failing, for every peer on the other version.
fn lenient_relay<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::String(claim) => Some(claim),
        _ => None,
    })
}

/// Serialize a `SyncRequest` with a 4-byte big-endian length prefix.
pub(crate) fn encode_request(req: &SyncRequest) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(req)?;
    let len = u32::try_from(json.len())?.to_be_bytes();
    let mut buf = Vec::with_capacity(4 + json.len());
    buf.extend_from_slice(&len);
    buf.extend_from_slice(&json);
    Ok(buf)
}

/// Deserialize a `SyncRequest` from a 4-byte length-prefixed buffer.
pub(crate) fn decode_request(buf: &[u8]) -> Result<SyncRequest> {
    anyhow::ensure!(buf.len() >= 4, "buffer too short for length prefix");
    let len = u32::from_be_bytes(buf[..4].try_into()?) as usize;
    anyhow::ensure!(buf.len() >= 4 + len, "buffer shorter than declared length");
    Ok(serde_json::from_slice(&buf[4..4 + len])?)
}

/// The body of a sync response — the responder's own vector clock.
///
/// Sent right after the responder decodes the request, so the initiator can
/// compute the reverse delta (the ops the responder is missing).
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct SyncResponse {
    /// Per-actor max-HLC + distinct-op count the responder holds. Missing
    /// actors imply "never seen" (HLC zero, zero ops).
    pub(crate) vector_clock: HashMap<ActorId, ActorClock>,
    /// The responder's own actor id.
    ///
    /// A device is the only writer of its own `ops-<actor>.jsonl` and
    /// refuses any op claiming its actor that arrives over sync, so the
    /// other side can never make progress by sending it that actor's ops.
    /// Carrying the id lets the sender skip them instead of resending a
    /// gap window the receiver is guaranteed to refuse. `None` from a peer
    /// that predates the field, which keeps the old selection. Additive on
    /// the wire: no ALPN bump, an old peer ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) origin: Option<ActorId>,
    /// The responder's own home relay. Same contract as
    /// [`SyncRequest::home_relay`]: the initiator learns the responder's relay
    /// from here, which is the only way a device that is never dialed (a
    /// phone behind carrier NAT) learns the relay of the peer it dials.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_relay"
    )]
    pub(crate) home_relay: Option<String>,
}

/// Serialize a `SyncResponse` with a 4-byte big-endian length prefix.
pub(crate) fn encode_response(resp: &SyncResponse) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(resp)?;
    let len = u32::try_from(json.len())?.to_be_bytes();
    let mut buf = Vec::with_capacity(4 + json.len());
    buf.extend_from_slice(&len);
    buf.extend_from_slice(&json);
    Ok(buf)
}

/// Deserialize a `SyncResponse` from a 4-byte length-prefixed buffer.
pub(crate) fn decode_response(buf: &[u8]) -> Result<SyncResponse> {
    anyhow::ensure!(buf.len() >= 4, "buffer too short for length prefix");
    let len = u32::from_be_bytes(buf[..4].try_into()?) as usize;
    anyhow::ensure!(buf.len() >= 4 + len, "buffer shorter than declared length");
    Ok(serde_json::from_slice(&buf[4..4 + len])?)
}

/// Serialize a single `LogOp` as a JSONL line (no trailing newline).
pub(crate) fn encode_op(op: &LogOp) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(op)?)
}

/// Serialize a batch of `LogOp`s into a length-prefixed JSONL blob.
///
/// Layout: `[4-byte big-endian length][JSONL body]`, where the body is
/// newline-separated `LogOp` JSON lines (with a trailing newline per line).
/// An empty slice yields a zero-length body, so "no ops to send" is still a
/// valid, unambiguous frame.
pub(crate) fn encode_ops_blob(ops: &[LogOp]) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    for op in ops {
        body.extend_from_slice(&encode_op(op)?);
        body.push(b'\n');
    }
    let len = u32::try_from(body.len())?.to_be_bytes();
    let mut buf = Vec::with_capacity(4 + body.len());
    buf.extend_from_slice(&len);
    buf.extend_from_slice(&body);
    Ok(buf)
}

/// Decode a length-prefixed ops blob into `LogOp`s.
///
/// A line that fails to decode is skipped **and named in the log**; the
/// function only errors on a malformed length prefix.
///
/// The doc used to say "the caller logs", and the caller cannot: it is
/// handed the survivors and has nothing left to name. A peer's op
/// vanishing in silence is the read path's "never quietly" rule
/// (`outl-core/CLAUDE.md`, invariant #5) broken one layer earlier, and
/// the *disk* path already gets this right — `read_ops_file_into` warns
/// with the file and line. Made reachable by new input rather than new
/// code: `Fractional` now validates its alphabet on deserialize, so a
/// peer op carrying `position: "!"` is rejected here instead of aborting
/// this process inside `Fractional::between` three layers down (issue
/// #282).
///
/// The log line carries the record's index, its byte length and the
/// decoder's complaint, never the record itself — a `LogOp` body holds
/// the user's block text.
pub(crate) fn decode_ops_blob(buf: &[u8]) -> Result<Vec<LogOp>> {
    let len = ops_blob_len(buf)?;
    anyhow::ensure!(buf.len() >= 4 + len, "buffer shorter than declared length");
    let body = &buf[4..4 + len];
    let mut ops = Vec::new();
    for (i, line) in body.split(|&b| b == b'\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        match serde_json::from_slice::<LogOp>(line) {
            Ok(op) => ops.push(op),
            Err(e) => warn!(
                "skipping undecodable op at record {i} of this blob ({} bytes): {e}",
                line.len()
            ),
        }
    }
    Ok(ops)
}

/// Durable-ingest confirmation, sent by the responder **on the stream** after
/// its `sync_data()` returns.
///
/// This used to be a connection close code, and that choice cost more than it
/// looked. Confirming by closing means the connection cannot survive the
/// exchange, so every sync pays a fresh QUIC connect: ~5s burned on a stale
/// direct address before the relay fallback, then the relay handshake. Two ops
/// between two devices on one LAN measured 23 seconds, ~20 of them connection
/// overhead. A frame costs one byte and leaves the connection hot, which is
/// what makes [`crate::peer_conn`] pooling possible at all.
///
/// The guarantee is unchanged and the ordering is the point: this is written
/// only after the batch is on disk and fsynced, so reading it still means "the
/// peer durably has your push". Writing it any earlier turns a confirmation
/// into a guess.
pub(crate) const ACK_DURABLE: u8 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_roundtrips_through_length_prefix() {
        let mut vc = HashMap::new();
        let actor = ActorId::new();
        vc.insert(
            actor,
            ActorClock {
                max: Hlc::new(42, 7, actor),
                count: 12,
            },
        );
        let req = SyncRequest {
            workspace_id: "demo".into(),
            vector_clock: vc,
            origin: None,
            home_relay: None,
        };
        let encoded = encode_request(&req).unwrap();
        let decoded = decode_request(&encoded).unwrap();
        assert_eq!(decoded.workspace_id, "demo");
        let clock = decoded.vector_clock.get(&actor).unwrap();
        assert_eq!(clock.max.physical_ms, 42);
        assert_eq!(clock.count, 12);
    }

    #[test]
    fn request_origin_roundtrips() {
        let actor = ActorId::new();
        let req = SyncRequest {
            workspace_id: "demo".into(),
            vector_clock: HashMap::new(),
            origin: Some(actor),
            home_relay: None,
        };
        let decoded = decode_request(&encode_request(&req).unwrap()).unwrap();
        assert_eq!(decoded.origin, Some(actor));
    }

    #[test]
    fn request_without_origin_omits_the_key_and_decodes_to_none() {
        let req = SyncRequest {
            workspace_id: "demo".into(),
            vector_clock: HashMap::new(),
            origin: None,
            home_relay: None,
        };
        let encoded = encode_request(&req).unwrap();
        let body = std::str::from_utf8(&encoded[4..]).unwrap();
        assert!(!body.contains("origin"), "an old peer sees the old shape");
        assert!(!body.contains("home_relay"), "home_relay: old shape too");
        assert_eq!(decode_request(&encoded).unwrap().origin, None);
    }

    /// What an old peer sends: no `origin` key at all.
    #[test]
    fn request_from_an_old_peer_decodes_with_no_origin() {
        let json = br#"{"workspace_id":"demo","vector_clock":{}}"#;
        let req: SyncRequest = serde_json::from_slice(json).unwrap();
        assert_eq!(req.workspace_id, "demo");
        assert_eq!(req.origin, None);
        assert_eq!(req.home_relay, None, "keep the stored relay");
    }

    /// What an old peer does with a new message: unknown keys are ignored,
    /// because neither struct denies them, so neither `origin` nor
    /// `home_relay` needs an ALPN bump. Both keys at once, as a current build
    /// sends them.
    #[test]
    fn an_old_peers_shape_ignores_the_new_keys() {
        #[derive(Deserialize)]
        struct OldRequest {
            workspace_id: String,
        }
        #[derive(Deserialize)]
        struct OldResponse {
            vector_clock: HashMap<ActorId, ActorClock>,
        }
        let req = SyncRequest {
            workspace_id: "demo".into(),
            vector_clock: HashMap::new(),
            origin: Some(ActorId::new()),
            home_relay: Some("https://relay.outl.app/".into()),
        };
        let old: OldRequest = serde_json::from_slice(&encode_request(&req).unwrap()[4..]).unwrap();
        assert_eq!(old.workspace_id, "demo");
        let resp = SyncResponse {
            vector_clock: HashMap::new(),
            origin: Some(ActorId::new()),
            home_relay: Some("https://relay.outl.app/".into()),
        };
        let old: OldResponse =
            serde_json::from_slice(&encode_response(&resp).unwrap()[4..]).unwrap();
        assert!(old.vector_clock.is_empty());
    }

    #[test]
    fn response_origin_roundtrips_and_is_optional() {
        let actor = ActorId::new();
        let with = SyncResponse {
            vector_clock: HashMap::new(),
            origin: Some(actor),
            home_relay: None,
        };
        let decoded = decode_response(&encode_response(&with).unwrap()).unwrap();
        assert_eq!(decoded.origin, Some(actor));
        let without = SyncResponse {
            vector_clock: HashMap::new(),
            origin: None,
            home_relay: None,
        };
        let encoded = encode_response(&without).unwrap();
        let body = std::str::from_utf8(&encoded[4..]).unwrap();
        assert!(!body.contains("origin"));
        assert!(!body.contains("home_relay"), "home_relay: old shape too");
        assert_eq!(decode_response(&encoded).unwrap().origin, None);
        let old: SyncResponse = serde_json::from_slice(br#"{"vector_clock":{}}"#).unwrap();
        assert_eq!(old.origin, None);
        assert_eq!(old.home_relay, None, "keep the stored relay");
    }

    #[test]
    fn home_relay_roundtrips_on_both_structs() {
        let relay = "https://relay.outl.app/".to_string();
        let req = SyncRequest {
            workspace_id: "demo".into(),
            vector_clock: HashMap::new(),
            origin: None,
            home_relay: Some(relay.clone()),
        };
        let decoded = decode_request(&encode_request(&req).unwrap()).unwrap();
        assert_eq!(decoded.home_relay.as_deref(), Some(relay.as_str()));
        let resp = SyncResponse {
            vector_clock: HashMap::new(),
            origin: None,
            home_relay: Some(relay.clone()),
        };
        let decoded = decode_response(&encode_response(&resp).unwrap()).unwrap();
        assert_eq!(decoded.home_relay.as_deref(), Some(relay.as_str()));
    }

    /// The claim is a `String` on purpose: a malformed relay must cost the
    /// claim, never the decode and with it the whole sync.
    #[test]
    fn a_garbage_home_relay_still_decodes() {
        let req: SyncRequest = serde_json::from_slice(
            br#"{"workspace_id":"demo","vector_clock":{},"home_relay":"::: not a url"}"#,
        )
        .unwrap();
        assert_eq!(req.workspace_id, "demo");
        assert_eq!(req.home_relay.as_deref(), Some("::: not a url"));
        let resp: SyncResponse =
            serde_json::from_slice(br#"{"vector_clock":{},"home_relay":""}"#).unwrap();
        assert_eq!(resp.home_relay.as_deref(), Some(""));
    }

    /// Not only a garbage string: a value of any other JSON type (a later
    /// build's list of relays, another client's object) is no claim, and the
    /// rest of the body still decodes on both sides.
    #[test]
    fn a_home_relay_of_another_json_type_is_no_claim() {
        for value in [
            "42",
            "null",
            "true",
            r#"["https://a.example/","https://b.example/"]"#,
            r#"{"url":"https://a.example/"}"#,
        ] {
            let req =
                format!(r#"{{"workspace_id":"demo","vector_clock":{{}},"home_relay":{value}}}"#);
            let req: SyncRequest =
                serde_json::from_str(&req).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(req.workspace_id, "demo");
            assert_eq!(req.home_relay, None, "{value}");

            let resp = format!(r#"{{"vector_clock":{{}},"home_relay":{value}}}"#);
            let resp: SyncResponse =
                serde_json::from_str(&resp).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(resp.home_relay, None, "{value}");
        }
    }

    #[test]
    fn decode_request_rejects_short_buffer() {
        assert!(decode_request(&[0, 0]).is_err());
    }

    #[test]
    fn response_roundtrips_through_length_prefix() {
        let mut vc = HashMap::new();
        let actor = ActorId::new();
        vc.insert(
            actor,
            ActorClock {
                max: Hlc::new(99, 3, actor),
                count: 2000,
            },
        );
        let resp = SyncResponse {
            vector_clock: vc,
            origin: None,
            home_relay: None,
        };
        let encoded = encode_response(&resp).unwrap();
        let decoded = decode_response(&encoded).unwrap();
        let clock = decoded.vector_clock.get(&actor).unwrap();
        assert_eq!(clock.max.physical_ms, 99);
        assert_eq!(clock.max.logical, 3);
        assert_eq!(clock.count, 2000);
    }

    #[test]
    fn decode_response_rejects_short_buffer() {
        assert!(decode_response(&[0, 0]).is_err());
    }

    fn sample_op(actor: ActorId, physical_ms: u64) -> LogOp {
        use outl_core::fractional::Fractional;
        use outl_core::id::NodeId;
        use outl_core::op::Op;
        LogOp {
            ts: Hlc::new(physical_ms, 0, actor),
            actor,
            op: Op::Create {
                node: NodeId::new(),
                parent: NodeId::root(),
                position: Fractional::first(),
            },
        }
    }

    #[test]
    fn ops_blob_roundtrips() {
        let actor = ActorId::new();
        let ops = vec![
            sample_op(actor, 1),
            sample_op(actor, 2),
            sample_op(actor, 3),
        ];
        let blob = encode_ops_blob(&ops).unwrap();
        let decoded = decode_ops_blob(&blob).unwrap();
        assert_eq!(decoded.len(), 3);
        assert_eq!(decoded[0].ts.physical_ms, 1);
        assert_eq!(decoded[2].ts.physical_ms, 3);
    }

    #[test]
    fn empty_ops_blob_is_valid_zero_length_frame() {
        let blob = encode_ops_blob(&[]).unwrap();
        assert_eq!(blob.len(), 4, "empty blob is just the length prefix");
        assert_eq!(ops_blob_len(&blob).unwrap(), 0);
        assert!(decode_ops_blob(&blob).unwrap().is_empty());
    }

    #[test]
    fn ops_blob_len_reads_declared_length() {
        let actor = ActorId::new();
        let ops = vec![sample_op(actor, 7)];
        let blob = encode_ops_blob(&ops).unwrap();
        let declared = ops_blob_len(&blob[..4]).unwrap();
        assert_eq!(declared, blob.len() - 4);
    }

    #[test]
    fn decode_ops_blob_rejects_short_buffer() {
        assert!(decode_ops_blob(&[0, 0]).is_err());
    }

    /// A peer op the decoder refuses costs that op and nothing else, and
    /// the blob's healthy records still land.
    ///
    /// `position: "!"` is the shape that matters: `Fractional` validates
    /// its alphabet on deserialize now, so this is refused at the wire
    /// instead of reaching `Fractional::between` and aborting the
    /// process (issue #282). The skip is warned about in
    /// `decode_ops_blob` rather than left to a caller that never sees it.
    #[test]
    fn decode_ops_blob_drops_only_the_undecodable_record() {
        let actor = ActorId::new();
        let good = encode_ops_blob(&[sample_op(actor, 1), sample_op(actor, 2)]).unwrap();
        let body = String::from_utf8(good[4..].to_vec()).unwrap();
        let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
        let poisoned = lines[0].replace("\"position\":\"a\"", "\"position\":\"!\"");
        assert_ne!(
            poisoned, lines[0],
            "fixture must actually poison the position"
        );
        lines[0] = poisoned;

        let rebuilt = format!("{}\n", lines.join("\n"));
        let mut blob = (rebuilt.len() as u32).to_be_bytes().to_vec();
        blob.extend_from_slice(rebuilt.as_bytes());

        let decoded = decode_ops_blob(&blob).unwrap();
        assert_eq!(decoded.len(), 1, "exactly the poisoned record is lost");
        assert_eq!(decoded[0].ts.physical_ms, 2);
    }
}
