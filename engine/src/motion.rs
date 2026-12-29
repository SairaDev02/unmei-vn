//! The keyframe motion vocabulary shared by UI loops and stage tracks: the
//! easing curves, a keyframe's properties, linear interpolation and the flash
//! cap (UI plugin spec §6, stage plugin spec §7, §10).
//!
//! A keyframe states what it changes and leaves every other property at its
//! neutral value, which is what makes one keyframe a complete statement of the
//! pose it holds. The flash definition reads opacity only: consecutive steps
//! in one direction join into one change, changes under the minimum step are
//! dropped, and each pair of opposing changes is one flash.
//!
//! The authored forms of all three are read here too: a UI loop and a stage
//! track spell their easing and keyframes the same way, so one parser serves
//! both, and only the `x`/`y` reader is the format's own (a UI offset may name
//! a spacing token, a stage track states a number).

use crate::plugin_value::{self as value, Fields, Report};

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

/// Whether a one-shot track's `flashes` over `duration_ms` exceed
/// [`MAX_FLASHES_PER_SECOND`] (stage plugin spec §10).
///
/// A track shorter than a second compares its whole flash count to the cap
/// without scaling. A track of a second or longer compares the per-second rate
/// as integers, keeping the cap exact at its boundary.
pub fn exceeds_flash_cap(flashes: usize, duration_ms: u32) -> bool {
    let flashes = flashes as u64;
    if duration_ms < 1000 {
        flashes > MAX_FLASHES_PER_SECOND
    } else {
        flashes * 1000 > MAX_FLASHES_PER_SECOND * u64::from(duration_ms)
    }
}

/// Whether a loop's `flashes` in one `period_ms` cycle exceed
/// [`MAX_FLASHES_PER_SECOND`] (UI plugin spec §6, stage plugin spec §9).
///
/// A loop repeats, so its rate scales any period to one second, including a
/// period under a second; the rate compares as integers, keeping the cap exact
/// at its boundary.
pub fn exceeds_loop_flash_cap(flashes: usize, period_ms: u32) -> bool {
    let flashes = flashes as u64;
    flashes * 1000 > MAX_FLASHES_PER_SECOND * u64::from(period_ms)
}

/// The flashes per second `flashes` in `span_ms` represents.
pub fn flash_rate(flashes: usize, span_ms: u32) -> f64 {
    if span_ms == 0 {
        return if flashes == 0 { 0.0 } else { f64::INFINITY };
    }
    flashes as f64 * 1000.0 / f64::from(span_ms)
}

/// The flashes in one keyframe cycle of a loop (UI plugin spec §6).
///
/// The list is a ring, because a loop repeats from its last keyframe back to
/// its first. Consecutive steps in one direction join into one change, so a
/// fade drawn as many small steps is one change rather than many; a change
/// under [`MIN_FLASH_STEP`] is dropped; and each pair of opposing changes is
/// one flash. That is why a fade written as `[0, 1]` and one written as
/// `[0, 1, 0]` both count once: the implied closing keyframe adds no change.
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

