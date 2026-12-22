//! # outl-config
//!
//! Shared user-config for every outl client.
//! The whole point of this crate is one file in one place:
//!
//! ```text
//! ~/.config/outl/config.toml
//! ```
//!
//! The path is **XDG-style even on macOS** — not the platform-native
//! `~/Library/Application Support/…`. outl is keyboard-first and
//! CLI-friendly, and a Mac user dropping into a terminal sees the
//! same `~/.config/outl/config.toml` they'd see on Linux. The TUI
//! and the desktop app read and write the same file; sharing this
//! crate is what guarantees they agree on the schema.
//!
//! ## Schema
//!
//! ```toml
//! managed = false     # set by a package manager (Nix/home-manager) that owns
//!                     # this file; when true every client refuses to rewrite it
//!
//! [workspace]
//! last = "/Users/me/iCloud/outl"
//!
//! [theme]
//! preset = "outl-light"  # any name `outl theme list` prints; the light side of the pair
//! preset_dark = "outl"   # optional; dark side. Omit = falls back to `preset`
//! mode = "auto"          # "light" | "dark" | "auto" (default)
//!
//! [editor]
//! vim_mode = true
//! font_size = 15
//! diagrams = "pele"   # "pele" (default) | "off". GUI mermaid fences. TUI ignores this.
//!
//! [calendar]
//! timezone = "Europe/London"   # IANA name; omit = OS local timezone
//!
//! [sync]
//! transport = "iroh"   # "iroh" (P2P, default) | "file" (iCloud/fs opt-out)
//! relay_url = ""        # optional; empty = outl's default relay (relay.outl.app)
//!
//! [tui]
//! icons = "emoji"        # "emoji" (default) | "nerd-font"
//!
//! [snapshot]
//! enabled = true        # default; long-lived clients write a snapshot periodically
//! op_threshold = 10000  # write after this many applied ops
//!
//! [display]
//! backlinks_order = "newest"   # "newest" (default) | "oldest", only the default until a device flips it
//!
//! [telemetry]
//! enabled = true        # default; crash reports only, never note content
//!
//! [plugins]
//! auto_update = false  # default; true applies updates that ask for no new permission
//! ```
//!
//! All fields are optional — missing values fall back to
//! [`Config::default`]. A malformed file still boots on defaults rather
//! than refusing to start; user-pickable preferences aren't worth
//! blocking the app on. What it does **not** do is pretend the file said
//! that: the load carries a [`ConfigSource`] verdict, and [`save`]
//! refuses to write over a file it could not read (issue #284). Writing
//! the whole struct back over an unreadable file is how one bad character
//! plus one UI toggle used to replace every preference with defaults.
//!
//! ## What goes in here vs the op log
//!
//! - **In here**: local-only preferences (vim mode, theme, font size,
//!   last opened workspace path).
//! - **In the op log** (`ops-*.jsonl`): anything that must converge
//!   between devices. Block content, collapsed flags, properties.
//!
//! See the root `CLAUDE.md` invariant #7 — "any state that must
//! converge between devices goes through the op log".

mod atomic;
mod paths;
mod schema;
mod tui;

pub use paths::{config_dir, config_path, plugin_health_dir, theme_dir};
pub use schema::{
    AssetsCfg, BacklinksOrder, BackupCfg, CalendarCfg, Config, DiagramsMode, DisplayCfg, EditorCfg,
    PluginsCfg, RemindersCfg, SnapshotCfg, StorageCfg, SyncConfig, SyncTransportKind, TelemetryCfg,
    ThemeCfg, ThemeMode, WeekStart, WorkspaceCfg,
};
pub use tui::{TuiCfg, TuiIconStyle};

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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
    /// what the file says, so [`save_to`] refuses to overwrite it.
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
    /// A different sentence from [`SaveError::Unreadable`] on purpose:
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

    fn unreadable(path: &Path, detail: String) -> Self {
        Self {
            config: Config::default(),
            source: ConfigSource::Unreadable(detail),
            path: path.to_path_buf(),
        }
    }
}

/// Why a [`save`] did not happen.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// The file on disk could not be read, so writing the whole struct
    /// over it would replace values this process never had with defaults.
    ///
    /// The way out is the file itself — it is a hand-edited file
    /// (`docs/config.md`), it is still byte-for-byte intact, and the
    /// message names it. `outl doctor` reports the same thing.
    #[error(
        "settings not saved: {path} could not be read ({detail}). \
         Fix that file, then try again"
    )]
    Unreadable { path: PathBuf, detail: String },

    /// Creating the directory, writing the scratch file, or renaming it
    /// over `config.toml` failed.
    #[error("could not write {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    /// The `Config` itself could not be encoded as TOML.
    #[error("could not encode the config as TOML: {0}")]
    Encode(#[from] toml::ser::Error),
}

