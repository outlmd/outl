//! Echoes versus claims, and the WARN limiter.
//!
//! The limiter tests drive a pure struct with a hand-built clock. The batch
//! tests run the real `write_deduped_batch` over a tempdir, because the split
//! is only worth anything if the ingest feeds it the right numbers and still
//! never writes our own file.

use super::*;
use crate::oplog::write_deduped_batch;
use crate::oplog_census::{local_vector_clock, Census};
use crate::oplog_select::ops_missing_for_capped;
use crate::protocol::ActorClock;
use outl_core::fractional::Fractional;
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::op::Op;
use outl_core::storage::{JsonlStorage, Storage};
use outl_core::LogOp;

fn ops_of(actor: ActorId, count: usize) -> Vec<LogOp> {
    let clock = HlcGenerator::new(actor);
    (0..count)
        .map(|_| LogOp {
            ts: clock.next(),
            actor,
            op: Op::Create {
                node: NodeId::new(),
                parent: NodeId::root(),
                position: Fractional::first(),
            },
        })
        .collect()
}

fn own_file(ops_dir: &Path, actor: ActorId) -> PathBuf {
    ops_dir.join(format!("ops-{actor}.jsonl"))
}

fn own_bytes(ops_dir: &Path, actor: ActorId) -> Vec<u8> {
    std::fs::read(own_file(ops_dir, actor)).expect("own log")
}

fn own_clock(ops_dir: &Path, actor: ActorId) -> ActorClock {
    local_vector_clock(ops_dir).expect("clock")[&actor]
}

/// Write `ops` through the real appender, the way the device itself would.
fn append_own(ops_dir: &Path, actor: ActorId, ops: &[LogOp]) {
    std::fs::create_dir_all(ops_dir).expect("ops dir");
    let mut storage = JsonlStorage::open(ops_dir.to_path_buf(), actor).expect("open storage");
    storage.append_ops(ops).expect("append own ops");
}

fn outcome(refused: usize, echoed: usize) -> IngestOutcome {
    IngestOutcome {
        applied: 0,
        echoed_own: echoed,
        refused_own: refused,
    }
}

fn report(batches: usize, refused: usize, echoed: usize) -> ClaimReport {
    ClaimReport {
        batches,
        refused,
        echoed,
    }
}

/// **The first refused batch from a peer is not delayed.**
///
/// A limiter that waited for the interval before its first WARN would hide a
/// forged op for five minutes on a quiet device.
#[test]
fn the_first_refused_batch_from_a_peer_warns_at_once() {
    let mut limiter = ClaimWarnLimiter::default();
    let t0 = Instant::now();

    let first = limiter.observe(Path::new("/ops"), "mac (b75b)", 2, 1, t0);

    assert_eq!(first, Some(report(1, 2, 1)));
}

/// **An old peer resending every few seconds is one WARN, not one per batch.**
///
/// The loop this limiter exists for: batches inside the interval say nothing
/// and are folded into the next report.
#[test]
fn refused_batches_inside_the_interval_are_suppressed_and_accumulated() {
    let mut limiter = ClaimWarnLimiter::default();
    let (dir, peer, t0) = (Path::new("/ops"), "mac (b75b)", Instant::now());

    let seen: Vec<Option<ClaimReport>> = (0..3u64)
        .map(|i| limiter.observe(dir, peer, 2, 4, t0 + Duration::from_secs(i)))
        .collect();

    assert_eq!(seen, vec![Some(report(1, 2, 4)), None, None]);
}

/// **The WARN after the interval carries what the quiet ones swallowed.**
///
/// The totals are everything since the last report, the triggering batch
/// included, and the window restarts afterwards.
#[test]
fn the_first_batch_after_the_interval_reports_the_accumulated_totals() {
    let mut limiter = ClaimWarnLimiter::default();
    let (dir, peer, t0) = (Path::new("/ops"), "mac (b75b)", Instant::now());
    let at = |s: u64| t0 + Duration::from_secs(s);

    assert!(limiter.observe(dir, peer, 2, 0, at(0)).is_some());
    assert!(limiter.observe(dir, peer, 3, 0, at(1)).is_none());
    assert!(limiter.observe(dir, peer, 1, 4, at(2)).is_none());
    let late = limiter.observe(dir, peer, 5, 5, at(OWN_CLAIM_WARN_INTERVAL.as_secs()));

    assert_eq!(late, Some(report(3, 3 + 1 + 5, 4 + 5)));

    // The window restarted at the report, not at the first batch.
    assert!(limiter.observe(dir, peer, 1, 0, at(301)).is_none());
    let next = limiter.observe(dir, peer, 1, 0, at(2 * OWN_CLAIM_WARN_INTERVAL.as_secs()));
    assert_eq!(next, Some(report(2, 2, 0)));
}

