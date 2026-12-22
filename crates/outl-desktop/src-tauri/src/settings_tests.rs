//! Round-trip and restore tests for `settings.rs`, split out to keep
//! the adapter under the file-size ratchet.

use super::*;
use std::path::PathBuf;

#[test]
fn fresh_matches_config_defaults() {
    let s = Settings::fresh();
    assert!(s.last_workspace.is_none());
    assert!(
        s.vim_mode,
        "vim mode is on by default — outl is keyboard-first"
    );
    assert_eq!(s.theme, "outl-light");
    assert_eq!(s.theme_dark, "outl");
    assert_eq!(s.theme_mode, "auto", "auto is ThemeMode::default()");
    assert_eq!(s.font_size, 15);
    assert_eq!(s.sync_transport, "iroh", "P2P is the default transport");
    assert_eq!(s.backlinks_order, "newest", "newest-first is the default");
    assert!(
        s.reminders_enabled,
        "`remind::` on a block is the opt-in; the switch defaults on"
    );
    assert_eq!(s.reminders_quiet_hours, "");
    assert_eq!(s.diagrams, "pele");
}

#[test]
fn missing_diagrams_on_the_wire_defaults_to_pele() {
    let s: Settings = serde_json::from_str(r#"{"font_size": 18}"#).unwrap();
    assert_eq!(s.diagrams, "pele");
    assert_eq!(s.font_size, 18);
}

#[test]
fn diagrams_off_round_trips_and_unknown_stays_pele() {
    let off = Settings {
        diagrams: "off".into(),
        ..Settings::fresh()
    };
    let cfg: Config = off.into();
    assert_eq!(cfg.editor.diagrams, DiagramsMode::Off);
    let back: Settings = cfg.into();
    assert_eq!(back.diagrams, "off");

    let unknown = Settings {
        diagrams: "nope".into(),
        ..Settings::fresh()
    };
    let cfg: Config = unknown.into();
    assert_eq!(cfg.editor.diagrams, DiagramsMode::Pele);
}

#[test]
fn round_trips_via_config() {
    let s = Settings {
        managed: false,
        last_workspace: Some(PathBuf::from("/tmp/ws")),
        vim_mode: false,
        theme: "dracula".into(),
        theme_dark: "nord".into(),
        theme_mode: "dark".into(),
        font_size: 18,
        sync_transport: "file".into(),
        backlinks_order: "oldest".into(),
        reminders_enabled: true,
        reminders_quiet_hours: "22:00-07:00".into(),
        diagrams: "off".into(),
        journal_title_format: "MMM do, yyyy".into(),
        week_start: "sunday".into(),
        timezone: "Europe/London".into(),
        config_path: String::new(),
    };
    let cfg: Config = s.clone().into();
    let back: Settings = cfg.into();
    assert_eq!(back.last_workspace, s.last_workspace);
    assert_eq!(back.vim_mode, s.vim_mode);
    assert_eq!(back.theme, s.theme);
    assert_eq!(back.theme_dark, s.theme_dark);
    assert_eq!(back.theme_mode, s.theme_mode);
    assert_eq!(back.journal_title_format, s.journal_title_format);
    assert_eq!(back.font_size, s.font_size);
    assert_eq!(back.sync_transport, s.sync_transport);
    assert_eq!(back.backlinks_order, s.backlinks_order);
    assert_eq!(back.reminders_enabled, s.reminders_enabled);
    assert_eq!(back.reminders_quiet_hours, s.reminders_quiet_hours);
    assert_eq!(back.diagrams, s.diagrams);
    assert_eq!(back.week_start, s.week_start);
    assert_eq!(back.timezone, s.timezone);
}

/// Regression test for the RFC 0022 follow-up that added
/// `theme_dark` / `theme_mode` to the flat `Settings` DTO.
///
/// Before this change, `preset_dark` / `mode` weren't modeled at
/// all, so `restore_unmodeled_sections` had to pull both back
/// from disk after every save — otherwise `From<Settings> for
/// Config` would reset them to their literal defaults (`None` /
/// `Auto`) and silently wipe a hand-configured pair. That old
/// test (`save_keeps_the_theme_pair_but_lets_the_modal_pick_the_preset`)
/// pinned exactly that restore.
///
/// Now that the modal owns all three `[theme]` fields, restoring
/// any of them from disk would be the *opposite* bug: it would
/// silently discard whatever the user just picked for `theme_dark`
/// / `theme_mode` in the modal, making those controls appear to do
/// nothing. This test pins the new contract instead: a save must
/// carry the modal's full theme pick through untouched, while a
/// section the modal still doesn't model (`[assets]`, used here
/// as the representative unmodelled section) is still restored
/// from disk.
#[test]
fn save_round_trips_the_whole_theme_pair_and_still_restores_unmodelled_sections() {
    use outl_config::ThemeMode;

    let mut on_disk = Config::default();
    // Stale on-disk pair the modal is about to override.
    on_disk.theme.preset = "logseq-light".into();
    on_disk.theme.preset_dark = Some("outl".into());
    on_disk.theme.mode = ThemeMode::Light;
    // A hand-set value in a still-unmodelled section, distinct from
    // the default, so a lost restore would show up as a mismatch.
    on_disk.assets.max_bytes = 123;

    let modal_settings = Settings {
        theme: "dracula".into(),
        theme_dark: "nord".into(),
        theme_mode: "dark".into(),
        ..Settings::fresh()
    };
    let mut cfg: Config = modal_settings.into();
    restore_unmodeled_sections(&mut cfg, &on_disk);

    assert_eq!(
        cfg.theme.preset, "dracula",
        "the modal's light pick must win over the stale on-disk value"
    );
    assert_eq!(
        cfg.theme.preset_dark,
        Some("nord".to_string()),
        "the modal's dark pick must win — it is modeled now, so it must NOT be restored from disk"
    );
    assert_eq!(
        cfg.theme.mode,
        ThemeMode::Dark,
        "the modal's mode pick must win — it is modeled now, so it must NOT be restored from disk"
    );
    assert_eq!(
        cfg.assets, on_disk.assets,
        "[assets] is unmodelled by Settings and must still be restored from disk"
    );
}

/// Regression pin for the `[tui]` section.
///
/// The `into()` conversion hardcodes `TuiCfg::default()`, whose
/// `icons` is `Emoji`, and the desktop never models `[tui]`. Without
/// a restore line in `restore_unmodeled_sections`, every settings
/// save silently rewrote a hand-set `icons = "nerd-font"` (and
/// `mouse_capture`) back to the defaults — the exact loss the
/// `[calendar]` / `[backup]` restores exist to prevent, and worse
/// here because the default reads as the user's own opt-in.
#[test]
fn save_restores_the_sections_the_desktop_never_models() {
    use outl_config::TuiIconStyle;

    let mut on_disk = Config::default();
    on_disk.tui.icons = TuiIconStyle::NerdFont;
    on_disk.tui.mouse_capture = true;
    on_disk.snapshot.enabled = false;
    on_disk.snapshot.op_threshold = 500;
    on_disk.storage.lru_cap = 5_000;
    // The consent flag, and the one whose default is the opposite of
    // what the user asked for.
    on_disk.telemetry.enabled = false;

    let mut cfg: Config = Settings::fresh().into();
    assert_eq!(
        cfg.tui,
        outl_config::TuiCfg::default(),
        "into() must leave [tui] at defaults — the modal does not model it"
    );
    restore_unmodeled_sections(&mut cfg, &on_disk);

    assert_eq!(
        cfg.tui, on_disk.tui,
        "[tui] is unmodelled by Settings and must be restored from disk — \
         dropping it wipes the user's icon style and mouse-capture opt-in"
    );
    assert_eq!(
        cfg.snapshot, on_disk.snapshot,
        "[snapshot] is unmodelled by Settings and must be restored from disk — \
         dropping it silently flips the boot-cache policy back to the defaults"
    );
    assert_eq!(
        cfg.storage, on_disk.storage,
        "[storage] is unmodelled by Settings and must be restored from disk — \
         dropping it silently flips the op-log LRU cap back to the default"
    );
    assert_eq!(
        cfg.telemetry, on_disk.telemetry,
        "[telemetry] is the crash-reporting consent flag and must be restored \
         from disk — `TelemetryCfg::default()` is ON, so dropping this line \
         turns every unrelated Settings save into an opt-in the user never \
         gave (RFC 0377). The comment above `restore_unmodeled_sections` says \
         not to model the field instead; this assertion is what makes that \
         comment fail loudly rather than quietly"
    );
}

#[test]
fn from_config_projects_the_managed_flag() {
    let cfg = Config {
        managed: true,
        ..Config::default()
    };
    let s: Settings = cfg.into();
    assert!(
        s.managed,
        "the on-disk `managed` directive must reach the DTO"
    );
}

/// The `managed` field on the flat `Settings` is display-only. A save
/// restores it from disk, so a DTO that arrived with `managed = false`
/// (the frontend never sends `true` — Save is disabled while managed) can
/// never clear a home-manager directive out from under its owner.
#[test]
fn a_save_never_clears_an_on_disk_managed_directive() {
    let on_disk = Config {
        managed: true,
        ..Config::default()
    };
    let mut cfg: Config = Settings {
        managed: false,
        ..Settings::fresh()
    }
    .into();
    restore_unmodeled_sections(&mut cfg, &on_disk);
    assert!(
        cfg.managed,
        "a settings save must keep the owner's `managed` directive set"
    );
}

/// `[plugins] auto_update` has its own command; a modal save must not
/// put the default (off) back over what the user chose.
#[test]
fn a_save_keeps_the_plugin_auto_update_choice() {
    let mut on_disk = Config::default();
    on_disk.plugins.auto_update = true;
    let mut cfg: Config = Settings::fresh().into();
    restore_unmodeled_sections(&mut cfg, &on_disk);
    assert!(cfg.plugins.auto_update);
}