impl SaveError {
    fn io(path: &Path, source: io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

/// Load `config.toml` from the default path, discarding the verdict.
///
/// The convenience for call sites that read one field and have nothing to
/// do about a broken file (`assets.max_bytes`, the backlinks order, the
/// boot timezone). They stay safe because the **write** path re-reads the
/// file and refuses on its own — see [`save_to`]. Anything that can tell
/// the user goes through [`load_result`] instead.
pub fn load() -> Config {
    load_from(&config_path())
}

/// Load from a specific path, discarding the verdict. Exposed mainly for
/// tests; production code should use [`load`] or [`load_result`].
pub fn load_from(path: &Path) -> Config {
    load_result_from(path).config
}

/// Load `config.toml` from the default path **with** the verdict: is this
/// the user's file, or defaults standing in for one?
///
/// Use this wherever the answer changes what the user is told. `load`
/// erased the difference, which is how a parse error became a
/// `tracing::warn!` in a log nobody opens and the user's only signal was
/// the app coming back in light mode (issue #284).
pub fn load_result() -> Loaded {
    load_result_from(&config_path())
}

/// Whether this device consents to crash reporting, answered so that a file
/// we could not read means **no**.
///
/// Every other preference degrades safely through [`load`]: an unreadable
/// `config.toml` falls back to defaults, the user sees stock colours, and
/// nothing has happened that cannot be undone by fixing the file. This one
/// field is different, because its default is `true` and the thing it
/// authorises is sending data off the machine. A user who ran
/// `outl telemetry off` and later picked up a stray bracket in that file —
/// or received it half-written from another device over the file transport —
/// would have had their recorded "no" replaced by the default "yes" on the
/// next launch, with only a `tracing::warn!` to say so.
///
/// So the verdict is consulted, not just the value. `Missing` keeps the
/// default: a first launch has no answer to contradict, and on-by-default is
/// the decision RFC 0377 records. `Unreadable` fails closed, the same
/// direction `outl_telemetry::suppressed_by_ci` argues for — a lost report
/// costs us a crash we never hear about, and the other way costs the user a
/// promise.
///
/// The single owner on purpose: four binaries gate on this, plus the Tauri
/// command behind both GUI toggles, and five callers reading
/// `load().telemetry.enabled` is five chances to reintroduce the fallback.
pub fn telemetry_enabled() -> bool {
    load_result().telemetry_enabled()
}

/// [`load_result`] against a specific path.
///
/// The `tracing::warn!` for an unreadable file is emitted here and not in
/// the private `read_at` below, so the guard inside [`save_to`] does not
/// log the same failure a second time on every write.
pub fn load_result_from(path: &Path) -> Loaded {
    let loaded = read_at(path);
    if let Some(detail) = loaded.error() {
        tracing::warn!(
            "config {} could not be read ({detail}); using defaults",
            path.display()
        );
    }
    loaded
}

/// Read and classify, without logging. The single owner of the three-way
/// verdict: both the load and the save guard go through it, so they cannot
/// disagree about whether a file is readable.
fn read_at(path: &Path) -> Loaded {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Loaded {
                config: Config::default(),
                source: ConfigSource::Missing,
                path: path.to_path_buf(),
            };
        }
        // Anything else — a permission denial, a directory in the way, a
        // half-written file from another device — is a file whose contents
        // we do not have. `Unreadable`, so the write path refuses instead
        // of replacing whatever is there with defaults.
        Err(e) => return Loaded::unreadable(path, e.to_string()),
    };
    match toml::from_str::<Config>(&raw) {
        Ok(config) => Loaded {
            config,
            source: ConfigSource::Parsed,
            path: path.to_path_buf(),
        },
        Err(e) => Loaded::unreadable(path, one_line(&raw, &e)),
    }
}

/// A TOML parse failure squeezed into one line, of the shape
/// `line 4: unclosed table, expected ]`.
///
/// `Display` on a `toml::de::Error` is a four-line snippet with a caret.
/// That is right for a terminal and wrong for a status line or a toast,
/// and this text is what the user reads.
fn one_line(raw: &str, e: &toml::de::Error) -> String {
    let msg = e.message().replace('\n', "; ");
    match e.span().and_then(|s| raw.get(..s.start)) {
        Some(before) => {
            let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
            format!("line {line}: {msg}")
        }
        None => msg,
    }
}