/// **One chatty peer cannot silence another.**
///
/// The key is (ops dir, peer): a second device claiming our actor warns on its
/// own first batch, and so does the same peer against another workspace.
#[test]
fn two_peers_have_independent_windows() {
    let mut limiter = ClaimWarnLimiter::default();
    let t0 = Instant::now();
    let dir = Path::new("/ops");

    assert!(limiter.observe(dir, "mac (b75b)", 1, 0, t0).is_some());
    assert!(limiter.observe(dir, "mac (b75b)", 1, 0, t0).is_none());

    assert!(limiter.observe(dir, "phone (c0de)", 1, 0, t0).is_some());
    let other_dir = Path::new("/other");
    assert!(limiter.observe(other_dir, "mac (b75b)", 1, 0, t0).is_some());
}

/// **A WARN decision is pure and an echo never reaches the limiter.**
#[test]
fn only_a_refused_claim_can_reach_the_limiter() {
    let mut limiter = ClaimWarnLimiter::default();
    let (dir, t0) = (Path::new("/ops"), Instant::now());

    let none = own_claim_verdict(&mut limiter, dir, "p", &outcome(0, 0), t0);
    let echo = own_claim_verdict(&mut limiter, dir, "p", &outcome(0, 7), t0);
    assert_eq!(none, OwnClaimVerdict::Quiet);
    assert_eq!(echo, OwnClaimVerdict::EchoOnly(7));

    // The echoes above did not use up the peer's first WARN.
    let claim = own_claim_verdict(&mut limiter, dir, "p", &outcome(1, 7), t0);
    assert_eq!(claim, OwnClaimVerdict::Warn(report(1, 1, 7)));
    let again = own_claim_verdict(&mut limiter, dir, "p", &outcome(1, 7), t0);
    assert_eq!(again, OwnClaimVerdict::Suppressed);
}

/// **A forgery is a WARN.** Own-actor ops with HLCs we do not hold, next to
/// ops that did land, still produce the decision "warn".
#[test]
fn a_batch_of_unheld_own_hlcs_is_a_warning() {
    let mut limiter = ClaimWarnLimiter::default();
    let batch = IngestOutcome {
        applied: 2,
        echoed_own: 0,
        refused_own: 4,
    };

    let dir = Path::new("/ops");
    let verdict = own_claim_verdict(&mut limiter, dir, "p", &batch, Instant::now());

    assert_eq!(verdict, OwnClaimVerdict::Warn(report(1, 4, 0)));
}

/// **HLCs the self-heal finds in our log are echoes, not claims** (#539).
///
/// A holed sidecar made our own ops look unlisted, and the old WARN counted
/// them as spoofs.
#[test]
fn a_heal_that_found_the_hlcs_turns_them_into_echoes() {
    let ops = ops_of(ActorId::new(), 4);
    let present: HashSet<Hlc> = HashSet::from([ops[0].ts]);
    let mut claims = OwnClaims::default();
    for op in &ops {
        claims.record(op.ts, &present);
    }

    assert_eq!(claims.unlisted().len(), 3);
    assert_eq!(claims.settle(Some(2)), (1 + 2, 1));
}

/// **A heal that did not run leaves every unlisted HLC refused.**
///
/// Cooldown and error both return `None`; calling an unverified op an echo
/// would hide a forgery behind a debug line.
#[test]
fn a_heal_that_did_not_run_leaves_every_unlisted_hlc_refused() {
    let ops = ops_of(ActorId::new(), 3);
    let mut claims = OwnClaims::default();
    for op in &ops {
        claims.record(op.ts, &HashSet::new());
    }

    assert_eq!(claims.settle(None), (0, 3));
}

/// **A batch that repeats one of our ops names it once.**
///
/// Counts are distinct HLCs, so a peer saying the same thing twice does not
/// inflate either number.
#[test]
fn a_repeated_own_op_is_counted_once() {
    let ops = ops_of(ActorId::new(), 2);
    let present: HashSet<Hlc> = HashSet::from([ops[0].ts]);
    let mut claims = OwnClaims::default();
    for op in [&ops[0], &ops[1], &ops[0], &ops[1]] {
        claims.record(op.ts, &present);
    }

    assert_eq!(claims.settle(None), (1, 1));
}

