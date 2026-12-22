use super::*;
use crate::permission::Permission;

const H: u64 = 60 * 60 * 1000;

#[test]
fn a_new_schedule_is_due() {
    assert!(UpdateSchedule::new().due(0));
    assert!(UpdateSchedule::new().due(1_000));
}

#[test]
fn a_good_answer_holds_the_next_check_for_24_hours() {
    let mut s = UpdateSchedule::new();
    s.ok(10 * H);
    assert!(!s.due(10 * H));
    assert!(!s.due(10 * H + 24 * H - 1));
    assert!(s.due(10 * H + 24 * H));
}

#[test]
fn a_failure_holds_the_next_check_for_an_hour() {
    let mut s = UpdateSchedule::new();
    s.failed(5 * H);
    assert!(!s.due(5 * H + H - 1));
    assert!(s.due(5 * H + H));
}

#[test]
fn a_failure_after_a_good_answer_shortens_the_wait() {
    let mut s = UpdateSchedule::new();
    s.ok(0);
    s.failed(30 * H);
    assert!(s.due(31 * H));
}

#[test]
fn reset_makes_it_due_at_once() {
    let mut s = UpdateSchedule::new();
    s.ok(100);
    s.reset();
    assert!(s.due(100));
}

#[test]
fn a_clock_that_went_back_is_due() {
    let mut s = UpdateSchedule::new();
    s.ok(100 * H);
    assert!(s.due(50 * H));
}

fn update(id: &str, new_permissions: &[&str]) -> PluginUpdate {
    PluginUpdate {
        id: id.into(),
        name: format!("name of {id}"),
        installed: "0.1.0".into(),
        latest: "0.2.0".into(),
        new_permissions: new_permissions.iter().map(|p| (*p).into()).collect(),
    }
}

fn updated(u: &PluginUpdate) -> Result<UpdateOutcome, String> {
    Ok(UpdateOutcome::Updated {
        name: u.name.clone(),
        version: u.latest.clone(),
    })
}

#[test]
fn with_auto_off_nothing_is_applied() {
    let list = vec![update("a", &[]), update("b", &["write-page"])];
    let report = update_cycle(list.clone(), false, |_| panic!("applied with auto off"));
    assert_eq!(report.remaining, list);
    assert!(report.updated.is_empty() && report.failed.is_empty());
}

#[test]
fn with_auto_on_an_update_that_asks_nothing_new_is_applied_and_leaves_the_list() {
    let report = update_cycle(vec![update("a", &[]), update("b", &[])], true, updated);
    assert!(report.remaining.is_empty());
    assert_eq!(
        report.updated,
        vec![
            ("name of a".to_string(), "0.2.0".to_string()),
            ("name of b".to_string(), "0.2.0".to_string())
        ]
    );
}

#[test]
fn it_never_applies_one_with_new_permissions() {
    let mut applied = Vec::new();
    let report = update_cycle(
        vec![update("a", &[]), update("b", &["network:evil.example"])],
        true,
        |u| {
            applied.push(u.id.clone());
            updated(u)
        },
    );
    assert_eq!(applied, vec!["a"]);
    assert_eq!(
        report.remaining,
        vec![update("b", &["network:evil.example"])]
    );
}

#[test]
fn a_manifest_that_asks_for_more_than_the_index_stays_for_a_click() {
    let report = update_cycle(vec![update("a", &[])], true, |u| {
        Ok(UpdateOutcome::NeedsApproval {
            name: u.name.clone(),
            version: u.latest.clone(),
            permissions: vec![Permission::WritePage],
        })
    });
    assert_eq!(report.remaining, vec![update("a", &[])]);
    assert!(report.updated.is_empty() && report.failed.is_empty());
}

#[test]
fn an_error_stays_in_the_list_and_does_not_stop_the_others() {
    let report = update_cycle(vec![update("a", &[]), update("b", &[])], true, |u| {
        if u.id == "a" {
            Err("disk full".into())
        } else {
            updated(u)
        }
    });
    assert_eq!(report.remaining, vec![update("a", &[])]);
    assert_eq!(
        report.failed,
        vec![("a".to_string(), "disk full".to_string())]
    );
    assert_eq!(report.updated.len(), 1);
}
