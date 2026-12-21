//! What a loaded plugin contributes to a client's chrome.
//!
//! Every function here reads `manifest.contributes` and projects it into the
//! entries a client merges into its palette, chord dispatcher, toolbar or fence
//! renderer. Each projection is filtered by the [`Capability`] the client
//! actually granted, so a plugin can never surface an affordance the client
//! cannot honour — the capability check is the reason these four live together
//! rather than next to the code that runs them.
//!
//! Nothing here touches the engine or the workspace. *Listing* what a plugin
//! offers is a different job from running it: `run_command` and
//! [`PluginHost::transform_block`] stay with the host's turn machinery.

use outl_shortcuts::{ChordSequence, Mode};

use super::PluginHost;
use std::time::Instant;

use crate::capability::Capability;
use crate::schedule::{parse_every, TimerSchedule, TimerSpec};

/// A command a plugin contributes, surfaced to the client's palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandEntry {
    /// Owning plugin id.
    pub plugin_id: String,
    /// Command id (`contributes.commands[].id`).
    pub command_id: String,
    /// Human title.
    pub title: String,
}

/// A plugin keybinding, parsed and ready for a client to merge into its chord
/// dispatcher. The client runs `run_command(plugin_id, command_id)` when the
/// chord fires.
#[derive(Debug, Clone)]
pub struct PluginBinding {
    /// The parsed chord sequence.
    pub chord: ChordSequence,
    /// Mode the binding fires in (plugin chords are `Global`).
    pub mode: Mode,
    /// Owning plugin id.
    pub plugin_id: String,
    /// Command id to run.
    pub command_id: String,
    /// Human description (for the help overlay).
    pub description: String,
}

/// A content transformer a plugin declares for a code-fence language.
#[derive(Debug, Clone)]
pub struct TransformerEntry {
    /// Owning plugin id.
    pub plugin_id: String,
    /// Code-fence language this transformer handles.
    pub lang: String,
    /// `"text"` or `"rich"`.
    pub kind: String,
}

/// A toolbar button a plugin contributes to a GUI client's chrome.
#[derive(Debug, Clone)]
pub struct ToolbarButtonEntry {
    /// Owning plugin id.
    pub plugin_id: String,
    /// Command id to run on tap.
    pub command_id: String,
    /// Glyph/emoji to render.
    pub icon: String,
    /// Optional tooltip / accessible label.
    pub title: Option<String>,
}

impl PluginHost {
    /// Every command contributed by a loaded plugin whose `slash-command`
    /// capability is granted on this client.
    pub fn commands(&self) -> Vec<CommandEntry> {
        let mut out = Vec::new();
        for p in &self.plugins {
            if !p.has(Capability::SlashCommand) {
                continue;
            }
            for c in &p.manifest.contributes.commands {
                out.push(CommandEntry {
                    plugin_id: p.manifest.id.clone(),
                    command_id: c.id.clone(),
                    title: c.title.clone(),
                });
            }
        }
        out
    }

    /// Plugin keybindings for `client` (`"tui"` / `"desktop"` / `"mobile"`),
    /// parsed and ready to merge into the client's chord dispatcher. Only
    /// plugins granted the `keybinding` capability are included; a binding whose
    /// `when` names a different client, or whose chord string doesn't parse, is
    /// skipped.
    pub fn keybindings(&self, client: &str) -> Vec<PluginBinding> {
        let mut out = Vec::new();
        for p in &self.plugins {
            if !p.has(Capability::Keybinding) {
                continue;
            }
            for kb in &p.manifest.contributes.keybindings {
                if kb.when.as_deref().is_some_and(|w| w != client) {
                    continue;
                }
                let Some(chord) = ChordSequence::parse(&kb.key) else {
                    continue;
                };
                let description = p
                    .manifest
                    .contributes
                    .commands
                    .iter()
                    .find(|c| c.id == kb.command)
                    .map(|c| c.title.clone())
                    .unwrap_or_else(|| kb.command.clone());
                out.push(PluginBinding {
                    chord,
                    mode: Mode::Global,
                    plugin_id: p.manifest.id.clone(),
                    command_id: kb.command.clone(),
                    description,
                });
            }
        }
        out
    }

