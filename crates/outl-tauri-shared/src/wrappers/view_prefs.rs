//! The synced section-fold command (RFC 0683). Its own macro because
//! `catalog.rs` sits at its size ceiling (the reason `graph.rs` and
//! `trash.rs` exist); `tests/command_parity.rs` scans every
//! `src/wrappers/*.rs`, so a client dropping this module fails the build.
//!
//! **Both** GUI clients register it. The phone folds Nested pages and
//! Mentions through it; Backlinks is not drawn folded there, but the value
//! still converges.

/// `set_section_folded`: fold or unfold a section for every device.
#[macro_export]
macro_rules! view_prefs_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Fold or unfold a section under the page, on every device.
            /// Returns the folds as stored after the write.
            fn set_section_folded(section: ::outl_actions::FoldSection, folded: bool)
                -> ::std::result::Result<::outl_actions::SectionFolds, String>
                => $crate::commands::view_prefs::set_section_folded;
        }
    };
}
