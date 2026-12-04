//! The page graph. Registered so the surface matches the desktop's;
//! mobile draws no graph yet, and `Action::OpenGraphView` /
//! `Action::OpenLocalGraph` record that as `Missing`.
outl_tauri_shared::graph_commands!(crate::state::AppState);