    /// Toolbar buttons for `client` (`"desktop"` / `"mobile"`). Only plugins
    /// granted the `toolbar-button` capability are included.
    pub fn toolbar_buttons(&self, client: &str) -> Vec<ToolbarButtonEntry> {
        let mut out = Vec::new();
        for p in &self.plugins {
            if !p.has(Capability::ToolbarButton) {
                continue;
            }
            for tb in &p.manifest.contributes.toolbar {
                if tb.when.as_deref().is_some_and(|w| w != client) {
                    continue;
                }
                out.push(ToolbarButtonEntry {
                    plugin_id: p.manifest.id.clone(),
                    command_id: tb.command.clone(),
                    icon: tb.icon.clone(),
                    title: tb.title.clone(),
                });
            }
        }
        out
    }

    /// `(plugin_id, command_id)` of every `contributes.bootstrap` command of a
    /// plugin granted `bootstrap` on this client. The client runs them once
    /// after each fresh host load.
    pub fn bootstrap_commands(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (i, p) in self.plugins.iter().enumerate() {
            if !p.has(Capability::Bootstrap) || self.is_paused(i) {
                continue;
            }
            for id in &p.manifest.contributes.bootstrap {
                out.push((p.manifest.id.clone(), id.clone()));
            }
        }
        out
    }

    /// Timers of plugins granted `timer` on this client. A manifest that got
    /// past validation always parses; an unparseable `every` is skipped.
    pub fn timers(&self) -> Vec<TimerSpec> {
        let mut out = Vec::new();
        for p in &self.plugins {
            if !p.has(Capability::Timer) {
                continue;
            }
            for t in &p.manifest.contributes.timers {
                let Ok(every) = parse_every(&t.every) else {
                    continue;
                };
                out.push(TimerSpec {
                    plugin_id: p.manifest.id.clone(),
                    command_id: t.command.clone(),
                    every,
                });
            }
        }
        out
    }

    /// Timers due at `now`, as `(plugin_id, command_id)`. The schedule is
    /// built on the first call (first due = that `now` + `every`) and dropped
    /// whenever a plugin is loaded, so a reload restarts every interval.
    pub fn due_timers(&mut self, now: Instant) -> Vec<(String, String)> {
        if self.schedule.is_none() {
            self.schedule = Some(TimerSchedule::new(self.timers(), now));
        }
        let due = self.schedule.as_mut().map_or_else(Vec::new, |s| s.due(now));
        // A plugin paused since the schedule was built keeps its place in it
        // (resume picks it up again) but runs nothing.
        due.into_iter()
            .filter(|(plugin, _)| self.paused(plugin).is_none())
            .collect()
    }

    /// Earliest instant a timer is due, so a client can sleep exactly that
    /// long. `None` until [`PluginHost::due_timers`] has built the schedule,
    /// or when no timer is granted.
    pub fn next_timer_due(&self) -> Option<Instant> {
        self.schedule.as_ref().and_then(TimerSchedule::next_due)
    }

    /// Content transformers granted on this client, keyed by code-fence
    /// language. A client renders a fence by looking up its language here; if a
    /// transformer matches, it calls [`PluginHost::transform_block`]. `text`
    /// transformers need `content-transformer:text`, `rich` ones need
    /// `content-transformer:rich` — a client lacking the capability never sees
    /// the entry.
    pub fn transformers(&self) -> Vec<TransformerEntry> {
        let mut out = Vec::new();
        for p in &self.plugins {
            for t in &p.manifest.contributes.transformers {
                let cap = if t.kind == "rich" {
                    Capability::ContentTransformerRich
                } else {
                    Capability::ContentTransformerText
                };
                if !p.has(cap) {
                    continue;
                }
                out.push(TransformerEntry {
                    plugin_id: p.manifest.id.clone(),
                    lang: t.lang.clone(),
                    kind: t.kind.clone(),
                });
            }
        }
        out
    }
}

#[cfg(all(test, feature = "js"))]
mod tests {
    use super::*;
    use crate::manifest::PluginManifest;
    use crate::permission::PermissionSet;
    use serde_json::Value;

    #[test]
    fn keybindings_and_toolbar_are_parsed_and_gated() {
        let mut host = PluginHost::new(
            [Capability::Keybinding, Capability::ToolbarButton]
                .into_iter()
                .collect(),
        );
        let manifest = PluginManifest::parse(
            r#"{
            "id": "run.x.kt", "name": "KT", "version": "1.0.0", "api": "^1.0", "main": "i.js",
            "capabilities": ["keybinding", "toolbar-button"],
            "contributes": {
                "commands": [{ "id": "do-it", "title": "Do It" }],
                "keybindings": [
                    { "command": "do-it", "key": "Ctrl+Shift+D" },
                    { "command": "do-it", "key": "Cmd+T S", "when": "desktop" },
                    { "command": "do-it", "key": "Cmd+M", "when": "mobile" }
                ],
                "toolbar": [{ "command": "do-it", "icon": "📊", "title": "Stats" }]
            }
        }"#
            .as_bytes(),
        )
        .unwrap();
        host.load_plugin(
            manifest,
            "globalThis.__outl_register({activate(){}});",
            PermissionSet::new(vec![]),
            Value::Null,
        )
        .unwrap();

