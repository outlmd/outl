//! Wire-format adapter between the Solid frontend and the shared
//! [`outl_config::Config`] file at `~/.config/outl/config.toml`.
//!
//! The frontend continues to see a flat shape (`last_workspace`,
//! `vim_mode`, `theme`, `font_size`) because that's what the
//! `SettingsModal` was built around and there's no value in
//! reshuffling the JSON wire mid-flight. Internally we convert to /
//! from the structured `Config` so the on-disk file stays human-
//! editable and the TUI can read the same source of truth.

use serde::{Deserialize, Serialize};

use outl_config::{
    BacklinksOrder, Config, DiagramsMode, DisplayCfg, EditorCfg, SyncConfig, SyncTransportKind,
    ThemeCfg, WeekStart, WorkspaceCfg,
};

fn default_diagrams() -> String {
    "pele".to_string()
}

fn parse_diagrams(s: &str) -> DiagramsMode {
    match s {
        "off" => DiagramsMode::Off,
        _ => DiagramsMode::Pele,
    }
}

fn diagrams_str(mode: DiagramsMode) -> String {
    match mode {
        DiagramsMode::Pele => "pele",
        DiagramsMode::Off => "off",
    }
    .to_string()
}

/// Parse the flat wire string into a transport kind. Anything that isn't an
/// explicit `"file"` opt-out (including an empty string from an older frontend)
/// resolves to iroh — P2P is the default.
fn parse_transport(s: &str) -> SyncTransportKind {
    match s {
        "file" => SyncTransportKind::File,
        _ => SyncTransportKind::Iroh,
    }
}

/// Render a transport kind to the lowercase wire string the frontend uses.
fn transport_str(t: SyncTransportKind) -> String {
    match t {
        SyncTransportKind::File => "file",
        SyncTransportKind::Iroh => "iroh",
    }
    .to_string()
}

/// Parse the flat wire string into a backlinks order. Anything that isn't an
/// explicit `"oldest"` resolves to newest — the product default (issue #142).
fn parse_backlinks_order(s: &str) -> BacklinksOrder {
    match s {
        "oldest" => BacklinksOrder::Oldest,
        _ => BacklinksOrder::Newest,
    }
}

/// Render a backlinks order to the lowercase wire string the frontend uses.
fn backlinks_order_str(o: BacklinksOrder) -> String {
    match o {
        BacklinksOrder::Newest => "newest",
        BacklinksOrder::Oldest => "oldest",
    }
    .to_string()
}

/// Parse the flat wire string into a theme mode. Anything that isn't an
/// explicit `"light"` or `"dark"` resolves to `Auto` — matches
/// `ThemeMode::default()`, so an empty/unknown string from an older
/// frontend keeps today's behaviour.
fn parse_theme_mode(s: &str) -> outl_config::ThemeMode {
    match s {
        "light" => outl_config::ThemeMode::Light,
        "dark" => outl_config::ThemeMode::Dark,
        _ => outl_config::ThemeMode::Auto,
    }
}

/// Render a theme mode to the lowercase wire string the frontend uses.
fn theme_mode_str(m: outl_config::ThemeMode) -> String {
    match m {
        outl_config::ThemeMode::Light => "light",
        outl_config::ThemeMode::Dark => "dark",
        outl_config::ThemeMode::Auto => "auto",
    }
    .to_string()
}