/// Whether an external configuration manager (Nix / home-manager) owns
/// `config.toml`, in which case no client may rewrite it.
///
/// Either signal suffices:
///
/// - the `managed = true` key in the **on-disk** config — what
///   home-manager writes when it generates the file, so the directive
///   travels inside the file it describes;
/// - the `OUTL_CONFIG_MANAGED` environment variable (`1`/`true`/`yes`/`on`)
///   — an escape hatch for a test or container that cannot rewrite the
///   file, mirroring the existing `OUTL_DEVICE_DIR` override.
///
/// Read off the on-disk config, **not** the value a caller hands to
/// [`save`]: the desktop reconstructs a fresh [`Config`] from its flat
/// `Settings` DTO, which need not carry the flag, and the file the
/// package manager owns is the only authority on whether it is owned.
pub fn managed() -> bool {
    if let Ok(v) = std::env::var("OUTL_CONFIG_MANAGED") {
        if matches!(v.as_str(), "1" | "true" | "yes" | "on") {
            return true;
        }
    }
    load().managed
}

/// Save `config` to the default path atomically (hidden scratch file →
/// `config.toml` rename). Creates `~/.config/outl/` if missing.
///
/// Refuses when the file on disk does not parse — see [`save_to`].
///
/// A no-op (returning `Ok`) when [`managed`] reports the file is
/// externally owned. That is what lets Nix/home-manager manage settings
/// completely: the managed config keeps the file a symlink into the Nix
/// store, and the clients — which would otherwise atomically replace it
/// with a regular file on their first write (`workspace.last`, the theme
/// toggle, the backlinks direction) — leave it untouched. Without the
/// gate that rewrite detaches home-manager's symlink, and the next
/// activation aborts with "file exists and cannot be overridden".
pub fn save(config: &Config) -> Result<(), SaveError> {
    if managed() {
        tracing::debug!("config.toml is externally managed; not rewriting it");
        return Ok(());
    }
    save_to(&config_path(), config)
}