        // Desktop sees the unscoped + desktop-scoped chord, not the mobile one.
        let kb = host.keybindings("desktop");
        assert_eq!(
            kb.len(),
            2,
            "got: {:?}",
            kb.iter().map(|b| &b.command_id).collect::<Vec<_>>()
        );
        assert!(kb
            .iter()
            .all(|b| b.command_id == "do-it" && b.plugin_id == "run.x.kt"));
        // The 2-chord sequence parsed.
        assert!(kb.iter().any(|b| b.chord.len() == 2));

        // Toolbar button surfaces with its glyph.
        let tb = host.toolbar_buttons("desktop");
        assert_eq!(tb.len(), 1);
        assert_eq!(tb[0].icon, "📊");
        assert_eq!(tb[0].command_id, "do-it");
    }

    #[test]
    fn keybindings_dropped_without_capability() {
        // Client without the keybinding capability granted → nothing surfaces.
        let mut host = PluginHost::new([Capability::OpHook].into_iter().collect());
        let manifest = PluginManifest::parse(
            br#"{"id":"run.x.kt","name":"KT","version":"1.0.0","api":"^1.0","main":"i.js",
             "capabilities":["keybinding"],
             "contributes":{"commands":[{"id":"do-it","title":"Do It"}],
                            "keybindings":[{"command":"do-it","key":"Ctrl+D"}]}}"#,
        )
        .unwrap();
        host.load_plugin(
            manifest,
            "globalThis.__outl_register({activate(){}});",
            PermissionSet::new(vec![]),
            Value::Null,
        )
        .unwrap();
        assert!(host.keybindings("desktop").is_empty());
    }

    const BT_MANIFEST: &[u8] =
        br#"{"id":"run.x.bt","name":"BT","version":"1.0.0","api":"^1.0","main":"i.js",
        "capabilities":["bootstrap","timer"],
        "contributes":{"commands":[{"id":"sync","title":"Sync"}],
                       "bootstrap":["sync"],
                       "timers":[{"command":"sync","every":"5m"}]}}"#;

    fn host_with_bt(caps: &[Capability]) -> PluginHost {
        let mut host = PluginHost::new(caps.iter().copied().collect());
        host.load_plugin(
            PluginManifest::parse(BT_MANIFEST).unwrap(),
            "globalThis.__outl_register({activate(){}});",
            PermissionSet::new(vec![]),
            Value::Null,
        )
        .unwrap();
        host
    }

    #[test]
    fn bootstrap_and_timers_listed_when_granted() {
        let host = host_with_bt(&[Capability::Bootstrap, Capability::Timer]);
        assert_eq!(
            host.bootstrap_commands(),
            vec![("run.x.bt".to_string(), "sync".to_string())]
        );
        assert_eq!(
            host.timers(),
            vec![TimerSpec {
                plugin_id: "run.x.bt".into(),
                command_id: "sync".into(),
                every: std::time::Duration::from_secs(300),
            }]
        );
    }

    #[test]
    fn client_without_timer_capability_gets_no_timers() {
        let host = host_with_bt(&[Capability::Bootstrap]);
        assert!(host.timers().is_empty());
        assert_eq!(host.bootstrap_commands().len(), 1);
        let host = host_with_bt(&[Capability::Timer]);
        assert!(host.bootstrap_commands().is_empty());
    }

    #[test]
    fn due_timers_first_due_one_interval_after_load() {
        let mut host = host_with_bt(&[Capability::Timer]);
        let t0 = std::time::Instant::now();
        assert!(host.due_timers(t0).is_empty());
        assert_eq!(
            host.next_timer_due(),
            Some(t0 + std::time::Duration::from_secs(300))
        );
        assert!(host
            .due_timers(t0 + std::time::Duration::from_secs(299))
            .is_empty());
        let got = host.due_timers(t0 + std::time::Duration::from_secs(300));
        assert_eq!(got, vec![("run.x.bt".to_string(), "sync".to_string())]);
    }
}
