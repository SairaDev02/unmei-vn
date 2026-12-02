//! Rules 14 to 16, judged on hand-built layouts: every acceptance case of
//! issue #119 is one test here, and each names the rule it expects.

use bevy::prelude::{Rect, Vec2};
use unmei_engine::finding::{rules, Finding, Severity};
use unmei_engine::ui::Color;

use super::*;

/// A colour from 0..1 sRGB channels, opaque.
fn srgb(r: f32, g: f32, b: f32) -> Color {
    Color { r, g, b, a: 1.0 }
}

fn grey(level: f32) -> Color {
    srgb(level, level, level)
}

fn white() -> Color {
    srgb(1.0, 1.0, 1.0)
}

/// A node with a rect, a stack position and nothing painted.
fn node(x: f32, y: f32, w: f32, h: f32, stack: u32) -> LaidNode {
    LaidNode {
        parent: None,
        rect: Rect {
            min: Vec2::new(x, y),
            max: Vec2::new(x + w, y + h),
        },
        stack,
        shown: true,
        opacity: 1.0,
        fill: None,
        stops: Vec::new(),
        image: false,
        clip: None,
        disabled: false,
        text: None,
    }
}

fn words(color: Color, size: f32, weight: u16) -> Words {
    Words {
        words: "Read me".to_string(),
        color,
        size,
        weight,
    }
}

/// A page-filling fill under everything, so words have a background.
fn page() -> LaidNode {
    LaidNode {
        fill: Some(srgb(0.05, 0.05, 0.07)),
        ..node(0.0, 0.0, 1280.0, 720.0, 0)
    }
}

/// A surface whose root is the page, one named node under it, and any extra
/// layer drawn after both.
fn surface(control: LaidNode, extras: Vec<LaidNode>) -> LaidOut {
    let mut nodes = vec![page(), control];
    nodes[1].parent = Some(0);
    let mut named = vec![("play.prose".to_string(), 1usize, Named::Control)];
    for mut extra in extras {
        extra.parent = Some(0);
        named.push(("extra".to_string(), nodes.len(), Named::Slot));
        nodes.push(extra);
    }
    named.truncate(1);
    LaidOut {
        surface: "play".to_string(),
        nodes,
        named,
    }
}

fn judge_one(surface: &LaidOut) -> Vec<Finding> {
    let mut out = Vec::new();
    super::judge(surface, &mut out);
    out
}

fn rules_of(findings: &[Finding]) -> Vec<&str> {
    findings
        .iter()
        .map(|finding| finding.rule.as_str())
        .collect()
}

#[test]
fn a_control_off_the_frame_is_outside() {
    let surface = surface(node(1300.0, 40.0, 200.0, 40.0, 1), vec![]);
    assert_eq!(rules_of(&judge_one(&surface)), [rules::UI_LAYOUT_OUTSIDE]);
}

#[test]
fn a_control_with_no_size_is_empty() {
    let surface = surface(node(40.0, 40.0, 0.0, 0.0, 1), vec![]);
    assert_eq!(rules_of(&judge_one(&surface)), [rules::UI_LAYOUT_EMPTY]);
}

#[test]
fn a_control_at_opacity_zero_is_hidden() {
    let hidden = LaidNode {
        opacity: 0.0,
        ..node(40.0, 40.0, 200.0, 40.0, 1)
    };
    let surface = surface(hidden, vec![]);
    assert_eq!(rules_of(&judge_one(&surface)), [rules::UI_LAYOUT_HIDDEN]);
}

#[test]
fn a_control_under_an_opaque_box_drawn_after_it_is_covered() {
    let boxed = LaidNode {
        fill: Some(srgb(0.1, 0.1, 0.1)),
        ..node(20.0, 20.0, 240.0, 80.0, 5)
    };
    let surface = surface(node(40.0, 40.0, 200.0, 40.0, 1), vec![boxed]);
    assert_eq!(rules_of(&judge_one(&surface)), [rules::UI_LAYOUT_COVERED]);
}

