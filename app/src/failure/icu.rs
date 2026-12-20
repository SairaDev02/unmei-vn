//! Suppresses ICU4X's known complex-script segmentation warning from the app's
//! log sinks while leaving every other record, `icu_provider`'s included.
//!
//! Parley builds its segmenters with `new_for_non_complex_scripts`, so
//! `icu_segmenter` has no model for Chinese/Japanese, Thai, Lao, Khmer or
//! Myanmar runs and logs one warning per run through
//! `DataError::with_display_context`. The app enables `icu_provider`'s `logging`
//! feature so that warning travels the `log` facade rather than ICU4X's debug
//! `eprintln!` fallback, and drops only that message in every sink.

use bevy::log::tracing::field::{Field, Visit};
use bevy::log::tracing::{Event, Metadata, Subscriber};
use bevy::log::tracing_subscriber::layer::{Context, Filter};
use bevy::log::{tracing_subscriber, BoxedFmtLayer};
use bevy::prelude::*;
use tracing_log::NormalizeEvent;

/// The target `icu_provider` logs its data errors under.
pub const ICU_SEGMENTATION_TARGET: &str = "icu_provider::error";

/// The opening words of the warning `icu_segmenter` logs when it has no model
/// for a complex script.
pub const ICU_SEGMENTATION_MESSAGE: &str =
    "ICU4X data error: No segmentation model for complex script";

/// A per-layer filter that drops only [`ICU_SEGMENTATION_MESSAGE`] from
/// [`ICU_SEGMENTATION_TARGET`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DropIcuSegmentationWarning;

impl<S: Subscriber> Filter<S> for DropIcuSegmentationWarning {
    fn enabled(&self, _metadata: &Metadata<'_>, _context: &Context<'_, S>) -> bool {
        true
    }

    fn event_enabled(&self, event: &Event<'_>, _context: &Context<'_, S>) -> bool {
        !is_complex_script_segmentation_warning(event)
    }
}

/// `LogPlugin::fmt_layer`: the console formatter with only the ICU segmentation
/// warning filtered out.
pub fn app_fmt_layer(_app: &mut App) -> Option<BoxedFmtLayer> {
    use bevy::log::tracing_subscriber::prelude::*;

    Some(Box::new(
        tracing_subscriber::fmt::layer()
            .with_writer(std::io::stderr)
            .with_filter(DropIcuSegmentationWarning),
    ))
}

fn is_complex_script_segmentation_warning(event: &Event<'_>) -> bool {
    let metadata_target = event.metadata().target();
    let bridged = event.is_log();
    if !bridged && metadata_target != ICU_SEGMENTATION_TARGET {
        return false;
    }
    let mut visitor = IcuFields::default();
    event.record(&mut visitor);
    let target = if bridged {
        visitor.log_target.as_deref()
    } else {
        Some(metadata_target)
    };
    target == Some(ICU_SEGMENTATION_TARGET)
        && visitor
            .message
            .as_deref()
            .is_some_and(|message| message.starts_with(ICU_SEGMENTATION_MESSAGE))
}

#[derive(Default)]
struct IcuFields {
    message: Option<String>,
    log_target: Option<String>,
}

impl Visit for IcuFields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        match field.name() {
            "message" => self.message = Some(format!("{value:?}")),
            "log.target" => self.log_target = Some(format!("{value:?}")),
            _ => {}
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "message" => self.message = Some(value.to_string()),
            "log.target" => self.log_target = Some(value.to_string()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::log::tracing;
    use bevy::log::tracing_subscriber;
    use bevy::log::tracing_subscriber::layer::Layer;
    use bevy::log::tracing_subscriber::prelude::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Seen(Arc<Mutex<Vec<String>>>);

    impl<S: Subscriber> Layer<S> for Seen {
        fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
            let mut visitor = IcuFields::default();
            event.record(&mut visitor);
            self.0
                .lock()
                .expect("lock")
                .push(visitor.message.unwrap_or_default());
        }
    }

    fn captured(emit: impl FnOnce()) -> Vec<String> {
        let seen = Seen::default();
        let subscriber = tracing_subscriber::registry()
            .with(seen.clone().with_filter(DropIcuSegmentationWarning));
        tracing::subscriber::with_default(subscriber, emit);
        let captured = seen.0.lock().expect("lock").clone();
        captured
    }

    #[test]
    fn the_filter_drops_only_the_complex_script_segmentation_warning() {
        let dropped = format!("{ICU_SEGMENTATION_MESSAGE}: Chinese/Japanese");
        let other = "ICU4X data error: Missing data for marker";
        let player = "decision `greet` fell back to `cold`";
        let seen = captured(|| {
            tracing::warn!(target: ICU_SEGMENTATION_TARGET, "{dropped}");
            tracing::warn!(target: ICU_SEGMENTATION_TARGET, "{other}");
            tracing::warn!(target: "unmei::failure", "{player}");
        });
        assert_eq!(seen, [other, player]);
    }

    #[test]
    fn the_filter_drops_the_bridged_log_record_and_keeps_the_others() {
        let dropped = format!("{ICU_SEGMENTATION_MESSAGE}: Thai");
        let other = "ICU4X data error: The data for two markers is not consistent";
        let player = "decision `greet` fell back to `cold`";
        let seen = captured(|| {
            for (target, message) in [
                (ICU_SEGMENTATION_TARGET, dropped.as_str()),
                (ICU_SEGMENTATION_TARGET, other),
                ("unmei::failure", player),
            ] {
                let args = format_args!("{message}");
                let record = log::Record::builder()
                    .args(args)
                    .level(log::Level::Warn)
                    .target(target)
                    .module_path_static(Some(target))
                    .file_static(Some("icu.rs"))
                    .line(Some(1))
                    .build();
                tracing_log::format_trace(&record).expect("the bridge dispatches");
            }
        });
        assert_eq!(seen, [other, player]);
    }
}