/// Save to a specific path. Exposed mainly for tests.
///
/// **Refuses to write over a config it cannot read.** Every caller does
/// `load()` → mutate one field → `save()`, and `save` writes the whole
/// struct, so writing over a file that failed to parse replaces the
/// user's theme, `vim_mode`, timezone and `[sync] transport` with
/// defaults — one bad character plus one UI toggle and the original is
/// gone (issue #284). The check lives here rather than in the callers
/// because a caller that loaded hours ago, or never loaded at all, cannot
/// answer it. There is no `force` variant: the escape hatch is the file,
/// which is hand-editable by design and still intact.
///
/// Publishes by rename: write a hidden sibling scratch file, `fsync` it,
/// `rename` it over `path`, then `fsync` the parent directory so the
/// rename itself is durable. Both `fsync`s matter for this file — a
/// config that comes back zero-length after a power loss silently resets
/// the user to defaults (theme, vim mode, last workspace), and the old
/// code had neither.
///
/// **The scratch name is unique per call** — see `atomic::tmp_path`. A shared
/// one made concurrent saves publish a zero-byte config, which this
/// crate reads back as a valid config of all defaults.
///
/// The scratch file is owned by a `TempFile` guard, so it is unlinked
/// on every in-process exit path instead of being left next to the real
/// config on the first transient error. What a *killed* process leaves
/// behind is swept by `atomic::sweep_stale_scratch`.
pub fn save_to(path: &Path, config: &Config) -> Result<(), SaveError> {
    if let ConfigSource::Unreadable(detail) = read_at(path).source {
        return Err(SaveError::Unreadable {
            path: path.to_path_buf(),
            detail,
        });
    }

    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| SaveError::io(dir, e))?;
    }
    atomic::publish(path, &toml::to_string_pretty(config)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atomic::test_support::leftover_temps;
    use std::path::PathBuf;
    use tempfile::TempDir;

    #[test]
    fn load_returns_defaults_when_missing() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("nope.toml");
        let cfg = load_from(&path);
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn save_then_load_roundtrips() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("config.toml");
        let mut cfg = Config::default();
        cfg.workspace.last = Some(PathBuf::from("/tmp/ws"));
        cfg.theme.preset = "dracula".into();
        cfg.editor.vim_mode = false;
        cfg.editor.font_size = 18;

        save_to(&path, &cfg).unwrap();
        let back = load_from(&path);
        assert_eq!(back.workspace.last, Some(PathBuf::from("/tmp/ws")));
        assert_eq!(back.theme.preset, "dracula");
        assert!(!back.editor.vim_mode);
        assert_eq!(back.editor.font_size, 18);
    }

    /// The guard, reached through the API a client actually calls.
    ///
    /// The byte-for-byte assertions live in
    /// `tests/unreadable_config.rs`; this one pins that a directory in
    /// place of the file is classified the same way as a syntax error —
    /// unreadable is "we do not have these bytes", not "the TOML is bad".
    #[test]
    fn a_config_we_cannot_even_read_refuses_the_save() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("config.toml");
        fs::create_dir(&path).unwrap();

        let err = save_to(&path, &Config::default()).expect_err("must refuse");
        assert!(matches!(err, SaveError::Unreadable { .. }), "{err:?}");
        assert_eq!(leftover_temps(tmp.path()), Vec::<PathBuf>::new());
    }

    #[test]
    fn load_falls_back_on_corrupted_toml() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("bad.toml");
        fs::write(&path, "[unclosed").unwrap();
        let cfg = load_from(&path);
        assert_eq!(cfg, Config::default());
    }

    /// `toml::to_string_pretty` emits scalar fields before tables, so the
    /// top-level `managed` key must land **before** `[workspace]`. After a
    /// table it would re-parse as `[workspace].managed`, silently dropping
    /// the directive. This is the guard for `managed` staying the first
    /// field of [`Config`].
    #[test]
    fn managed_is_the_first_key_in_serialised_toml() {
        let cfg = Config {
            managed: true,
            ..Config::default()
        };
        let body = toml::to_string_pretty(&cfg).unwrap();
        let managed_at = body.find("managed").expect("`managed` is emitted");
        let first_table = body.find("[workspace]").expect("[workspace] is emitted");
        assert!(
            managed_at < first_table,
            "`managed` must precede the first table, got:\n{body}"
        );
        assert!(body.contains("managed = true"));
    }

    #[test]
    fn managed_round_trips_and_defaults_false() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("config.toml");
        let cfg = Config {
            managed: true,
            ..Config::default()
        };
        save_to(&path, &cfg).unwrap();
        assert!(load_from(&path).managed, "managed=true must round-trip");

        save_to(&path, &Config::default()).unwrap();
        assert!(
            !load_from(&path).managed,
            "an absent `managed` key must default to false"
        );
    }

    /// The gate that lets home-manager own `config.toml`: while managed,
    /// [`save`] must not rewrite the file. Folded into one test because
    /// `XDG_CONFIG_HOME` / `OUTL_CONFIG_MANAGED` are process-wide — the
    /// same constraint that packs `outl-sync-iroh`'s lease scenarios into
    /// a single `#[test]`.
    #[test]
    fn save_honours_the_managed_directive() {
        let tmp = TempDir::new().unwrap();
        std::env::set_var("XDG_CONFIG_HOME", tmp.path());

        // Managed via the env escape hatch: `save` must be a no-op, leaving
        // whatever the package manager put on disk untouched.
        std::env::set_var("OUTL_CONFIG_MANAGED", "1");
        let dir = tmp.path().join("outl");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        fs::write(&path, "# sentinel from nix\n").unwrap();
        save(&Config {
            theme: ThemeCfg {
                preset: "dracula".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# sentinel from nix\n",
            "a managed config must never be rewritten"
        );

        std::env::remove_var("OUTL_CONFIG_MANAGED");

        // The on-disk directive (what home-manager actually writes) must
        // protect the file even with the env escape hatch unset: saving a
        // caller-supplied unmanaged config over a `managed = true` file
        // leaves the bytes untouched.
        let managed_body = "managed = true\n# sentinel from nix\n";
        fs::write(&path, managed_body).unwrap();
        save(&Config::default()).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            managed_body,
            "an on-disk managed = true must survive an unmanaged save"
        );

        // On Unix the managed file is a symlink into the Nix store. The
        // gate must leave that symlink in place — an atomic-rename save
        // would replace it with a regular file and detach the next
        // activation.
        #[cfg(unix)]
        {
            let target = tmp.path().join("managed-config.toml");
            fs::write(&target, managed_body).unwrap();
            fs::remove_file(&path).unwrap();
            std::os::unix::fs::symlink(&target, &path).unwrap();
            save(&Config::default()).unwrap();
            assert!(
                fs::symlink_metadata(&path)
                    .unwrap()
                    .file_type()
                    .is_symlink(),
                "a managed symlink must survive save"
            );
            assert_eq!(fs::read_link(&path).unwrap(), target);
            assert_eq!(fs::read_to_string(&path).unwrap(), managed_body);
            fs::remove_file(&path).unwrap();
        }

        // Unmanaged: the same `save` now writes through the default path.
        fs::write(&path, "# unmanaged\n").unwrap();
        let cfg = Config {
            theme: ThemeCfg {
                preset: "gruvbox".into(),
                ..Default::default()
            },
            ..Config::default()
        };
        save(&cfg).unwrap();
        assert_eq!(
            load_from(&path).theme.preset,
            "gruvbox",
            "an unmanaged save must land on disk"
        );

        std::env::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn partial_toml_uses_field_defaults() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("partial.toml");
        fs::write(
            &path,
            r#"
[theme]
preset = "nord"
"#,
        )
        .unwrap();
        let cfg = load_from(&path);
        assert_eq!(cfg.theme.preset, "nord");
        // Editor + workspace fall back to defaults.
        assert!(cfg.editor.vim_mode);
        assert_eq!(cfg.editor.font_size, 15);
        assert!(cfg.workspace.last.is_none());
    }
}