/// WCAG leaves an inactive component's text out of the contrast bar, and a
/// disabled control is how variant E says a row is off (spec §9, read with
/// Default look §3).
#[test]
fn a_disabled_controls_words_are_not_measured_for_contrast() {
    let faint = Color {
        r: 0.8,
        g: 0.8,
        b: 0.85,
        a: 0.35,
    };
    let words_at = 1usize;
    let mut off = surface(node(40.0, 40.0, 200.0, 40.0, 1), vec![]);
    off.nodes[0].fill = Some(srgb(0.16, 0.17, 0.22));
    off.nodes[words_at].text = Some(words(faint, 22.0, 400));
    off.nodes[words_at].disabled = true;
    assert_eq!(
        judge_one(&off),
        [],
        "a disabled row's label is meant to be dim"
    );

    let mut on = off.clone();
    on.nodes[words_at].disabled = false;
    assert_eq!(
        rules_of(&judge_one(&on)),
        [rules::UI_CONTRAST],
        "the same tone on an enabled row fails"
    );
}

/// A clip box and the axes its container scrolls, in the shape the snapshot
/// hands the rules.
fn clip(rect: Rect, scroll_x: bool, scroll_y: bool) -> Clip {
    Clip {
        rect,
        scroll_x,
        scroll_y,
    }
}

fn boxed(min: Vec2, max: Vec2) -> Rect {
    Rect { min, max }
}

/// A node the Settings body scrolls: its y may sit past the window, its x may
/// not, and the window itself has to be on the frame.
#[test]
fn a_control_inside_a_scrolling_box_is_judged_on_the_axis_that_cannot_scroll() {
    let viewport = clip(
        boxed(Vec2::new(302.0, 74.0), Vec2::new(978.0, 646.0)),
        false,
        true,
    );
    let low = LaidNode {
        clip: Some(viewport),
        ..node(320.0, 900.0, 436.0, 32.0, 1)
    };
    assert_eq!(
        judge_one(&surface(low, vec![])),
        [],
        "a row below the window is reached by scrolling"
    );

    let aside = LaidNode {
        clip: Some(viewport),
        ..node(1300.0, 300.0, 436.0, 32.0, 1)
    };
    assert_eq!(
        rules_of(&judge_one(&surface(aside, vec![]))),
        [rules::UI_LAYOUT_OUTSIDE],
        "nothing scrolls x, so a control off the frame stays hidden"
    );
}

/// A box that clips but does not scroll, the gallery's grid, holds its children
/// on both axes.
#[test]
fn a_control_inside_a_clipping_box_that_does_not_scroll_is_judged_on_both_axes() {
    let window = clip(
        boxed(Vec2::new(40.0, 40.0), Vec2::new(640.0, 320.0)),
        false,
        false,
    );
    let beyond = LaidNode {
        clip: Some(window),
        ..node(40.0, 400.0, 200.0, 40.0, 1)
    };
    assert_eq!(
        rules_of(&judge_one(&surface(beyond, vec![]))),
        [rules::UI_LAYOUT_OUTSIDE]
    );
}

/// A scrolling window that is itself off the frame can never show what it holds.
#[test]
fn a_scrolling_window_off_the_frame_fails() {
    let off = clip(
        boxed(Vec2::new(1300.0, 74.0), Vec2::new(1700.0, 646.0)),
        false,
        true,
    );
    let inside = LaidNode {
        clip: Some(off),
        ..node(1320.0, 100.0, 200.0, 40.0, 1)
    };
    assert_eq!(
        rules_of(&judge_one(&surface(inside, vec![]))),
        [rules::UI_LAYOUT_OUTSIDE]
    );
}

/// A dialog hangs from a full-frame translucent veil, so the page it floats over
/// is covered on purpose (spec §9's covered rule, read with §4.3's modal).
#[test]
fn a_control_outside_the_veil_is_not_covered_by_the_dialog_over_it() {
    let veil = LaidNode {
        fill: Some(Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.45,
        }),
        ..node(0.0, 0.0, 1280.0, 720.0, 4)
    };
    let panel = LaidNode {
        fill: Some(srgb(0.1, 0.1, 0.1)),
        ..node(430.0, 250.0, 420.0, 200.0, 5)
    };
    let mut surface = surface(node(440.0, 300.0, 300.0, 40.0, 1), vec![veil, panel]);
    let panel_at = surface.nodes.len() - 1;
    surface.nodes[panel_at].parent = Some(panel_at - 1);
    assert_eq!(judge_one(&surface), []);
}

