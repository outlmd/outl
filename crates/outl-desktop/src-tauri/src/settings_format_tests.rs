//! `journal_title_format` through the settings save path.

use super::*;

/// The modal owns `journal_title_format`: a save carries its value,
/// blank clears the key, and the hand-set timezone still survives.
#[test]
fn journal_title_format_round_trips_and_blank_clears_the_key() {
    let mut on_disk = Config::default();
    on_disk.calendar.timezone = Some("America/Sao_Paulo".into());
    on_disk.calendar.journal_title_format = Some("yyyy/MM/dd".into());

    let set = Settings {
        journal_title_format: " MMM do, yyyy ".into(),
        ..Settings::fresh()
    };
    let mut cfg: Config = set.into();
    restore_unmodeled_sections(&mut cfg, &on_disk);
    assert_eq!(
        cfg.calendar.journal_title_format.as_deref(),
        Some("MMM do, yyyy")
    );
    assert_eq!(cfg.calendar.timezone, on_disk.calendar.timezone);
    let back: Settings = cfg.into();
    assert_eq!(back.journal_title_format, "MMM do, yyyy");

    let mut cleared: Config = Settings::fresh().into();
    restore_unmodeled_sections(&mut cleared, &on_disk);
    assert_eq!(cleared.calendar.journal_title_format, None);
    assert_eq!(cleared.calendar.timezone, on_disk.calendar.timezone);
}