/// Flat shape the Solid frontend's `Settings` interface
/// (`crates/outl-desktop/src/lib/api.ts`) expects. Matches what
/// `SettingsModal.tsx` reads and writes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether an external configuration manager (Nix / home-manager) owns
    /// `config.toml`, so no setting the user changes here can be persisted.
    ///
    /// Display-only: the frontend reads it to show a "managed by Nix" notice and
    /// disable Save. It is **not** round-tripped into [`Config`] — [`outl_config::save`]
    /// gates on the on-disk directive and `OUTL_CONFIG_MANAGED` (see
    /// [`outl_config::managed`]), not on this field, so a reconstructed DTO can
    /// never write the file back over its owner. `load` sets it to that exact
    /// verdict; `From<Config>` projects the raw file field for faithful round-trips.
    pub managed: bool,
    pub last_workspace: Option<std::path::PathBuf>,
    /// Defaults to `true` — outl is keyboard-first and the same
    /// behaviour ships in the TUI.
    pub vim_mode: bool,
    /// Palette preset name — a built-in or one from `~/.config/outl/themes/`.
    /// Default `"outl-light"`. The light side of the RFC 0022 pair, and the
    /// only side used when `theme_mode == "light"`.
    pub theme: String,
    /// The dark side of the RFC 0022 pair, used when `theme_mode ==
    /// "dark"` or `"auto"` resolves dark. Always a concrete preset
    /// name here (never empty) — `From<Config>` resolves it through
    /// `ThemeCfg::dark()`, which already falls back to `theme` for a
    /// config that never set a second preset.
    pub theme_dark: String,
    /// Which side of the pair to render: `"light"`, `"dark"`, or
    /// `"auto"` (default) to follow the OS appearance setting.
    pub theme_mode: String,
    /// Outline font size in pixels.
    pub font_size: u32,
    /// Sync transport: `"iroh"` (P2P, default) or `"file"` (iCloud /
    /// shared filesystem opt-out). The Sync panel writes this.
    pub sync_transport: String,
    /// The `config.toml` **default** direction (`"newest"` / `"oldest"`,
    /// issue #142), used only by a workspace that never set one; the toggle
    /// writes the workspace's synced value (RFC 0683). `save` restores it
    /// from disk, so a modal write can't clobber it.
    pub backlinks_order: String,
    /// Whether this device registers OS notifications for `remind::`
    /// rules. Defaults **on**: writing `remind::` on a block is
    /// already the opt-in, and a device with no rules never fires (so
    /// it never prompts for permission either). Off keeps the rules
    /// tracked and listed without ever interrupting.
    pub reminders_enabled: bool,
    /// Quiet-hours window as `"22:00-07:00"`, or `""` for none. A fire
    /// landing inside it is pushed to the window's end.
    pub reminders_quiet_hours: String,
    /// Mermaid fences: `"pele"` (default) or `"off"`. An empty or
    /// unknown string from an older frontend stays on Pele.
    #[serde(default = "default_diagrams")]
    pub diagrams: String,
    /// `[calendar] journal_title_format`, raw as written; `""` means unset
    /// (the default `YYYY-MM-DD`). Display only. Validated by
    /// `update_settings` before it is saved.
    pub journal_title_format: String,
    /// `[calendar] week_start`: `""` is unset (Auto, each surface keeps its
    /// historical first day), otherwise `"monday"` or `"sunday"`. Applies live.
    pub week_start: String,
    /// `[calendar] timezone`: `""` is the OS local zone, otherwise an IANA
    /// name. A changed value is validated on save and applies the next time
    /// outl starts (the clock is a first-call-wins `OnceLock`).
    pub timezone: String,
    /// Absolute path of `config.toml`, for the "edit by hand" footer.
    /// Display-only like `managed`: `load` fills it, a save ignores the
    /// client's copy.
    pub config_path: String,
}

pub(crate) fn parse_week_start(s: &str) -> Option<WeekStart> {
    match s.trim() {
        "monday" => Some(WeekStart::Monday),
        "sunday" => Some(WeekStart::Sunday),
        _ => None,
    }
}

fn week_start_str(w: Option<WeekStart>) -> String {
    match w {
        Some(WeekStart::Monday) => "monday",
        Some(WeekStart::Sunday) => "sunday",
        None => "",
    }
    .to_string()
}

impl Settings {
    /// Default values used when `config.toml` doesn't exist yet.
    /// Mirrors `Config::default()` field-for-field.
    pub fn fresh() -> Self {
        Config::default().into()
    }
}

impl From<Config> for Settings {
    fn from(c: Config) -> Self {
        // Resolve `dark()` (never the raw `Option`) and read `mode`
        // before moving `preset` out of `c.theme` below — both borrow
        // `c.theme` immutably and `dark()`'s fallback needs `preset`
        // still in place.
        let theme_dark = c.theme.dark().to_string();
        let theme_mode = theme_mode_str(c.theme.mode);
        Self {
            managed: c.managed,
            last_workspace: c.workspace.last,
            vim_mode: c.editor.vim_mode,
            theme: c.theme.preset,
            theme_dark,
            theme_mode,
            font_size: c.editor.font_size,
            sync_transport: transport_str(c.sync.transport),
            backlinks_order: backlinks_order_str(c.display.backlinks_order),
            reminders_enabled: c.reminders.enabled,
            reminders_quiet_hours: c.reminders.quiet_hours.unwrap_or_default(),
            diagrams: diagrams_str(c.editor.diagrams),
            journal_title_format: c.calendar.journal_title_format.unwrap_or_default(),
            week_start: week_start_str(c.calendar.week_start),
            timezone: c.calendar.timezone.unwrap_or_default(),
            // Filled by `load`; a bare `Config` has no path of its own.
            config_path: String::new(),
        }
    }
}

