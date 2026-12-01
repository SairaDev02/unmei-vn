//! Rules 14, 15 and 16 (ui-plugin spec §9) over a [`LaidOut`] snapshot: nothing
//! here knows Bevy, a pack or a file, so each rule is a function of plain data
//! and its test builds the data it judges.
//!
//! A named node is a slot or a control. Placement, visibility and coverage judge
//! it; contrast and text size judge every word a named node draws, because those
//! are what a player reads.

use unmei_engine::finding::{rules, Finding, Location, Severity};
use unmei_engine::ui::Color;

use super::snapshot::{LaidNode, LaidOut, Named, Words, FRAME};

/// Every layout finding these surfaces give.
pub(crate) fn findings(surfaces: &[LaidOut]) -> Vec<Finding> {
    let mut out = Vec::new();
    for surface in surfaces {
        judge(surface, &mut out);
    }
    out
}

/// One surface's findings: each of its named nodes, in tree order.
pub(crate) fn judge(surface: &LaidOut, out: &mut Vec<Finding>) {
    let file = format!("ui/surfaces/{}.ron", surface.surface);
    for (id, index, kind) in &surface.named {
        let node = &surface.nodes[*index];
        if !node.shown {
            continue;
        }
        let anchor = *kind == Named::Slot && node.rect.width() <= 0.0 && node.rect.height() <= 0.0;
        if anchor {
            continue;
        }
        let place = Location::Field(id.clone());
        let push = |rule: &str, message: String, severity: Severity, out: &mut Vec<Finding>| {
            let mut finding = Finding::new(file.clone(), place.clone(), rule, message);
            finding.severity = severity;
            out.push(finding);
        };
        placement(id, node, &push, out);
        if covered(surface, node).is_some() {
            push(
                rules::UI_LAYOUT_COVERED,
                covered_message(id),
                Severity::Error,
                out,
            );
        }
        for (at, text) in words(surface, *index) {
            size(id, text, &push, out);
            contrast(surface, at, id, text, &push, out);
        }
    }
}

/// Placement: the rect inside the frame, with a width and a height, and the
/// effective opacity above zero (spec §9's first three rules).
fn placement(
    id: &str,
    node: &LaidNode,
    push: &impl Fn(&str, String, Severity, &mut Vec<Finding>),
    out: &mut Vec<Finding>,
) {
    let rect = node.rect;
    if node.opacity <= 0.0 {
        push(
            rules::UI_LAYOUT_HIDDEN,
            format!("`{id}` draws at effective opacity 0"),
            Severity::Error,
            out,
        );
    }
    let zero = rect.width() <= 0.0 || rect.height() <= 0.0;
    if zero {
        push(
            rules::UI_LAYOUT_EMPTY,
            format!(
                "`{id}` has no area: {:.0}×{:.0} px",
                rect.width(),
                rect.height()
            ),
            Severity::Error,
            out,
        );
    }
    let inside = node.clip.is_some()
        || (rect.min.x >= 0.0
            && rect.min.y >= 0.0
            && rect.max.x <= FRAME.x
            && rect.max.y <= FRAME.y);
    if !inside {
        push(
            rules::UI_LAYOUT_OUTSIDE,
            format!(
                "`{id}` lies outside the 1280×720 frame: {:.0} {:.0} {:.0} {:.0}",
                rect.min.x,
                rect.min.y,
                rect.width(),
                rect.height()
            ),
            Severity::Error,
            out,
        );
    }
}

/// Coverage: a whole rectangle inside a node drawn later that fills opaquely
/// (spec §9). Partial overlap is allowed, so an ornament may cross a control's
/// edge.
fn covered(surface: &LaidOut, node: &LaidNode) -> Option<()> {
    let target = node.rect;
    surface.nodes.iter().find_map(|other| {
        let later = other.stack > node.stack;
        let opaque = other.shown && other.opacity >= 1.0 && !other.image;
        let fills = other.fill.is_some_and(|fill| fill.a >= 1.0)
            || (!other.stops.is_empty() && other.stops.iter().all(|stop| stop.a >= 1.0));
        let holds = other.rect.min.x <= target.min.x
            && other.rect.min.y <= target.min.y
            && other.rect.max.x >= target.max.x
            && other.rect.max.y >= target.max.y;
        (later && opaque && fills && holds).then_some(())
    })
}

/// The words a named node draws, its own or a descendant's, with the node that
/// draws them: that node's place in the draw order is what the background is
/// read against.
fn words(surface: &LaidOut, index: usize) -> Vec<(usize, &Words)> {
    let mut out = Vec::new();
    for (position, node) in surface.nodes.iter().enumerate() {
        let under = position == index || ancestry(surface, position).contains(&index);
        if under && node.shown {
            if let Some(text) = &node.text {
                out.push((position, text));
            }
        }
    }
    out
}

/// Text size: at least 12 px (spec §9).
fn size(
    id: &str,
    text: &Words,
    push: &impl Fn(&str, String, Severity, &mut Vec<Finding>),
    out: &mut Vec<Finding>,
) {
    if text.size < 12.0 {
        push(
            rules::UI_TEXT_SIZE,
            format!(
                "`{id}` draws {:.0} px words, below the 12 px floor: \"{}\"",
                text.size,
                clip(&text.words)
            ),
            Severity::Error,
            out,
        );
    }
}

