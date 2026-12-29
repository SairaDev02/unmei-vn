//! The panel-local status footer.

use bevy::prelude::{Entity, Local, Query, Res, Text, With};

use crate::monitor::{MonitorCapture, MonitorCounters, MonitorHistory};

use super::components::MonitorStatusText;
use super::projection::MonitorProjection;
use super::state::{MonitorPanel, MonitorView};

#[derive(PartialEq, Eq)]
pub(crate) struct StatusKey {
    entity: Option<Entity>,
    view: MonitorView,
    retained: usize,
    shown: usize,
    counters: MonitorCounters,
    updating: bool,
    unavailable: bool,
    expired: bool,
    following: bool,
}

/// The panel-local status footer: the active view, the retained/shown readout,
/// the three saturating counters, the truthful in-progress and unavailable
/// flags, the reader state and the close/cycle hint. Status is presentation
/// text, never a retained line, a tracing event or a Notice.
pub(crate) fn sync_panel_status(
    panel: Res<MonitorPanel>,
    projection: Res<MonitorProjection>,
    history: Option<Res<MonitorHistory>>,
    capture: Option<Res<MonitorCapture>>,
    mut status: Query<(Entity, &mut Text), With<MonitorStatusText>>,
    mut last: Local<Option<StatusKey>>,
) {
    if !panel.open {
        return;
    }
    let retained = history
        .as_deref()
        .map(MonitorHistory::retained)
        .unwrap_or(0);
    let counters = capture
        .as_deref()
        .map(MonitorCapture::counters)
        .unwrap_or_default();
    let updating = projection.is_updating();
    let unavailable = capture.as_deref().is_some_and(MonitorCapture::unavailable);
    let key = StatusKey {
        entity: status.iter_mut().next().map(|(entity, _)| entity),
        view: panel.view,
        retained,
        shown: projection.shown(),
        counters,
        updating,
        unavailable,
        expired: panel.reader.is_expired(),
        following: panel.reader.is_following(),
    };
    if last.as_ref() == Some(&key) {
        return;
    }
    *last = Some(key);
    let mut parts = vec![
        panel.view.label().to_string(),
        format!("retained {retained} · shown {}", projection.shown()),
        format!(
            "evicted {} · lost {} · truncated {}",
            counters.evicted, counters.lost, counters.truncated
        ),
    ];
    if updating {
        parts.push("updating view".to_string());
    }
    if unavailable {
        parts.push("capture unavailable".to_string());
    }
    if panel.reader.is_expired() {
        // Panel-local acknowledgement of retention loss: never a row, tracing
        // event, Notice or failure class.
        parts.push("older lines expired".to_string());
    }
    parts.push(
        match panel.reader.is_following() {
            true => "following latest",
            false => "reading older lines",
        }
        .to_string(),
    );
    parts.push("F3/Esc close · Tab cycles controls".to_string());
    let want = parts.join(" · ");
    for (_, mut text) in &mut status {
        if text.as_str() != want {
            **text = want.clone();
        }
    }
}
