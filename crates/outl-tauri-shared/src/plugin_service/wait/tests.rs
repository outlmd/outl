//! How a caller tells a busy plugin thread from a stuck one.

use super::*;

/// Every limit value lives in `outl_plugins::limits`: what is written here
/// must name one, not spell a duration.
#[test]
fn no_wait_value_is_spelled_out_in_this_file() {
    let source = include_str!("../wait.rs");
    let production = source.split("#[cfg(test)]").next().unwrap();
    for literal in ["Duration::from_secs(", "Duration::from_millis("] {
        assert!(
            !production.contains(literal),
            "{literal} in wait.rs: move the value to limits.rs"
        );
    }
    let defaults = WaitPolicy::default();
    assert_eq!(defaults.slack, limits::STUCK_SLACK);
    assert_eq!(defaults.quick, limits::QUICK_WAIT);
    assert_eq!(defaults.run, limits::RUN_WAIT);
    assert_eq!(defaults.poll, limits::WAIT_POLL);
}

const NOW_OFFSET: Duration = Duration::from_secs(1000);

fn limits() -> PluginLimits {
    PluginLimits {
        budgets: vec![(TurnKind::Command, Duration::from_secs(120))],
        ..PluginLimits::default()
    }
}

fn turn(ago: u64, budget: u64) -> (RunningTurn, Instant) {
    let now = Instant::now() + NOW_OFFSET;
    let r = RunningTurn {
        plugin: "Todoist (run.avelino.todoist)".into(),
        kind: TurnKind::Command,
        started: now - Duration::from_secs(ago),
        budget: Duration::from_secs(budget),
    };
    (r, now)
}

fn working(kind: TurnKind, ago: u64, now: Instant) -> Working {
    Working {
        kind,
        plugin: Some("run.avelino.todoist".into()),
        started: now - Duration::from_secs(ago),
    }
}

#[test]
fn a_turn_inside_its_budget_is_busy_and_names_the_plugin() {
    let (r, now) = turn(100, 120);
    let v = judge(Some(r), None, None, now, &limits());
    let Verdict::Busy(m) = v else { panic!("{v:?}") };
    assert!(m.contains("Todoist (run.avelino.todoist)"), "{m}");
    assert!(m.contains("still running"), "{m}");
}

#[test]
fn a_turn_past_its_budget_but_inside_the_slack_is_still_busy() {
    let (r, now) = turn(125, 120);
    assert!(matches!(
        judge(Some(r), None, None, now, &limits()),
        Verdict::Busy(_)
    ));
}

#[test]
fn a_turn_past_budget_plus_slack_is_stuck_and_names_the_plugin() {
    let (r, now) = turn(131, 120);
    let v = judge(Some(r), None, None, now, &limits());
    let Verdict::Stuck(m) = v else {
        panic!("{v:?}")
    };
    assert!(
        m.contains("Todoist (run.avelino.todoist) stopped responding"),
        "{m}"
    );
    assert!(m.contains("120 s"), "{m}");
}

/// The turn's own budget decides, not the request's kind or the queue: a
/// 15 s activation is stuck at 26 s while a 120 s command is not.
#[test]
fn the_turns_own_budget_decides() {
    let (mut r, now) = turn(26, 15);
    r.kind = TurnKind::Activate;
    assert!(matches!(
        judge(Some(r), None, None, now, &limits()),
        Verdict::Stuck(_)
    ));
    let (r, now) = turn(26, 120);
    assert!(matches!(
        judge(Some(r), None, None, now, &limits()),
        Verdict::Busy(_)
    ));
}

#[test]
fn nothing_running_and_no_request_is_idle() {
    let now = Instant::now() + NOW_OFFSET;
    assert_eq!(judge(None, None, None, now, &limits()), Verdict::Idle);
}

#[test]
fn a_request_with_no_turn_is_busy_until_its_own_kinds_budget_plus_slack() {
    let now = Instant::now() + NOW_OFFSET;
    let w = working(TurnKind::View, 39, now);
    assert!(matches!(
        judge(None, None, Some(&w), now, &limits()),
        Verdict::Busy(_)
    ));
    let w = working(TurnKind::View, 41, now);
    let v = judge(None, None, Some(&w), now, &limits());
    let Verdict::Stuck(m) = v else {
        panic!("{v:?}")
    };
    assert!(m.contains("run.avelino.todoist stopped responding"), "{m}");
}

/// A sweep over many plugins is long and healthy: each turn that ends is
/// progress, so the stall is counted from the last one.
#[test]
fn a_turn_that_just_ended_is_progress() {
    let now = Instant::now() + NOW_OFFSET;
    let w = working(TurnKind::Hook, 300, now);
    let last = now - Duration::from_secs(5);
    assert!(matches!(
        judge(None, Some(last), Some(&w), now, &limits()),
        Verdict::Busy(_)
    ));
}