/// The veil is no excuse inside itself: a dialog's own panel that paints over the
/// dialog's own control is the defect the rule exists for.
#[test]
fn a_control_inside_the_veil_is_covered_by_the_dialog_s_panel() {
    let veil = LaidNode {
        fill: Some(Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.45,
        }),
        ..node(0.0, 0.0, 1280.0, 720.0, 4)
    };
    let panel = LaidNode {
        fill: Some(srgb(0.1, 0.1, 0.1)),
        ..node(430.0, 250.0, 420.0, 200.0, 5)
    };
    let mut surface = surface(node(440.0, 300.0, 300.0, 40.0, 2), vec![veil, panel]);
    let veil_at = 2;
    let panel_at = surface.nodes.len() - 1;
    surface.nodes[1].parent = Some(veil_at);
    surface.nodes[panel_at].parent = Some(veil_at);
    assert_eq!(
        rules_of(&judge_one(&surface)),
        [rules::UI_LAYOUT_COVERED],
        "the dialog's own control is hidden by its own panel"
    );
}

/// Partial overlap is allowed: an ornament may cross a control's edge
/// (spec §9, decided 2026-11-20).
#[test]
fn an_ornament_overlapping_half_a_control_passes() {
    let ornament = LaidNode {
        fill: Some(srgb(0.1, 0.1, 0.1)),
        ..node(140.0, 20.0, 240.0, 80.0, 5)
    };
    let surface = surface(node(40.0, 40.0, 200.0, 40.0, 1), vec![ornament]);
    assert_eq!(judge_one(&surface), []);
}

/// A translucent layer drawn later hides nothing.
#[test]
fn a_translucent_layer_drawn_after_a_control_covers_nothing() {
    let veil = LaidNode {
        fill: Some(Color {
            a: 0.45,
            ..srgb(0.0, 0.0, 0.0)
        }),
        ..node(0.0, 0.0, 1280.0, 720.0, 5)
    };
    let surface = surface(node(40.0, 40.0, 200.0, 40.0, 1), vec![veil]);
    assert_eq!(judge_one(&surface), []);
}

/// A box drawn *before* the control covers nothing, however opaque.
#[test]
fn a_box_drawn_before_a_control_covers_nothing() {
    let behind = LaidNode {
        fill: Some(srgb(0.1, 0.1, 0.1)),
        ..node(0.0, 0.0, 1280.0, 720.0, 0)
    };
    let surface = surface(node(40.0, 40.0, 200.0, 40.0, 5), vec![behind]);
    assert_eq!(judge_one(&surface), []);
}

#[test]
fn fourteen_pixel_grey_words_on_a_mid_grey_box_fail_contrast() {
    let mut control = node(40.0, 40.0, 400.0, 40.0, 1);
    control.fill = Some(grey(0.5333));
    control.text = Some(words(grey(0.4667), 14.0, 400));
    let surface = surface(control, vec![]);
    assert_eq!(rules_of(&judge_one(&surface)), [rules::UI_CONTRAST]);
}

/// Large text clears the same background at 3:1 (spec §9).
#[test]
fn the_same_words_at_twenty_four_pixels_pass_at_three_to_one() {
    let mut control = node(40.0, 40.0, 400.0, 40.0, 1);
    control.fill = Some(grey(0.5333));
    control.text = Some(words(white(), 24.0, 400));
    let findings = judge_one(&surface(control, vec![]));
    assert_eq!(findings, [], "{findings:?}");
}

/// And the large-text bar is what let it through: the same pair as body text is
/// below 4.5:1.
#[test]
fn the_same_pair_as_body_text_still_fails() {
    let mut control = node(40.0, 40.0, 400.0, 40.0, 1);
    control.fill = Some(grey(0.5333));
    control.text = Some(words(white(), 18.0, 400));
    let surface = surface(control, vec![]);
    assert_eq!(rules_of(&judge_one(&surface)), [rules::UI_CONTRAST]);
}