impl From<Settings> for Config {
    fn from(s: Settings) -> Self {
        Self {
            // Display flag on the DTO; `restore_unmodeled_sections` overwrites it
            // from disk before any write, so the modal can never set this itself.
            managed: s.managed,
            workspace: WorkspaceCfg {
                last: s.last_workspace,
            },
            theme: ThemeCfg {
                preset: s.theme,
                // Always `Some`, never restored back to `None`: the
                // modal now owns the whole pair, and `Settings::theme_dark`
                // is always a concrete preset name (see its doc comment).
                // A config that only ever had `preset` therefore gets an
                // explicit `preset_dark` equal to it on the first modal
                // save, rather than staying implicit — a one-time,
                // behaviour-preserving rewrite of the file: `dark()`
                // already resolved to the same value either way, so
                // nothing the client renders changes. The alternative
                // (writing `None` back when `theme_dark == theme`) would
                // require guessing whether the user meant to pin the pair
                // or just hadn't touched it, which is exactly the
                // ambiguity this DTO change removes.
                preset_dark: Some(s.theme_dark),
                mode: parse_theme_mode(&s.theme_mode),
            },
            editor: EditorCfg {
                vim_mode: s.vim_mode,
                font_size: s.font_size,
                diagrams: parse_diagrams(&s.diagrams),
            },
            // The modal owns all of `[calendar]` (format, week start,
            // timezone); `restore_unmodeled_sections` keeps them from cfg.
            calendar: outl_config::CalendarCfg {
                journal_title_format: Some(s.journal_title_format.trim().to_string())
                    .filter(|f| !f.is_empty()),
                week_start: parse_week_start(&s.week_start),
                timezone: Some(s.timezone.trim().to_string()).filter(|t| !t.is_empty()),
            },
            sync: SyncConfig {
                transport: parse_transport(&s.sync_transport),
                // relay_url isn't modeled in the flat Settings; `save` restores
                // the on-disk value so editing the transport doesn't drop it.
                relay_url: None,
            },
            // `[tui]` is TUI-only; the desktop doesn't model it. `save`
            // restores it from disk so hand-set `mouse_capture` or
            // `icons` survive a settings write (same pattern as
            // `[calendar]`).
            tui: outl_config::TuiCfg::default(),
            // `[snapshot]` is core-managed; the desktop doesn't model it.
            // `save` restores it from disk so a hand-set policy survives a
            // settings write (same pattern as `[calendar]` / `[tui]`).
            snapshot: outl_config::SnapshotCfg::default(),
            // `[storage]` is core-managed (LRU cap for JsonlStorage);
            // same restore-on-save pattern as the other core sections.
            storage: outl_config::StorageCfg::default(),
            // `[display]` is only the outl-backlinks-order default, not edited by
            // the modal; `save` restores it from disk (like `[calendar]`).
            display: DisplayCfg {
                backlinks_order: parse_backlinks_order(&s.backlinks_order),
            },
            // `[assets]` (upload size cap) is core-managed; the desktop
            // doesn't model it. `save` restores it from disk so a
            // hand-set `max_bytes` survives a settings write (same
            // restore-on-save pattern as `[calendar]` / `[tui]`).
            assets: outl_config::AssetsCfg::default(),
            // `[backup]` is not modelled in the flat Settings either.
            // `save` restores it from disk so a settings write can never
            // silently turn a user's backups off (same restore-on-save
            // pattern as `[calendar]` / `[assets]`).
            backup: outl_config::BackupCfg::default(),
            // `[reminders]` IS modelled here — the feature is opt-in and
            // the settings modal is where the user turns it on, so
            // unlike `[calendar]` / `[tui]` it must not be restored
            // from disk on save (that would make the toggle inert).
            reminders: outl_config::RemindersCfg {
                enabled: s.reminders_enabled,
                quiet_hours: Some(s.reminders_quiet_hours).filter(|q| !q.trim().is_empty()),
            },
            // `[telemetry]` (the crash-reporting opt-out) is deliberately
            // NOT modelled in the flat Settings. It follows the
            // `backlinks_order` pattern instead: a dedicated
            // `set_telemetry_enabled` command owns the write, and `save`
            // restores the section from disk so a modal save can never
            // clobber it. That is what makes this default harmless — it is
            // cancelled by the restore line in
            // `restore_unmodeled_sections`, and without that line every
            // modal save would flip a user's opt-out back on, since the
            // default here is `true`.
            //
            // Do NOT "fix" this by modelling the field and deleting the
            // restore: a consent flag read at process start, before a
            // workspace exists, has one writer on purpose.
            telemetry: outl_config::TelemetryCfg::default(),
            // `[plugins]` is not modelled in the flat Settings: the plugin
            // marketplace owns the write (`plugin_auto_update_set`), and
            // `save` restores it from disk like `[telemetry]`.
            plugins: outl_config::PluginsCfg::default(),
        }
    }
}