/// Contrast: the words against the fills under them, down to the first opaque
/// one. Body text needs 4.5:1; large text, at least 24 px or at least 18.66 px in
/// a SemiBold or Bold face, needs 3:1. An image or the transparent frame under
/// the words makes it unmeasurable, which is a warning (spec §9).
fn contrast(
    surface: &LaidOut,
    index: usize,
    id: &str,
    text: &Words,
    push: &impl Fn(&str, String, Severity, &mut Vec<Finding>),
    out: &mut Vec<Finding>,
) {
    let Some(candidates) = background(surface, index) else {
        push(
            rules::UI_CONTRAST_UNKNOWN,
            format!(
                "`{id}`'s words sit over an image or the frame itself, so their contrast cannot be measured"
            ),
            Severity::Warning,
            out,
        );
        return;
    };
    let ratio = candidates
        .into_iter()
        .map(|under| contrast_ratio(text.color, under))
        .fold(f32::INFINITY, f32::min);
    let large = text.size >= 24.0 || (text.size >= 18.66 && text.weight >= 600);
    let needed = if large { 3.0 } else { 4.5 };
    if ratio < needed {
        push(
            rules::UI_CONTRAST,
            format!(
                "`{id}`'s words draw at {ratio:.2}:1 against the background under them; {needed:.1}:1 is the floor for {:.0} px {} text",
                text.size,
                if large { "large" } else { "body" }
            ),
            Severity::Error,
            out,
        );
    }
}

/// The colours the words are drawn over: every shown node behind them whose rect
/// holds their centre, composited bottom to top, down to the first opaque one. A
/// gradient under them gives one candidate per stop, so the worst stop can be
/// judged; an image makes the answer unmeasurable (`None`, spec §9).
fn background(surface: &LaidOut, index: usize) -> Option<Vec<Color>> {
    let words = &surface.nodes[index];
    let target = words.rect.center();
    let mut behind: Vec<usize> = surface
        .nodes
        .iter()
        .enumerate()
        .filter(|(position, node)| {
            node.shown
                && (node.stack < words.stack || *position == index)
                && node.rect.contains(target)
        })
        .map(|(position, _)| position)
        .collect();
    // Bottom first, and the words' own node last: its fill is painted under its
    // own letters.
    behind.sort_by_key(|position| (surface.nodes[*position].stack, *position == index));
    let mut under: Vec<Color> = vec![Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    }];
    // An image covers whatever is behind it, so it is the background until an
    // opaque fill is drawn over it, and then the ratio cannot be measured.
    let mut image = false;
    for position in behind {
        let node = &surface.nodes[position];
        if node.image {
            under.clear();
            image = true;
            continue;
        }
        let layers: Vec<Color> = node
            .fill
            .iter()
            .copied()
            .chain(node.stops.iter().copied())
            .collect();
        if layers.is_empty() {
            continue;
        }
        image = false;
        let mut next = Vec::new();
        for base in &under {
            for layer in &layers {
                next.push(over(*layer, *base));
            }
        }
        // A run of gradients could multiply the candidates; the first sixteen
        // are enough to find the worst stop.
        next.truncate(16);
        under = next;
    }
    if image {
        return None;
    }
    under.retain(|base| base.a > 0.0);
    (!under.is_empty()).then_some(under)
}

/// The indices of a node's ancestors, nearest first, then the root.
fn ancestry(surface: &LaidOut, index: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = surface.nodes[index].parent;
    while let Some(position) = at {
        out.push(position);
        at = surface.nodes[position].parent;
    }
    out
}

/// One colour over another, in linear light: the way the renderer's composite
/// reaches the eye.
fn over(top: Color, bottom: Color) -> Color {
    let alpha = top.a;
    if alpha >= 1.0 {
        return top;
    }
    let mix = |a: f32, b: f32| srgb(mix_linear(a, b, alpha));
    Color {
        r: mix(top.r, bottom.r),
        g: mix(top.g, bottom.g),
        b: mix(top.b, bottom.b),
        a: alpha + bottom.a * (1.0 - alpha),
    }
}

/// WCAG's contrast ratio: the two relative luminances, the lighter over the
/// darker, plus the 0.05 flare in each.
pub(crate) fn contrast_ratio(text: Color, background: Color) -> f32 {
    let text = over(text, background);
    let one = luminance(text);
    let two = luminance(background);
    let (lighter, darker) = if one > two { (one, two) } else { (two, one) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Relative luminance from sRGB, per WCAG 2.x.
fn luminance(color: Color) -> f32 {
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// Mix two sRGB channels in linear light at `alpha` of the top one.
fn mix_linear(top: f32, bottom: f32, alpha: f32) -> f32 {
    linear(top) * alpha + linear(bottom) * (1.0 - alpha)
}

/// One linear-light channel back to sRGB, so a composite stays in the space
/// every other colour here is written in.
fn srgb(channel: f32) -> f32 {
    if channel <= 0.003_130_8 {
        channel * 12.92
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    }
}

/// One sRGB channel as linear light.
fn linear(channel: f32) -> f32 {
    if channel <= 0.040_45 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

/// The words a finding quotes, short enough for one line.
fn clip(words: &str) -> String {
    let mut out = String::new();
    for character in words.chars() {
        if out.chars().count() >= 24 {
            out.push('…');
            break;
        }
        out.push(character);
    }
    out
}

/// The message a covered node's finding carries.
fn covered_message(id: &str) -> String {
    format!("`{id}` is drawn but an opaque node drawn after it hides it")
}

#[cfg(test)]
mod tests;