/// 18.66 px in a SemiBold face is large text, so the same size in a regular face
/// is not (spec §9).
#[test]
fn semibold_at_eighteen_point_six_six_pixels_counts_as_large() {
    let mut control = node(40.0, 40.0, 400.0, 40.0, 1);
    control.fill = Some(grey(0.5333));
    control.text = Some(words(white(), 18.66, 600));
    assert_eq!(judge_one(&surface(control.clone(), vec![])), []);
    control.text = Some(words(white(), 18.66, 400));
    assert_eq!(
        rules_of(&judge_one(&surface(control, vec![]))),
        [rules::UI_CONTRAST]
    );
}

/// Words over an image cannot be measured: a warning, so the check stays at exit
/// 0 (spec §9).
#[test]
fn words_over_an_image_report_unknown() {
    let art = LaidNode {
        image: true,
        ..node(0.0, 0.0, 1280.0, 720.0, 1)
    };
    let mut control = node(40.0, 40.0, 200.0, 40.0, 2);
    control.text = Some(words(white(), 14.0, 400));
    let surface = surface(control, vec![art]);
    let findings = judge_one(&surface);
    assert_eq!(rules_of(&findings), [rules::UI_CONTRAST_UNKNOWN]);
    assert_eq!(findings[0].severity, Severity::Warning);
}

#[test]
fn eleven_pixel_words_fail_the_size_floor() {
    let mut control = node(40.0, 40.0, 400.0, 40.0, 1);
    control.text = Some(words(white(), 11.0, 400));
    let surface = surface(control, vec![]);
    assert_eq!(rules_of(&judge_one(&surface)), [rules::UI_TEXT_SIZE]);
}

/// The background is the composite down to the first opaque fill, so a
/// translucent layer under the words joins it and can turn a pass into a failure.
#[test]
fn a_translucent_layer_under_the_words_joins_the_composite() {
    let mut control = node(40.0, 40.0, 400.0, 40.0, 1);
    control.fill = Some(Color {
        a: 0.5,
        ..grey(0.0)
    });
    control.text = Some(words(white(), 14.0, 400));
    let surface = surface(control, vec![]);
    assert_eq!(judge_one(&surface), [], "dark under the words reads");

    let mut veil = node(0.0, 0.0, 1280.0, 720.0, 0);
    veil.fill = Some(Color {
        a: 0.5,
        ..grey(1.0)
    });
    veil.parent = Some(0);
    let mut layered = surface;
    layered.nodes.push(veil);
    assert_eq!(
        rules_of(&judge_one(&layered)),
        [rules::UI_CONTRAST],
        "the same words over a half-white veil are washed out"
    );
}

/// A named node inside the frame, drawn, with words that read: nothing to
/// report.
#[test]
fn a_good_control_is_silent() {
    let mut control = node(40.0, 40.0, 400.0, 40.0, 1);
    control.text = Some(words(srgb(0.9, 0.9, 0.92), 15.0, 400));
    let surface = surface(control, vec![]);
    assert_eq!(judge_one(&surface), []);
}

/// A hidden node's words are not read: the player never sees them, and the
/// hidden finding is the one that names the cause.
#[test]
fn words_under_a_hidden_node_are_not_judged() {
    let mut hidden = node(0.0, 0.0, 1280.0, 720.0, 0);
    hidden.shown = false;
    let mut control = node(40.0, 40.0, 400.0, 40.0, 1);
    control.text = Some(words(white(), 11.0, 400));
    let mut surface = surface(control, vec![]);
    surface.nodes[1].parent = Some(2);
    hidden.parent = None;
    surface.nodes.push(hidden);
    let findings = judge_one(&surface);
    assert_eq!(rules_of(&findings), [rules::UI_TEXT_SIZE]);
}

#[test]
fn the_ratio_matches_the_wcag_arithmetic() {
    let ratio = contrast_ratio(white(), srgb(0.0, 0.0, 0.0));
    assert!((ratio - 21.0).abs() < 0.01, "{ratio}");
}

/// Every finding names the plugin's surface file and the control id, so an agent
/// reading the check knows where to look.
#[test]
fn a_finding_names_the_surface_file_and_the_control() {
    let surface = surface(node(1300.0, 40.0, 200.0, 40.0, 1), vec![]);
    let findings = judge_one(&surface);
    assert_eq!(findings[0].file, "ui/surfaces/play.ron");
    assert_eq!(findings[0].path.to_string(), "play.prose");
    assert_eq!(findings[0].severity, Severity::Error);
}