/// Refuse a **changed** `[calendar]` value that cannot work, before anything is
/// written. An unchanged one (even if invalid, e.g. hand-edited) must not block
/// other settings, so the guard compares against what is currently saved.
pub fn validate_calendar_change(next: &Settings, current: &Settings) -> Result<(), String> {
    if next.journal_title_format.trim() != current.journal_title_format.trim() {
        outl_actions::JournalTitleFormat::from_setting(&next.journal_title_format)
            .map_err(|e| format!("[calendar] journal_title_format: {e}"))?;
    }
    if next.timezone.trim() != current.timezone.trim() {
        outl_actions::validate_timezone(&next.timezone)
            .map_err(|e| format!("[calendar] timezone: {e}"))?;
    }
    Ok(())
}

/// Load `config.toml` from `~/.config/outl/` and project to the
/// flat wire shape. Missing / malformed file = defaults — the
/// `outl-config` crate already logs the parse error.
///
/// The `_app_config_dir` parameter is kept for the AppState
/// signature (other modules read it for the actor file location)
/// but the config itself ignores it; the path is XDG-driven.
pub fn load(_app_config_dir: &std::path::Path) -> Settings {
    let mut s: Settings = outl_config::load().into();
    // The gate's exact verdict (on-disk directive ∪ `OUTL_CONFIG_MANAGED`), so
    // the modal shows the notice for precisely the condition that blocks Save.
    s.managed = outl_config::managed();
    s.config_path = outl_config::config_path().display().to_string();
    s
}

/// Overwrite the sections of `cfg` that the flat `Settings` wire shape
/// doesn't model with whatever is currently on disk (`on_disk`), so a
/// settings-modal save can only ever touch the fields it actually owns.
///
/// Split out from [`save`] as a pure function (no I/O) so the
/// restore-on-save contract for each section — including the
/// `[theme]` pair added in RFC 0022 — can be pinned by a unit test
/// without touching the real `~/.config/outl/config.toml`.
fn restore_unmodeled_sections(cfg: &mut Config, on_disk: &Config) {
    // The top-level `managed` directive belongs to whoever installed this file
    // (Nix / home-manager), never to the modal — restore it so a settings write
    // can never clear the flag out from under its owner. [`outl_config::save`]
    // additionally refuses outright while it is set; this keeps the DTO's
    // display-only field from leaking into the bytes that would be written
    // should the gate ever not fire.
    cfg.managed = on_disk.managed;
    // The flat `Settings` carries the transport choice (the Sync panel
    // writes it), so `into()` already set `cfg.sync.transport`. It does NOT
    // model `relay_url`, so restore it from disk in one
    // read — otherwise saving the transport would wipe a custom relay (and
    // two reads could mix fields across a concurrent edit).
    cfg.sync.relay_url = on_disk.sync.relay_url.clone();
    // `[calendar]` is FULLY modelled (`journal_title_format`, `week_start`,
    // `timezone`), so `into()` already set all three and nothing is restored:
    // a blank field clears its key, and restoring from disk would make the
    // modal's edits inert. The one exception is a field the user did not touch
    // in this save: `restore_untouched_calendar` keeps its (possibly newer)
    // on-disk value. A new `[calendar]` field must be modelled there too.
    // `[tui]` is TUI-only (`mouse_capture`, `icons`); the desktop doesn't
    // model it. Restore it so a modal save can't wipe a hand-set icon
    // style or mouse-capture toggle (the `into()` conversion leaves
    // `TuiCfg::default()`, and a default here silently means "emoji").
    cfg.tui = on_disk.tui.clone();
    // `[snapshot]` (boot-cache policy) and `[storage]` are core-managed and
    // not modeled in the flat Settings; restore them so a modal save can't
    // silently flip a hand-set snapshot toggle/threshold or storage choice
    // back to the defaults — the same `[tui]`-style loss these restores exist
    // to prevent.
    cfg.snapshot = on_disk.snapshot.clone();
    cfg.storage = on_disk.storage.clone();
    // `[theme]` (all three fields: `preset`, `preset_dark`, `mode`) is now
    // FULLY modeled in `Settings` — the modal owns the whole pair. Do NOT
    // add a restore-from-disk line for any of them here: that was the
    // previous shape (`preset_dark` / `mode` unmodeled), and restoring them
    // now would silently overwrite whatever the user just picked in the
    // modal with the stale on-disk pair. See `settings.rs`'s theme-pair
    // test for the regression this guards against.
    // `[display]` is only the default direction (the toggle writes the
    // workspace value); restore it so a modal save can't revert it.
    cfg.display = on_disk.display.clone();
    // `[assets]` (upload size cap) is core-managed and not modeled in the
    // flat Settings; restore it so a modal save keeps a custom max_bytes.
    cfg.assets = on_disk.assets.clone();
    // `[backup]` is core-managed and not modeled in the flat Settings.
    // Restoring it matters more than the others: dropping to the default
    // here would be a *silent* change to the user's safety net, and the
    // only way they'd find out is the day they needed it.
    cfg.backup = on_disk.backup.clone();
    // `[telemetry]` is the crash-reporting opt-out, written by the
    // dedicated `set_telemetry_enabled` command (same split as
    // `backlinks_order` above). Restoring it is load-bearing for the same
    // reason as `[backup]`, only sharper: the default is ON, so dropping
    // to it would silently re-enable reporting for someone who turned it
    // off, and the only way they would find out is in the Sentry inbox.
    cfg.telemetry = on_disk.telemetry.clone();
    // `[plugins]` is written by `plugin_auto_update_set`; a modal save must
    // not turn a user's auto-update choice back to the default.
    cfg.plugins = on_disk.plugins.clone();
}

