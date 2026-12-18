//! `[calendar]` (`journal_title_format`, `week_start`, `timezone`) through the
//! settings save path: the modal owns all three.

use super::*;

#[test]
fn calendar_fields_round_trip_and_blank_clears_each_key() {
    let mut on_disk = Config::default();
    on_disk.calendar.timezone = Some("America/Sao_Paulo".into());
    on_disk.calendar.week_start = Some(WeekStart::Sunday);
    on_disk.calendar.journal_title_format = Some("yyyy/MM/dd".into());

    let set = Settings {
        journal_title_format: " MMM do, yyyy ".into(),
        week_start: "monday".into(),
        timezone: " Europe/London ".into(),
        ..Settings::fresh()
    };
    let mut cfg: Config = set.into();
    restore_unmodeled_sections(&mut cfg, &on_disk);
    assert_eq!(
        cfg.calendar.journal_title_format.as_deref(),
        Some("MMM do, yyyy")
    );
    assert_eq!(cfg.calendar.week_start, Some(WeekStart::Monday));
    assert_eq!(cfg.calendar.timezone.as_deref(), Some("Europe/London"));
    let back: Settings = cfg.into();
    assert_eq!(back.journal_title_format, "MMM do, yyyy");
    assert_eq!(back.week_start, "monday");
    assert_eq!(back.timezone, "Europe/London");

    let mut cleared: Config = Settings::fresh().into();
    restore_unmodeled_sections(&mut cleared, &on_disk);
    assert_eq!(cleared.calendar, outl_config::CalendarCfg::default());
}

#[test]
fn week_start_unknown_or_blank_is_unset() {
    assert_eq!(parse_week_start(""), None);
    assert_eq!(parse_week_start("auto"), None);
    assert_eq!(parse_week_start(" sunday "), Some(WeekStart::Sunday));
    assert_eq!(week_start_str(None), "");
}

#[test]
fn an_older_frontend_without_the_new_fields_still_deserializes() {
    let s: Settings = serde_json::from_str(r#"{"vim_mode": true}"#).expect("serde default");
    assert_eq!(s.week_start, "");
    assert_eq!(s.timezone, "");
    assert_eq!(s.config_path, "");
}

#[test]
fn only_a_changed_calendar_value_is_validated() {
    let current = Settings {
        timezone: "Mars/Phobos".into(),
        journal_title_format: "Q-MM".into(),
        ..Settings::fresh()
    };
    // Hand-edited garbage that the user did not touch must not block a save.
    assert_eq!(validate_calendar_change(&current, &current), Ok(()));

    let bad_tz = Settings {
        timezone: "Foo/Bar".into(),
        ..current.clone()
    };
    assert_eq!(
        validate_calendar_change(&bad_tz, &current),
        Err("[calendar] timezone: unknown timezone `Foo/Bar`".to_string())
    );

    let fixed = Settings {
        timezone: "Europe/London".into(),
        journal_title_format: "MMM do, yyyy".into(),
        ..current.clone()
    };
    assert_eq!(validate_calendar_change(&fixed, &current), Ok(()));
}

/// Runs the save-side merge the way `save` does, minus the disk read/write.
fn merged_calendar(on_disk: &Config, next: &Settings, current: &Settings) -> Config {
    let mut cfg: Config = next.clone().into();
    restore_unmodeled_sections(&mut cfg, on_disk);
    restore_untouched_calendar(&mut cfg, on_disk, next, current);
    cfg
}

fn disk_with_newer_calendar() -> Config {
    let mut on_disk = Config::default();
    on_disk.calendar.timezone = Some("Asia/Tokyo".into());
    on_disk.calendar.week_start = Some(WeekStart::Sunday);
    on_disk.calendar.journal_title_format = Some("yyyy/MM/dd".into());
    on_disk
}

/// The cache is the boot-time value; the file was hand-edited since.
fn stale_cache() -> Settings {
    Settings {
        journal_title_format: "MMM do, yyyy".into(),
        week_start: "monday".into(),
        timezone: "Europe/London".into(),
        ..Settings::fresh()
    }
}

#[test]
fn unrelated_save_keeps_newer_on_disk_calendar_values() {
    let current = stale_cache();
    let next = Settings {
        font_size: current.font_size + 1,
        ..current.clone()
    };
    let cfg = merged_calendar(&disk_with_newer_calendar(), &next, &current);
    assert_eq!(cfg.calendar.timezone.as_deref(), Some("Asia/Tokyo"));
    assert_eq!(cfg.calendar.week_start, Some(WeekStart::Sunday));
    assert_eq!(
        cfg.calendar.journal_title_format.as_deref(),
        Some("yyyy/MM/dd")
    );
}

#[test]
fn a_calendar_field_the_user_changed_is_written() {
    let current = stale_cache();
    let on_disk = disk_with_newer_calendar();

    let tz = Settings {
        timezone: "America/Sao_Paulo".into(),
        ..current.clone()
    };
    let cfg = merged_calendar(&on_disk, &tz, &current);
    assert_eq!(cfg.calendar.timezone.as_deref(), Some("America/Sao_Paulo"));
    assert_eq!(cfg.calendar.week_start, Some(WeekStart::Sunday));

    let ws = Settings {
        week_start: String::new(),
        ..current.clone()
    };
    let cfg = merged_calendar(&on_disk, &ws, &current);
    assert_eq!(cfg.calendar.week_start, None);
    assert_eq!(cfg.calendar.timezone.as_deref(), Some("Asia/Tokyo"));

    let fmt = Settings {
        journal_title_format: "dd.MM.yyyy".into(),
        ..current.clone()
    };
    let cfg = merged_calendar(&on_disk, &fmt, &current);
    assert_eq!(
        cfg.calendar.journal_title_format.as_deref(),
        Some("dd.MM.yyyy")
    );
    assert_eq!(cfg.calendar.timezone.as_deref(), Some("Asia/Tokyo"));
}

#[test]
fn a_changed_field_can_still_be_cleared() {
    let current = stale_cache();
    let next = Settings {
        timezone: String::new(),
        ..current.clone()
    };
    let cfg = merged_calendar(&disk_with_newer_calendar(), &next, &current);
    assert_eq!(cfg.calendar.timezone, None);
}
