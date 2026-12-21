//! The read-later answer the plugin thread leaves for the IPC thread.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

/// "Does a loaded plugin handle read-later captures", answered without a
/// round trip. Written by the plugin thread whenever it (re)loads, read by
/// the capture drain, which runs on the IPC thread and so must never wait
/// behind a plugin that is busy running JS.
///
/// Three states rather than a bool, because "not loaded yet" is not "no":
/// answering `false` there would land every link saved before the first
/// plugin request as a bare URL.
#[derive(Clone, Default)]
pub(crate) struct ReadLaterCache(Arc<AtomicU8>);

impl ReadLaterCache {
    const NO: u8 = 1;
    const YES: u8 = 2;

    pub(crate) fn get(&self) -> Option<bool> {
        match self.0.load(Ordering::Acquire) {
            Self::NO => Some(false),
            Self::YES => Some(true),
            _ => None,
        }
    }

    pub(crate) fn set(&self, handles: bool) {
        let v = if handles { Self::YES } else { Self::NO };
        self.0.store(v, Ordering::Release);
    }

    /// Forget the answer: the host is about to be rebuilt, and the next
    /// load writes the new one.
    pub(crate) fn clear(&self) {
        self.0.store(0, Ordering::Release);
    }
}
