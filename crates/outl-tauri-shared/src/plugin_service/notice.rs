//! What a plugin run says to the user when it changed nothing.
//!
//! A timer, a bootstrap run or a hook that is stopped by a limit abandons its
//! writes, so `applied` is 0 and the client has nothing to re-read. The line
//! that says why (and the notice the last crash left) must still reach the
//! user, so it goes out on its own event.

use serde::Serialize;

use crate::plugin_dto::PluginRunDto;

/// Event the app emits with a [`PluginNotice`] when a background run has
/// something to tell the user.
pub const PLUGIN_NOTICE_EVENT: &str = "plugin-notice";

/// The lines of a background run, as the webview shows a command's reply:
/// notifications as they are, errors prefixed with `plugin:` by the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluginNotice {
    /// `ctx.ui.notify` messages.
    pub notifications: Vec<String>,
    /// Errors and limit stops.
    pub errors: Vec<String>,
}

/// The notice `run` owes the user, if it has any lines.
pub(crate) fn notice_of(run: &PluginRunDto) -> Option<PluginNotice> {
    if run.notifications.is_empty() && run.errors.is_empty() {
        return None;
    }
    Some(PluginNotice {
        notifications: run.notifications.clone(),
        errors: run.errors.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_that_applied_nothing_but_was_stopped_has_a_notice() {
        let run = PluginRunDto {
            applied: 0,
            errors: vec!["Todoist (run.x): the timer run ran past its limit".into()],
            ..PluginRunDto::default()
        };

        let notice = notice_of(&run).expect("the user must be told");

        assert_eq!(notice.errors, run.errors);
    }

    #[test]
    fn a_quiet_run_has_none() {
        assert!(notice_of(&PluginRunDto::default()).is_none());
    }

    #[test]
    fn a_notification_alone_is_a_notice() {
        let run = PluginRunDto {
            notifications: vec!["synced".into()],
            ..PluginRunDto::default()
        };
        assert_eq!(notice_of(&run).unwrap().notifications, vec!["synced"]);
    }
}