#[test]
fn a_request_nobody_names_is_the_plugin_host() {
    let now = Instant::now() + NOW_OFFSET;
    let mut w = working(TurnKind::View, 100, now);
    w.plugin = None;
    let Verdict::Stuck(m) = judge(None, None, Some(&w), now, &limits()) else {
        panic!()
    };
    assert!(m.starts_with("the plugin host stopped responding"), "{m}");
}

#[test]
fn a_request_is_taken_or_cancelled_never_both() {
    let g = Gate::new();
    assert!(g.claim());
    assert!(!g.cancel(), "the thread already has it");

    let g = Gate::new();
    assert!(g.cancel());
    assert!(!g.claim(), "the caller already left");
}

#[test]
fn the_budget_of_a_kind_is_the_last_override_or_the_default() {
    let l = PluginLimits {
        budgets: vec![
            (TurnKind::Hook, Duration::from_secs(1)),
            (TurnKind::Hook, Duration::from_secs(2)),
        ],
        ..PluginLimits::default()
    };
    assert_eq!(l.budget(TurnKind::Hook), Duration::from_secs(2));
    assert_eq!(l.budget(TurnKind::View), limits::budget(TurnKind::View));
}

#[test]
fn each_kind_of_call_waits_as_long_as_its_policy_says() {
    let p = WaitPolicy {
        quick: Duration::from_secs(1),
        run: Duration::from_secs(2),
        ..WaitPolicy::default()
    };
    assert_eq!(Wait::Quick.in_line(&p), Duration::from_secs(1));
    assert_eq!(Wait::Run.in_line(&p), Duration::from_secs(2));
    assert_eq!(
        Wait::Patient.in_line(&p),
        Duration::MAX,
        "a busy thread is waited out, only a stuck one gives up"
    );
}

#[test]
fn a_caller_that_cannot_show_an_error_gets_an_empty_answer() {
    assert!(Unanswered::Busy("busy".into())
        .or_default::<Vec<u8>>()
        .is_empty());
    assert_eq!(
        Unanswered::Stuck("stuck".into()).or_default::<Option<u8>>(),
        None
    );
    assert!(!Unanswered::NoReply.or_default::<bool>());
}

#[test]
fn a_caller_that_can_show_an_error_gets_the_words() {
    assert_eq!(
        Unanswered::Unavailable.into_message(),
        "plugin host unavailable"
    );
    assert_eq!(
        Unanswered::NoReply.into_message(),
        "plugin host did not reply"
    );
    assert_eq!(Unanswered::Busy("b".into()).into_message(), "b");
    assert_eq!(Unanswered::Stuck("s".into()).into_message(), "s");
}

fn run_command_request(plugin: &str) -> PluginRequest {
    let (reply, _rx) = mpsc::channel();
    PluginRequest::RunCommand {
        plugin_id: plugin.into(),
        command_id: "go".into(),
        page: None,
        reply,
    }
}

/// The request the thread took is judged by its own kind and plugin, and a
/// request that ended is no longer anyone's work in progress.
#[test]
fn the_thread_publishes_its_request_and_clears_it() {
    let activity = Activity::new(TurnWatch::new());
    let limits = limits();
    let later = Instant::now() + Duration::from_secs(500);

    assert_eq!(activity.verdict(later, &limits), Verdict::Idle);

    let scope = activity.begin_request(&run_command_request("run.avelino.todoist"));
    let Verdict::Stuck(m) = activity.verdict(later, &limits) else {
        panic!("a request with no turn for 500 s is stuck")
    };
    assert!(
        m.starts_with("run.avelino.todoist stopped responding"),
        "{m}"
    );

    drop(scope);
    assert_eq!(activity.verdict(later, &limits), Verdict::Idle);
}

#[test]
fn a_request_says_what_kind_of_work_it_is_and_which_plugin_it_runs() {
    let (reply, _rx) = mpsc::channel();
    let menu = PluginRequest::ListCommands { reply };
    assert_eq!(menu.turn_kind(), TurnKind::View);
    assert_eq!(menu.plugin_id(), None);

    let run = run_command_request("run.avelino.todoist");
    assert_eq!(run.turn_kind(), TurnKind::Command);
    assert_eq!(run.plugin_id(), Some("run.avelino.todoist"));

    let (reply, _rx) = mpsc::channel();
    let sweep = PluginRequest::SyncHooks { page: None, reply };
    assert_eq!(sweep.turn_kind(), TurnKind::Hook);
}