/// Keep the on-disk `[calendar]` value for every field the user did not touch.
///
/// The desktop holds `Settings` in memory and never re-reads `config.toml`, so
/// a hand edit (or another surface) made while it runs is newer than the cache.
/// A field whose incoming value equals what the backend last handed the
/// frontend (`current`) was not changed by this save; writing it would put the
/// stale boot-time value back over the newer one. Only a field that differs
/// from `current` is the user's edit and is written.
fn restore_untouched_calendar(
    cfg: &mut Config,
    on_disk: &Config,
    next: &Settings,
    current: &Settings,
) {
    if next.journal_title_format.trim() == current.journal_title_format.trim() {
        cfg.calendar.journal_title_format = on_disk.calendar.journal_title_format.clone();
    }
    if next.week_start == current.week_start {
        cfg.calendar.week_start = on_disk.calendar.week_start;
    }
    if next.timezone.trim() == current.timezone.trim() {
        cfg.calendar.timezone = on_disk.calendar.timezone.clone();
    }
}

/// Save the flat wire shape as `config.toml`. Same path
/// (`~/.config/outl/config.toml`) regardless of where the OS
/// thinks the app's config directory is.
///
/// Errors when the file on disk failed to parse: `outl_config::save`
/// refuses rather than writing this struct over a config nobody could
/// read (issue #284). That refusal matters most *here*, because
/// `restore_unmodeled_sections` copies the unmodelled sections out of
/// `on_disk` — which, for an unparseable file, is `Config::default()`, so
/// the preservation below faithfully preserves nothing. The `?` carries
/// the reason (path + the TOML line) up to `update_settings`, which hands
/// it to the frontend; the Settings modal shows it in the error toast and
/// stays open.
///
/// `current` is what the backend last handed the frontend; `[calendar]` fields
/// equal to it keep their on-disk value (see `restore_untouched_calendar`).
/// On success `settings` is rewritten to match what landed on disk, so the
/// cache never disagrees with the file.
pub fn save(
    _app_config_dir: &std::path::Path,
    settings: &mut Settings,
    current: &Settings,
) -> anyhow::Result<()> {
    let mut cfg: Config = settings.clone().into();
    let on_disk = outl_config::load();
    restore_unmodeled_sections(&mut cfg, &on_disk);
    restore_untouched_calendar(&mut cfg, &on_disk, settings, current);
    outl_config::save(&cfg)?;
    settings.journal_title_format = cfg.calendar.journal_title_format.unwrap_or_default();
    settings.week_start = week_start_str(cfg.calendar.week_start);
    settings.timezone = cfg.calendar.timezone.unwrap_or_default();
    Ok(())
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "settings_format_tests.rs"]
mod format_tests;
