//! `editor.diagrams` and `[calendar] journal_title_format` for the mobile
//! settings sheet.
//!
//! The desktop writes the same field through its flat `Settings` DTO.
//! These commands load and save the whole `config.toml`. Only
//! `editor.diagrams` changes; every other field is written back as
//! it was read.

use outl_config::{Config, DiagramsMode};
use tauri::State;

use crate::state::AppState;

fn wire(mode: DiagramsMode) -> String {
    match mode {
        DiagramsMode::Off => "off".to_string(),
        DiagramsMode::Pele => "pele".to_string(),
    }
}

fn parse(value: &str) -> DiagramsMode {
    match value {
        "off" => DiagramsMode::Off,
        _ => DiagramsMode::Pele,
    }
}

#[tauri::command]
pub fn get_editor_diagrams() -> String {
    wire(outl_config::load().editor.diagrams)
}

#[tauri::command]
pub fn set_editor_diagrams(diagrams: String) -> Result<(), String> {
    let mut cfg = outl_config::load();
    cfg.editor.diagrams = parse(&diagrams);
    outl_config::save(&cfg).map_err(|err| err.to_string())
}

/// The raw `[calendar] journal_title_format`, `""` when unset.
#[tauri::command]
pub fn get_journal_title_format() -> String {
    outl_config::load()
        .calendar
        .journal_title_format
        .unwrap_or_default()
}

/// Check `value` and write it into `cfg`. A pattern that does not validate
/// is refused and `cfg` is left alone. Returns the checked pattern, `None`
/// when blank (the key is cleared).
fn apply_journal_title_format(cfg: &mut Config, value: &str) -> Result<Option<String>, String> {
    let checked = outl_actions::JournalTitleFormat::from_setting(value)
        .map_err(|e| format!("[calendar] journal_title_format: {e}"))?
        .map(|f| f.pattern().to_owned());
    cfg.calendar.journal_title_format = checked.clone();
    Ok(checked)
}

/// Save `[calendar] journal_title_format` to the global `config.toml`,
/// leaving every other field as read, and refresh the `workspace_stats`
/// cache. Returns the pattern the clients should now draw with.
#[tauri::command]
pub fn set_journal_title_format(
    format: String,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let mut cfg = outl_config::load();
    let checked = apply_journal_title_format(&mut cfg, &format)?;
    outl_config::save(&cfg).map_err(|err| err.to_string())?;
    state.calendar.lock().journal_title_format = checked.clone();
    Ok(checked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_pattern_is_written_trimmed_and_nothing_else_changes() {
        let mut cfg = Config::default();
        cfg.calendar.timezone = Some("America/Sao_Paulo".into());
        let got = apply_journal_title_format(&mut cfg, " MMM do, yyyy ").unwrap();
        assert_eq!(got.as_deref(), Some("MMM do, yyyy"));
        assert_eq!(
            cfg.calendar.journal_title_format.as_deref(),
            Some("MMM do, yyyy")
        );
        assert_eq!(cfg.calendar.timezone.as_deref(), Some("America/Sao_Paulo"));
    }

    #[test]
    fn blank_clears_the_key() {
        let mut cfg = Config::default();
        cfg.calendar.journal_title_format = Some("yyyy/MM/dd".into());
        assert_eq!(apply_journal_title_format(&mut cfg, "  ").unwrap(), None);
        assert_eq!(cfg.calendar.journal_title_format, None);
    }

    #[test]
    fn invalid_pattern_is_refused_and_the_config_is_untouched() {
        let mut cfg = Config::default();
        cfg.calendar.journal_title_format = Some("yyyy/MM/dd".into());
        let err = apply_journal_title_format(&mut cfg, "yy-MM-dd").unwrap_err();
        assert!(err.contains("journal_title_format"), "{err}");
        assert_eq!(
            cfg.calendar.journal_title_format.as_deref(),
            Some("yyyy/MM/dd")
        );
    }
}
