//! The keyframe motion vocabulary shared by UI loops and stage tracks: the
//! easing curves, a keyframe's properties, linear interpolation and the flash
//! cap (UI plugin spec §6, stage plugin spec §7, §10).
//!
//! A keyframe states what it changes and leaves every other property at its
//! neutral value, which is what makes one keyframe a complete statement of the
//! pose it holds. The flash definition reads opacity only: consecutive steps
//! in one direction join into one change, changes under the minimum step are
//! dropped, and each pair of opposing changes is one flash.

/// How a loop or track interpolates between its keyframes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Easing {
    Linear,
    EaseInOut,
}

/// One keyframe. A property it does not name stays at the neutral value:
/// opacity 1, no offset, scale 1 and no rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keyframe {
    pub opacity: f32,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation_deg: f32,
}

impl Keyframe {
    /// The neutral keyframe: no opacity change, no offset, scale 1 and no
    /// rotation.
    pub const REST: Keyframe = Keyframe {
        opacity: 1.0,
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        rotation_deg: 0.0,
    };

    /// Whether every property is at its neutral value.
    pub fn is_rest(self) -> bool {
        self == Keyframe::REST
    }

    /// The keyframe `t` of the way from `self` to `to`.
    pub fn lerp(self, to: Keyframe, t: f32) -> Keyframe {
        Keyframe {
            opacity: self.opacity + (to.opacity - self.opacity) * t,
            x: self.x + (to.x - self.x) * t,
            y: self.y + (to.y - self.y) * t,
            scale: self.scale + (to.scale - self.scale) * t,
            rotation_deg: self.rotation_deg + (to.rotation_deg - self.rotation_deg) * t,
        }
    }
}

/// The easing curve at `t` in 0..1: `linear` keeps the pace, `ease-in-out`
/// starts and ends slowly.
pub fn eased(t: f32, easing: Easing) -> f32 {
    match easing {
        Easing::Linear => t,
        Easing::EaseInOut => t * t * (3.0 - 2.0 * t),
    }
}

/// The keyframe `elapsed_ms` into `keyframes` over `duration_ms` with `easing`.
/// The keyframes are evenly spaced and a track past its end holds its last
/// keyframe.
pub fn sample(
    keyframes: &[Keyframe],
    duration_ms: u32,
    easing: Easing,
    elapsed_ms: f32,
) -> Keyframe {
    match keyframes {
        [] => Keyframe::REST,
        [only] => *only,
        _ => {
            let progress = if duration_ms == 0 {
                1.0
            } else {
                (elapsed_ms / duration_ms as f32).clamp(0.0, 1.0)
            };
            let count = keyframes.len();
            let scaled = progress * (count - 1) as f32;
            let index = (scaled.floor() as usize).min(count - 2);
            let along = eased(scaled - index as f32, easing);
            keyframes[index].lerp(keyframes[index + 1], along)
        }
    }
}

/// How many flashes one second of a loop or track may hold (UI plugin spec §6,
/// stage plugin spec §10).
pub const MAX_FLASHES_PER_SECOND: u64 = 3;

/// The opacity change a flash needs on each side of its turn.
const MIN_FLASH_STEP: f32 = 0.2;

/// How far under [`MIN_FLASH_STEP`] a change may land and still count.
///
/// Opacity is f32, so the authored decimals subtract to just under their
/// decimal difference: 1.0 - 0.8 is 0.19999999. The spec says "at least 0.2",
/// and an author writing 1.0 and 0.8 means the boundary, not a miss.
const STEP_TOLERANCE: f32 = 1e-6;

/// Whether `flashes` in `span_ms` is more than [`MAX_FLASHES_PER_SECOND`]. The
/// rate compares as integers, keeping the cap exact at its boundary; a span
/// shorter than a second counts its whole length.
pub fn exceeds_flash_cap(flashes: usize, span_ms: u32) -> bool {
    let flashes = flashes as u64;
    flashes * 1000 > MAX_FLASHES_PER_SECOND * u64::from(span_ms)
}

/// The flashes per second `flashes` in `span_ms` represents.
pub fn flash_rate(flashes: usize, span_ms: u32) -> f64 {
    if span_ms == 0 {
        return if flashes == 0 { 0.0 } else { f64::INFINITY };
    }
    flashes as f64 * 1000.0 / f64::from(span_ms)
}

/// The flashes in one keyframe cycle (UI plugin spec §6).
///
/// The list is a ring, because a loop repeats from its last keyframe back to
/// its first and a one-shot track is judged by the same definition. Consecutive
/// steps in one direction join into one change, so a fade drawn as many small
/// steps is one change rather than many; a change under [`MIN_FLASH_STEP`] is
/// dropped; and each pair of opposing changes is one flash. That is why a fade
/// written as `[0, 1]` and one written as `[0, 1, 0]` both count once: the
/// implied closing keyframe adds no change.
pub fn flashes_in_one_period(keyframes: &[Keyframe]) -> usize {
    let count = keyframes.len();
    if count < 2 {
        return 0;
    }
    let mut changes: Vec<f32> = Vec::new();
    let mut run = 0.0_f32;
    for index in 0..count {
        let step = keyframes[(index + 1) % count].opacity - keyframes[index].opacity;
        if step == 0.0 {
            continue;
        }
        if run != 0.0 && run.signum() == step.signum() {
            run += step;
        } else {
            if run != 0.0 {
                changes.push(run);
            }
            run = step;
        }
    }
    if run != 0.0 {
        changes.push(run);
    }
    if changes.len() > 1 && changes[0].signum() == changes[changes.len() - 1].signum() {
        let last = changes.pop().unwrap_or_default();
        changes[0] += last;
    }
    changes.retain(|change| change.abs() >= MIN_FLASH_STEP - STEP_TOLERANCE);
    if changes.len() < 2 {
        return 0;
    }
    let reversals = (0..changes.len())
        .filter(|&index| changes[index].signum() != changes[(index + 1) % changes.len()].signum())
        .count();
    reversals / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyframe_midway_between_two_frames_interpolates() {
        let frames = [
            Keyframe {
                x: 40.0,
                ..Keyframe::REST
            },
            Keyframe::REST,
        ];
        let mid = sample(&frames, 400, Easing::Linear, 200.0);
        assert!((mid.x - 20.0).abs() < 1e-4);
        assert_eq!(sample(&frames, 400, Easing::Linear, 400.0), Keyframe::REST);
        assert_eq!(sample(&[], 400, Easing::Linear, 100.0), Keyframe::REST);
        assert_eq!(sample(&[mid], 400, Easing::Linear, 100.0), mid);
    }
}