/// The flashes along a one-shot track from its first keyframe to its last
/// (stage plugin spec §10).
///
/// The keyframes are a line, not a ring: no closing step joins the last
/// keyframe back to the first, so a single fade from `1` to `0` is one change
/// and no flash. Consecutive steps in one direction join into one change, a
/// change under [`MIN_FLASH_STEP`] is dropped and any same-direction changes
/// it separated join, and each pair of opposing changes is one flash: `n`
/// alternating changes are `n ÷ 2` flashes, rounded down.
pub fn flashes_in_track(keyframes: &[Keyframe]) -> usize {
    let mut changes: Vec<f32> = Vec::new();
    let mut run = 0.0_f32;
    for pair in keyframes.windows(2) {
        let step = pair[1].opacity - pair[0].opacity;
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
    let mut kept: Vec<f32> = Vec::new();
    for change in changes {
        if change.abs() < MIN_FLASH_STEP - STEP_TOLERANCE {
            continue;
        }
        if let Some(last) = kept.last_mut() {
            if last.signum() == change.signum() {
                *last += change;
                continue;
            }
        }
        kept.push(change);
    }
    kept.len() / 2
}

/// Read an authored easing name: `linear` or `ease-in-out`.
pub(crate) fn parse_easing(value: ron::Value, path: &str, report: &mut Report) -> Option<Easing> {
    value::variant(
        value,
        path,
        &[
            ("linear", Easing::Linear),
            ("ease-in-out", Easing::EaseInOut),
        ],
        report,
    )
}

/// An opacity from 0 to 1, the range a keyframe and a paint state both state it
/// in.
pub(crate) fn parse_opacity(value: ron::Value, path: &str, report: &mut Report) -> Option<f32> {
    let number = value::number(value, path, report)?;
    if !(0.0..=1.0).contains(&number) {
        report.claim(path, format!("opacity runs from 0 to 1, found {number}"));
        return None;
    }
    Some(number as f32)
}

/// Read one authored keyframe: the five properties, each left at its neutral
/// value when the keyframe omits it. `length` reads an `x`/`y` offset.
pub(crate) fn parse_keyframe(
    value: ron::Value,
    path: &str,
    length: &mut dyn FnMut(ron::Value, &str, &mut Report) -> Option<f32>,
    report: &mut Report,
) -> Option<Keyframe> {
    let mut fields = Fields::new(value, path, report)?;
    let opacity = match fields.take("opacity") {
        Some(value) => parse_opacity(value, &fields.path("opacity"), report)?,
        None => 1.0,
    };
    let x = match fields.take("x") {
        Some(value) => length(value, &fields.path("x"), report)?,
        None => 0.0,
    };
    let y = match fields.take("y") {
        Some(value) => length(value, &fields.path("y"), report)?,
        None => 0.0,
    };
    let scale = match fields.take("scale") {
        Some(value) => value::number(value, &fields.path("scale"), report)? as f32,
        None => 1.0,
    };
    let rotation_deg = match fields.take("rotation_deg") {
        Some(value) => value::number(value, &fields.path("rotation_deg"), report)? as f32,
        None => 0.0,
    };
    if !fields.finish(report, " in a keyframe") {
        return None;
    }
    Some(Keyframe {
        opacity,
        x,
        y,
        scale,
        rotation_deg,
    })
}

/// Read an authored list of keyframes, each reported at its own index path.
pub(crate) fn parse_keyframes(
    value: ron::Value,
    path: &str,
    length: &mut dyn FnMut(ron::Value, &str, &mut Report) -> Option<f32>,
    report: &mut Report,
) -> Option<Vec<Keyframe>> {
    let items = value::seq(value, path, report)?;
    let mut keyframes = Vec::with_capacity(items.len());
    let mut ok = true;
    for (index, item) in items.into_iter().enumerate() {
        match parse_keyframe(item, &format!("{path}[{index}]"), length, report) {
            Some(keyframe) => keyframes.push(keyframe),
            None => ok = false,
        }
    }
    ok.then_some(keyframes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(opacities: &[f32]) -> Vec<Keyframe> {
        opacities
            .iter()
            .map(|&opacity| Keyframe {
                opacity,
                ..Keyframe::REST
            })
            .collect()
    }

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

    #[test]
    fn a_single_fade_is_no_flash_before_its_next_opposite_change() {
        assert_eq!(flashes_in_track(&frames(&[1.0, 0.0])), 0);
        assert_eq!(flashes_in_track(&frames(&[0.0, 1.0])), 0);
        assert_eq!(flashes_in_track(&frames(&[1.0, 0.8])), 0);
        assert_eq!(flashes_in_one_period(&frames(&[1.0, 0.0])), 1);
    }

    #[test]
    fn a_track_line_halves_its_alternating_changes_and_rounds_down() {
        assert_eq!(
            flashes_in_track(&frames(&[1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0])),
            3
        );
        assert_eq!(
            flashes_in_track(&frames(&[0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0])),
            4
        );
        assert_eq!(flashes_in_track(&frames(&[1.0, 0.0, 1.0])), 1);
        assert_eq!(flashes_in_track(&frames(&[1.0, 0.0, 1.0, 0.0, 1.0])), 2);
    }

    #[test]
    fn a_change_under_two_tenths_is_dropped_from_a_track_line() {
        assert_eq!(flashes_in_track(&frames(&[1.0, 0.0, 0.15, 0.0, 1.0])), 1);
        assert_eq!(flashes_in_track(&frames(&[0.0, 0.8, 0.76, 1.0])), 0);
    }

    #[test]
    fn a_short_track_counts_whole_flashes_and_a_longer_track_scales() {
        assert!(!exceeds_flash_cap(3, 300));
        assert!(exceeds_flash_cap(4, 300));
        assert!(!exceeds_flash_cap(3, 999));
        assert!(exceeds_flash_cap(4, 999));
        assert!(!exceeds_flash_cap(3, 1000));
        assert!(exceeds_flash_cap(4, 1000));
        assert!(!exceeds_flash_cap(6, 2000));
        assert!(exceeds_flash_cap(7, 2000));
        assert!(!exceeds_flash_cap(0, 0));
        assert!(exceeds_flash_cap(4, 0));
    }

    #[test]
    fn a_loop_keeps_its_per_second_rate_below_one_second() {
        assert!(!exceeds_loop_flash_cap(1, 400));
        assert!(exceeds_loop_flash_cap(2, 400));
        assert!(!exceeds_loop_flash_cap(3, 1000));
        assert!(exceeds_loop_flash_cap(4, 1000));
    }
}
