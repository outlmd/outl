//! The verdict on a load: is this config the user's, or defaults standing
//! in for a file that could not be read? Reading the file and refusing to
//! overwrite it stay in the crate root.

use std::path::{Path, PathBuf};

use crate::Config;

/// Where the [`Config`] handed back by a load actually came from.
///
/// Three states, because the old return type had one and the difference
/// between them is what the user needs (issue #284): a missing file is a
/// first launch, and an unreadable one is the user's own values sitting
/// on disk where nothing can see them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigSource {
    /// Nothing at this path. First launch — the only state in which
    /// [`Config::default`] is what the user actually asked for.
    Missing,
    /// The file turned into a `Config`. An empty file lands here too:
    /// every field carries a serde default, so `""` is a valid config
    /// that means "all defaults".
    Parsed,
    /// The file is on disk and could not be turned into a `Config` — a
    /// TOML syntax error, a type mismatch, or an I/O error that is not
    /// "not found". The `Config` alongside is defaults, and it is **not**
    /// what the file says, so [`save_to`](crate::save_to) refuses to overwrite it.
    Unreadable(String),
}

/// A [`Config`] plus the answer to "is this the user's, or ours?".
#[derive(Debug, Clone)]
pub struct Loaded {
    /// Always usable: the parsed file, or defaults standing in for one.
    pub config: Config,
    /// Where `config` came from.
    pub source: ConfigSource,
    /// The file this verdict is about, so a client reporting the problem
    /// names the path the load actually read instead of re-deriving one.
    pub path: PathBuf,
}

impl Loaded {
    /// Why the file could not be read, when it could not. One line, so it
    /// fits a TUI status line or a toast.
    pub fn error(&self) -> Option<&str> {
        match &self.source {
            ConfigSource::Unreadable(detail) => Some(detail),
            _ => None,
        }
    }

    /// Whether this device consents to crash reporting, with an
    /// unreadable file counting as **no**.
    ///
    /// The reason this is a method on the verdict rather than a read of
    /// `config.telemetry.enabled` is that the two answers differ exactly
    /// when it matters. `Config::default()` carries `enabled = true`, so
    /// a caller reading the field off an `Unreadable` load turns a
    /// recorded opt-out into consent — silently, on the next launch,
    /// for a user who had typed `outl telemetry off`.
    ///
    /// `Missing` keeps the default on: a first launch has no answer to
    /// contradict. `Unreadable` fails closed, because a lost report
    /// costs us a crash we never hear about and the other direction
    /// costs the user a promise.
    pub fn telemetry_enabled(&self) -> bool {
        self.error().is_none() && self.config.telemetry.enabled
    }

    /// The sentence a client shows the user when the file could not be
    /// read. `None` when there is nothing to say.
    ///
    /// Owned here, not written per client. The TUI status line, `outl
    /// doctor` and any future GUI banner are three surfaces for one fact,
    /// and three copies of a sentence drift in three directions (root
    /// `CLAUDE.md` invariant 12 — "the reason text belongs in the catalog,
    /// not the client").
    ///
    /// A different sentence from [`SaveError::Unreadable`](crate::SaveError::Unreadable) on purpose:
    /// that one answers "why did my change not stick", this one answers
    /// "why is nothing the way I left it". Path first, because it is the
    /// one thing the user has to act on and a narrow status line truncates
    /// the tail.
    pub fn notice(&self) -> Option<String> {
        self.error().map(|detail| {
            format!(
                "{} could not be read ({detail}) — every preference is running on \
                 defaults, and settings will not save until it parses. Nothing has \
                 overwritten the file.",
                self.path.display()
            )
        })
    }

    pub(crate) fn unreadable(path: &Path, detail: String) -> Self {
        Self {
            config: Config::default(),
            source: ConfigSource::Unreadable(detail),
            path: path.to_path_buf(),
        }
    }
}
