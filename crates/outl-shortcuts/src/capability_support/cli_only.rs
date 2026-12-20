//! The capabilities only the CLI (and the MCP tools built on it) reaches.

use crate::Capability;

/// Capabilities that no client reaches, because their only surface is
/// the CLI (and the MCP tools built on it).
///
/// `no_capability_is_out_of_reach_on_every_client` would otherwise be
/// right to reject them: a capability nobody can reach is normally a
/// feature that does not exist, and the catalog exists to stop those
/// going unrecorded. A CLI-only capability is the one case where
/// "missing on all three" is a true and useful statement rather than a
/// bug — the feature ships, the surface does not.
///
/// So it is a declared list with a reason, the same shape
/// `outl-tauri-shared`'s `DECLARED_GAPS` uses, rather than a weakened
/// assertion. A row here is a decision; an empty reason is not one.
///
/// **Empty today, and that is the point.** `Capability::Trash` was the
/// only row, retired once the desktop and the TUI reached the trash (#287);
/// the self-retiring test fails if an exemption outlives its reason.
pub const CLI_ONLY: &[(Capability, &str)] = &[];
