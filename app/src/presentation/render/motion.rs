//! A node's loop: an ornament that repeats forever from the moment its surface
//! appears, on real time, so it keeps running under the presentation pause
//! (spec §6).
//!
//! The engine decides where a loop may sit and how fast it may flash; the
//! renderer plays every keyframe property — opacity and the transform — with the
//! loop's easing. A keyframe states what it changes and leaves the rest neutral,
//! the keyframes are evenly spaced, and the last one closes the ring back to the
//! first. A loop's transform composes with the node's own: the offsets add, the
//! scales multiply and the rotations add.

use bevy::prelude::*;
use bevy::ui::BoxShadow;

use unmei_engine::motion::eased;
use unmei_engine::ui::{Motion, Transform};

use super::paint;
use crate::settings::SettingsState;

/// One node's loop, the transform it is posed from, and the paint it scales
/// every frame: the node's own tone and fills, kept so each frame dims the same
/// colours rather than compounding the last frame's.
#[derive(Component, Clone, Debug)]
pub(crate) struct UiLoop {
    motion: Motion,
    /// The node's own transform, which each frame's loop pose composes with.
    base: Transform,
    elapsed_ms: f32,
    resting: bool,
    text: Option<Color>,
    background: Option<Color>,
    border: Option<Color>,
    shadows: Vec<Color>,
}

impl UiLoop {
    /// The loop `motion` playing on a node posed from `base` and painted these
    /// colours.
    pub(super) fn new(
        motion: &Motion,
        base: Transform,
        text: Option<Color>,
        background: Option<Color>,
        border: Option<Color>,
        shadows: Vec<Color>,
    ) -> Self {
        Self {
            motion: motion.clone(),
            base,
            elapsed_ms: 0.0,
            resting: false,
            text,
            background,
            border,
            shadows,
        }
    }

    /// The two keyframes `progress` falls between, and how far across them it
    /// is by the loop's easing. `None` when the loop holds one pose.
    fn step(&self, progress: f32) -> Option<(usize, usize, f32)> {
        let count = self.motion.keyframes.len();
        (count > 1).then(|| {
            let scaled = progress * count as f32;
            let index = (scaled.floor() as usize).min(count - 1);
            let along = eased(scaled - index as f32, self.motion.easing);
            (index, (index + 1) % count, along)
        })
    }

    /// The opacity at `progress` through the period, in 0..1. Keyframes are
    /// evenly spaced and the ring closes from the last back to the first.
    fn opacity(&self, progress: f32) -> f32 {
        let frames = &self.motion.keyframes;
        let Some((from, to, along)) = self.step(progress) else {
            return frames.first().map_or(1.0, |frame| frame.opacity);
        };
        frames[from].opacity + (frames[to].opacity - frames[from].opacity) * along
    }

    /// The transform the loop holds at `progress`, composed with the node's own:
    /// offsets add, scales multiply and rotations add.
    fn pose(&self, progress: f32) -> Transform {
        let frames = &self.motion.keyframes;
        let (x, y, scale, rotation_deg) = match self.step(progress) {
            Some((from, to, along)) => {
                let start = frames[from];
                let end = frames[to];
                (
                    start.x + (end.x - start.x) * along,
                    start.y + (end.y - start.y) * along,
                    start.scale + (end.scale - start.scale) * along,
                    start.rotation_deg + (end.rotation_deg - start.rotation_deg) * along,
                )
            }
            None => match frames.first() {
                Some(frame) => (frame.x, frame.y, frame.scale, frame.rotation_deg),
                None => (0.0, 0.0, 1.0, 0.0),
            },
        };
        Transform {
            x: self.base.x + x,
            y: self.base.y + y,
            scale: self.base.scale * scale,
            rotation_deg: self.base.rotation_deg + rotation_deg,
        }
    }
}

/// Play every loop: age it by the frame's real time and write the pose and
/// opacity it is on, from the values it started with. With the player's Reduce
/// motion setting on, a loop is held at its first keyframe (stage plugin spec
/// §10).
#[allow(
    clippy::type_complexity,
    reason = "a loop reads its transform and the four paint components it dims as they come, each paint one optional"
)]
pub(crate) fn sync_loops(
    time: Res<Time>,
    settings: Option<Res<SettingsState>>,
    mut loops: Query<(
        &mut UiLoop,
        &mut UiTransform,
        Option<&mut TextColor>,
        Option<&mut BackgroundColor>,
        Option<&mut BorderColor>,
        Option<&mut BoxShadow>,
    )>,
) {
    let reduce_motion = settings.is_some_and(|state| state.reduce_motion());
    for (mut motion, mut transform, text, background, border, shadow) in &mut loops {
        if reduce_motion && motion.resting {
            continue;
        }
        if !reduce_motion {
            motion.resting = false;
            motion.elapsed_ms += time.delta_secs() * 1000.0;
        }
        let period = motion.motion.period_ms.max(1) as f32;
        let progress = if reduce_motion {
            0.0
        } else {
            (motion.elapsed_ms % period) / period
        };
        let opacity = motion.opacity(progress);
        let pose = motion.pose(progress);
        transform.set_if_neq(paint::transform(pose));
        if let (Some(mut tone), Some(base)) = (text, motion.text) {
            let next = base.with_alpha(base.alpha() * opacity);
            if tone.0 != next {
                tone.0 = next;
            }
        }
        if let (Some(mut fill), Some(base)) = (background, motion.background) {
            let next = base.with_alpha(base.alpha() * opacity);
            if fill.0 != next {
                fill.0 = next;
            }
        }
        if let (Some(mut edge), Some(base)) = (border, motion.border) {
            let next = BorderColor::all(base.with_alpha(base.alpha() * opacity));
            if *edge != next {
                *edge = next;
            }
        }
        if let Some(mut drawn) = shadow {
            for (index, colour) in motion.shadows.iter().enumerate() {
                if let Some(style) = drawn.0.get_mut(index) {
                    let next = colour.with_alpha(colour.alpha() * opacity);
                    if style.color != next {
                        style.color = next;
                    }
                }
            }
        }
        if reduce_motion {
            motion.resting = true;
        }
    }
}
