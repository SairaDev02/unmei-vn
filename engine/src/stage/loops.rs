//! A stage loop (stage plugin spec §9, §10, §11): the shared UI-plugin
//! keyframe vocabulary repeating on a period of at least 400 ms, with the
//! keyframe cap and the flash cap of §10.
//!
//! Ambient overlays and an NPC's idle loop are both a [`Loop`] parsed and
//! judged here, so the floor, the cap and the flash rule cannot drift between
//! the two places a stage file authors a loop.

use crate::finding::rules;
use crate::motion::{Easing, Keyframe};
use crate::plugin_value::Report;

use super::caps;
use super::motion::{self, entries};

/// The shortest period a stage loop may have (spec §9).
pub const MIN_PERIOD_MS: u32 = 400;

/// A loop that repeats forever from the moment it runs: its period, easing and
/// evenly spaced keyframes. Omitted keyframe properties are neutral.
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub period_ms: u32,
    pub easing: Easing,
    pub keyframes: Vec<Keyframe>,
}

/// Read one authored loop: `period_ms`, `easing` and `keyframes`, with no other
/// field. The floor, the keyframe cap and the flash cap are judged by
/// [`check`], so a shape error and a loop rule are never reported for one
/// field.
pub(super) fn parse(value: ron::Value, path: &str, report: &mut Report) -> Option<Loop> {
    let mut fields = entries(value, path, report, "a loop")?;
    let period_ms = period(&mut fields, path, report)?;
    let easing = motion::easing(&mut fields, path, report)?;
    let frames = match fields.remove("keyframes") {
        Some(value) => value,
        None => {
            report.claim(
                &format!("{path}.keyframes"),
                "missing `keyframes`".to_string(),
            );
            return None;
        }
    };
    let keyframes = motion::keyframes(frames, &format!("{path}.keyframes"), report)?;
    let mut ok = true;
    for name in fields.keys() {
        report.claim(
            &format!("{path}.{name}"),
            format!("unknown property `{name}` in a loop"),
        );
        ok = false;
    }
    ok.then_some(Loop {
        period_ms,
        easing,
        keyframes,
    })
}

/// Judge a loop's caps and flash rate: more keyframes than §11 allows is
/// `stage.cap`, a period under the 400 ms floor is `stage.parse`, and a flash
/// rate over §10's cap is `stage.motion.flash`. A loop under the floor is not
/// also judged for flashes, as the UI plugin's period rule leaves it.
pub(super) fn check(subject: &str, motion: &Loop, path: &str, report: &mut Report) {
    if motion.keyframes.len() > caps::MAX_KEYFRAMES {
        report.rule(
            path,
            rules::STAGE_CAP,
            format!(
                "loop `{subject}` has {} keyframes; the cap is {}",
                motion.keyframes.len(),
                caps::MAX_KEYFRAMES
            ),
        );
    }
    if motion.period_ms < MIN_PERIOD_MS {
        report.claim(
            &format!("{path}.period_ms"),
            format!(
                "loop `{subject}` has a period of {} ms; the floor is {MIN_PERIOD_MS} ms",
                motion.period_ms
            ),
        );
        return;
    }
    let flashes = crate::motion::flashes_in_one_period(&motion.keyframes);
    if crate::motion::exceeds_loop_flash_cap(flashes, motion.period_ms) {
        let rate = crate::motion::flash_rate(flashes, motion.period_ms);
        report.rule(path, rules::STAGE_MOTION_FLASH, format!(
                "loop `{subject}` flashes {flashes} times in its {} ms period, {rate:.1} a second; the cap is {}",
                motion.period_ms,
                crate::motion::MAX_FLASHES_PER_SECOND
            ));
    }
}

fn period(
    fields: &mut std::collections::BTreeMap<String, ron::Value>,
    path: &str,
    report: &mut Report,
) -> Option<u32> {
    let field = format!("{path}.period_ms");
    let value = match fields.remove("period_ms") {
        Some(value) => value,
        None => {
            report.claim(&field, "missing `period_ms`".to_string());
            return None;
        }
    };
    let number = motion::number(value, &field, report)?;
    if number < 0.0 || number.fract() != 0.0 || number > f64::from(u32::MAX) {
        report.claim(
            &field,
            format!("period_ms must be a whole number of milliseconds from 0, found {number}"),
        );
        return None;
    }
    Some(number as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loop_of(period_ms: u32, opacities: &[f32]) -> Loop {
        Loop {
            period_ms,
            easing: Easing::Linear,
            keyframes: opacities
                .iter()
                .map(|opacity| Keyframe {
                    opacity: *opacity,
                    ..Keyframe::REST
                })
                .collect(),
        }
    }

    #[test]
    fn a_loop_parses_its_period_easing_and_keyframes() {
        let mut findings = Vec::new();
        let value = ron::from_str(
            "(period_ms: 1200, easing: \"ease-in-out\", keyframes: [(opacity: 0.5), ()])",
        )
        .unwrap();
        let motion = parse(
            value,
            "ambients.rain",
            &mut crate::stage::test_report(&mut findings),
        )
        .expect("the loop parses");
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(motion.period_ms, 1200);
        assert_eq!(motion.easing, Easing::EaseInOut);
        assert_eq!(motion.keyframes.len(), 2);
        assert_eq!(motion.keyframes[1], Keyframe::REST);
    }

    /// Spec §9, rule 20: more than three flashes in one second is
    /// `stage.motion.flash`, judged over the loop's period.
    #[test]
    fn a_loop_flashing_over_three_a_second_is_flagged() {
        let mut findings = Vec::new();
        let fast = loop_of(1000, &[1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0]);
        check(
            "rain",
            &fast,
            "ambients.rain",
            &mut crate::stage::test_report(&mut findings),
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_MOTION_FLASH);
        assert_eq!(
            findings[0].path,
            crate::finding::Location::Field("ambients.rain".into())
        );

        let mut slow_findings = Vec::new();
        let slow = loop_of(2000, &[1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0]);
        check(
            "rain",
            &slow,
            "ambients.rain",
            &mut crate::stage::test_report(&mut slow_findings),
        );
        assert!(slow_findings.is_empty(), "{slow_findings:?}");
    }

    #[test]
    fn a_period_under_the_floor_and_too_many_keyframes_are_reported() {
        let mut findings = Vec::new();
        let short = loop_of(200, &[1.0, 0.0, 1.0]);
        check(
            "idle",
            &short,
            "npcs.ace.idle",
            &mut crate::stage::test_report(&mut findings),
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_PARSE);
        assert_eq!(
            findings[0].path,
            crate::finding::Location::Field("npcs.ace.idle.period_ms".into())
        );

        let mut many = Vec::new();
        let over = loop_of(1000, &vec![1.0; caps::MAX_KEYFRAMES + 1]);
        check(
            "idle",
            &over,
            "npcs.ace.idle",
            &mut crate::stage::test_report(&mut many),
        );
        assert_eq!(many.len(), 1, "{many:?}");
        assert_eq!(many[0].rule, rules::STAGE_CAP);
    }
}
