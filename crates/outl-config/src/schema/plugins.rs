//! How this device treats plugin updates.

use serde::{Deserialize, Serialize};

/// `[plugins]`: plugin policy that belongs to this device, not to the
/// workspace.
///
/// Device-local on purpose: the lockfile (`installed.json`) syncs between
/// devices, and "update on its own" is a choice about *this* machine's
/// network and trust. A synced switch would let one device turn it on for all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginsCfg {
    /// Apply a plugin update without a click. **Off by default.** Only an
    /// update that asks for no permission the user has not already approved is
    /// applied; anything else waits for a click.
    pub auto_update: bool,
}

#[cfg(test)]
mod tests {
    use crate::Config;

    #[test]
    fn auto_update_is_off_by_default() {
        let c: Config = toml::from_str("").unwrap();
        assert!(!c.plugins.auto_update);
    }

    #[test]
    fn a_config_written_before_the_section_still_loads() {
        let c: Config = toml::from_str("[theme]\npreset = \"outl\"\n").unwrap();
        assert!(!c.plugins.auto_update);
        assert_eq!(c.theme.preset, "outl");
    }

    #[test]
    fn auto_update_round_trips_through_toml() {
        let mut c = Config::default();
        c.plugins.auto_update = true;
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("[plugins]"), "{text}");
        let back: Config = toml::from_str(&text).unwrap();
        assert!(back.plugins.auto_update);
        assert_eq!(back, c);
    }
}
