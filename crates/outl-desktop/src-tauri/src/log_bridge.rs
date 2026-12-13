//! Forwards `tracing` warnings and errors to the `log` facade.
//!
//! The desktop has two logging systems on purpose (see the note in `lib.rs`):
//! our own code emits `tracing` events, and `tauri-plugin-log` owns the `log`
//! slot, which is the only thing wired to the rotating file and the Webview
//! console. A `tracing` event therefore reached stderr and nothing else, and
//! a Windows release build (`windows_subsystem = "windows"`) has no stderr.
//! That is how a workspace that failed to open left no trace anywhere
//! (#717).
//!
//! Only `WARN` and `ERROR` cross. `info` and `debug` from sync and iroh are
//! chatter, and sending them to the file and the console would pay for them
//! on every sync round of every device for lines nobody reads there
//! (invariant 15). Stderr still gets everything, through the fmt layer.
//!
//! The sink is a parameter so a test can observe the layer without touching
//! the process-global `log` logger.
//!
//! The bridge only works once the plugin has installed its logger: a warning
//! emitted before that goes to a no-op logger and is lost from the file
//! (stderr still has it).

use std::fmt::{self, Write as _};

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::Context;
use tracing_subscriber::Layer;

/// Receives every forwarded record.
type Sink = Box<dyn Fn(&log::Record) + Send + Sync>;

/// `tracing` layer that re-emits `WARN` and `ERROR` events as `log` records.
pub(crate) struct WarnToLog {
    sink: Sink,
}

impl WarnToLog {
    /// Layer that hands records to a custom sink instead of the global logger.
    pub(crate) fn with_sink(sink: impl Fn(&log::Record) + Send + Sync + 'static) -> Self {
        Self {
            sink: Box::new(sink),
        }
    }
}

impl Default for WarnToLog {
    /// Writes to whatever logger the `log` crate holds when the event fires.
    fn default() -> Self {
        Self::with_sink(|record| log::logger().log(record))
    }
}

/// Renders `message` first, then every other field as ` key=value`.
#[derive(Default)]
struct MessageVisitor {
    message: String,
    fields: String,
}

impl Visit for MessageVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.message, "{value:?}");
        } else {
            let _ = write!(self.fields, " {}={value:?}", field.name());
        }
    }
}

impl<S: Subscriber> Layer<S> for WarnToLog {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        let level = match *meta.level() {
            Level::ERROR => log::Level::Error,
            Level::WARN => log::Level::Warn,
            _ => return,
        };
        let mut visitor = MessageVisitor::default();
        event.record(&mut visitor);
        let text = format!("{}{}", visitor.message, visitor.fields);
        (self.sink)(
            &log::Record::builder()
                .level(level)
                .target(meta.target())
                .module_path(meta.module_path())
                .file(meta.file())
                .line(meta.line())
                .args(format_args!("{text}"))
                .build(),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tracing_subscriber::layer::SubscriberExt;

    use super::*;

    type Captured = Arc<Mutex<Vec<(log::Level, String, String)>>>;

    fn capture() -> (Captured, impl tracing::Subscriber) {
        let seen: Captured = Arc::default();
        let sink_seen = Arc::clone(&seen);
        let layer = WarnToLog::with_sink(move |r| {
            sink_seen.lock().expect("test sink lock").push((
                r.level(),
                r.target().to_string(),
                r.args().to_string(),
            ));
        });
        (seen, tracing_subscriber::registry().with(layer))
    }

    #[test]
    fn warn_and_error_reach_the_sink_with_level_target_and_fields() {
        let (seen, subscriber) = capture();
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(target: "boot", path = "C:/ws", "workspace open failed");
            tracing::error!("boom");
        });
        let seen = seen.lock().expect("test sink lock");
        assert_eq!(
            *seen,
            vec![
                (
                    log::Level::Warn,
                    "boot".to_string(),
                    "workspace open failed path=\"C:/ws\"".to_string()
                ),
                (
                    log::Level::Error,
                    module_path!().to_string(),
                    "boom".to_string()
                ),
            ]
        );
    }

    #[test]
    fn info_debug_and_trace_stay_out_of_the_log() {
        let (seen, subscriber) = capture();
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!("sync round");
            tracing::debug!("iroh chatter");
            tracing::trace!("noise");
        });
        assert!(seen.lock().expect("test sink lock").is_empty());
    }
}
