//! The continuous-journal commands. Their own macro because `catalog.rs`
//! sits at its size ceiling, and `tests/command_parity.rs` scans every
//! `src/wrappers/*.rs`, so a client dropping this module fails the build.
//!
//! **Both** GUI clients register it and both use it: the desktop and the
//! mobile journal stream through these two commands, and
//! `Capability::JournalStream` is `Full` on both (the TUI is `Partial`).

/// `journal_spine` and `journal_stream_days`.
#[macro_export]
macro_rules! journal_stream_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Journal slugs with content strictly before `before`,
            /// newest first. Read-only.
            async fn journal_spine(before: String)
                -> ::std::result::Result<::std::vec::Vec<String>, String>
                => $crate::commands::journal_stream::journal_spine;

            /// A read-only preview per slug, in the order asked. Writes
            /// nothing; a missing day comes back with no view.
            async fn journal_stream_days(slugs: ::std::vec::Vec<String>)
                -> ::std::result::Result<
                    ::std::vec::Vec<$crate::commands::journal_stream::StreamDayReply>,
                    String,
                >
                => $crate::commands::journal_stream::journal_stream_days;
        }
    };
}
