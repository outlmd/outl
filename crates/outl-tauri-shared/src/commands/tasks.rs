//! The Tauri command behind the clients' task list.
//!
//! The selection, the ordering and the wire shapes live in
//! [`outl_actions::tasks`]; they moved there so the TUI could reach
//! them ([#454](https://github.com/outlmd/outl/issues/454)). What is
//! left here is the half that needs Tauri: the `AppHost` lookup and
//! the offload, because the index is read off disk and the IPC thread
//! may not do that work.

pub use outl_actions::tasks::{
    collect_open_tasks, OpenTasks, TaskChild, TaskHit, SUBTASK_LIMIT, TASK_LIMIT,
};

use crate::host::AppHost;

/// List the workspace's open tasks.
///
/// Async: it reads the workspace index off disk (the host's shared one
/// when it keeps it, [`crate::disk_index`]), and mobile fires this from the bottom bar on mount — the
/// IPC thread may not do that work ([`crate::offload`]).
pub async fn list_open_tasks<S: AppHost>(state: &S) -> Result<OpenTasks, String> {
    crate::disk_index::offload_with_disk_index(state, "list_open_tasks", move |index| {
        Ok(collect_open_tasks(index.iter_blocks(), index, TASK_LIMIT))
    })
    .await
}