/// **Case a: a resend of ops we hold is an echo and says nothing.**
///
/// The old guard counted every own-actor op as a foreign claim and warned,
/// including a batch made only of our own history coming back.
#[test]
fn a_batch_of_our_own_ops_we_already_hold_is_an_echo_not_a_warning() {
    let tmp = tempfile::tempdir().expect("tmp");
    let ops_dir = tmp.path().join("ops");
    let local = ActorId::new();
    let ops = ops_of(local, 5);
    append_own(&ops_dir, local, &ops);
    let before = own_bytes(&ops_dir, local);

    let got = write_deduped_batch(&ops_dir, local, &ops).expect("batch");

    assert_eq!(got, outcome(0, 5));
    assert_eq!(own_bytes(&ops_dir, local), before);
    let mut limiter = ClaimWarnLimiter::default();
    let verdict = own_claim_verdict(&mut limiter, &ops_dir, "p", &got, Instant::now());
    assert_eq!(verdict, OwnClaimVerdict::EchoOnly(5));
}

/// Build what an old sender ships: the gap window of `local`'s own actor.
///
/// `local` (R) holds ops `[..3]` and `[8..]` of its twelve; the sender (S)
/// holds all twelve. Asking `ops_missing_for_capped` with `peer_origin: None`
/// is the selection a build older than the `origin` fix makes.
fn old_peer_window(r_dir: &Path, s_dir: &Path, local: ActorId, all: &[LogOp]) -> Vec<LogOp> {
    let body: String = all
        .iter()
        .map(|op| format!("{}\n", serde_json::to_string(op).expect("encode")))
        .collect();
    std::fs::create_dir_all(s_dir).expect("sender ops dir");
    std::fs::write(own_file(s_dir, local), body).expect("sender log");

    let peer_clock = local_vector_clock(r_dir).expect("receiver clock");
    let census = Census::read(s_dir).expect("sender census");
    ops_missing_for_capped(s_dir, &census, &peer_clock, None, 6).expect("window")
}

/// **Case c: the old-sender loop is split, never written, and warns once.**
///
/// R lost part of its own log; S, on a build without the `origin` fix, resends
/// a window of it on every exchange. Three identical batches: the window
/// splits into echoes (R holds them) and refusals (R does not), R's file and
/// its advertised clock never move, and only the first batch earns a WARN.
///
/// Batch 1 runs the self-heal and finds nothing; batches 2 and 3 are inside
/// its cooldown and count the same HLCs as refused, so all three agree.
#[test]
fn an_old_peers_resend_of_our_own_log_is_split_and_warned_once() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (r_dir, s_dir) = (tmp.path().join("r/ops"), tmp.path().join("s/ops"));
    let local = ActorId::new();
    let all = ops_of(local, 12);
    append_own(&r_dir, local, &[&all[..3], &all[8..]].concat());

    let window = old_peer_window(&r_dir, &s_dir, local, &all);
    let held: HashSet<Hlc> = Census::read(&r_dir)
        .expect("census")
        .all_timestamps()
        .copied()
        .collect();
    let exp_echo = window.iter().filter(|op| held.contains(&op.ts)).count();
    let exp_refused = window.len() - exp_echo;
    assert!(
        exp_echo > 0 && exp_refused > 0,
        "fixture: the window must mix ops R holds and ops it lost"
    );

    let own_before = own_bytes(&r_dir, local);
    let clock_before = own_clock(&r_dir, local);
    let mut limiter = ClaimWarnLimiter::default();
    let t0 = Instant::now();
    let mut verdicts = Vec::new();
    for i in 0..3u64 {
        let got = write_deduped_batch(&r_dir, local, &window).expect("batch");

        assert_eq!(got, outcome(exp_refused, exp_echo), "batch {i}");
        assert_eq!(own_bytes(&r_dir, local), own_before);
        assert_eq!(own_clock(&r_dir, local), clock_before);
        let now = t0 + Duration::from_secs(i);
        let verdict = own_claim_verdict(&mut limiter, &r_dir, "sender", &got, now);
        verdicts.push(verdict);
    }

    assert_eq!(
        verdicts,
        vec![
            OwnClaimVerdict::Warn(report(1, exp_refused, exp_echo)),
            OwnClaimVerdict::Suppressed,
            OwnClaimVerdict::Suppressed,
        ]
    );
    // The suppressed batches were counted, not lost.
    let later = Instant::now() + OWN_CLAIM_WARN_INTERVAL;
    let claim = outcome(exp_refused, 0);
    let last = own_claim_verdict(&mut limiter, &r_dir, "sender", &claim, later);
    let want = OwnClaimVerdict::Warn(report(3, 3 * exp_refused, 2 * exp_echo));
    assert_eq!(last, want);
}
