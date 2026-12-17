//! Rules 14, 15 and 16 (ui-plugin spec §9) over a [`LaidOut`] snapshot: nothing
//! here knows Bevy, a pack or a file, so each rule is a function of plain data
//! and its test builds the data it judges.
//!
//! A named node is a slot or a control. Placement, visibility and coverage judge
//! it; contrast and text size judge every word a named node draws, because those
//! are what a player reads.

use std::collections::BTreeSet;

use bevy::math::{Rect, Vec2};
use unmei_engine::finding::{rules, Finding, Location, Severity};
use unmei_engine::ui::Color;

use super::snapshot::{Clip, LaidNode, LaidOut, Named, Words, FRAME};

/// Every layout finding these surfaces give.
pub(crate) fn findings(surfaces: &[LaidOut]) -> Vec<Finding> {
    let mut out = Vec::new();
    for surface in surfaces {
        judge(surface, &mut out);
    }
    out
}

/// One surface's findings: each of its named nodes, in tree order.
///
/// A name can be drawn many times — every row of a list comes from one item
/// template, so all five title rows carry `title.continue`'s slot — and the rows
/// sit at different places. Each rule is reported once per name, with the first
/// offending row: an author fixes the tree, not the seventeenth copy of it.
pub(crate) fn judge(surface: &LaidOut, out: &mut Vec<Finding>) {
    judge_in(surface, None, out);
}

/// Judge the play surface laid out with one speaker entry's colours, faces and
/// tab: only contrast and text size, reported at `tokens.ron` `speakers.<key>`
/// (sounds and speaker style spec §10).
pub(crate) fn speaker(surface: &LaidOut, key: &str, out: &mut Vec<Finding>) {
    judge_in(surface, Some(key), out);
}

fn judge_in(surface: &LaidOut, speaker: Option<&str>, out: &mut Vec<Finding>) {
    let file = match speaker {
        Some(_) => unmei_engine::ui::FOLDER.display("tokens.ron"),
        None => format!("ui/surfaces/{}.ron", surface.surface),
    };
    let mut reported: BTreeSet<(String, &'static str)> = BTreeSet::new();
    for (id, index, kind) in &surface.named {
        let node = &surface.nodes[*index];
        if !node.shown {
            continue;
        }
        if speaker.is_none() {
            let anchor =
                *kind == Named::Slot && node.rect.width() <= 0.0 && node.rect.height() <= 0.0;
            if anchor {
                continue;
            }
        }
        let place = match speaker {
            Some(key) => Location::Field(format!("speakers.{key}")),
            None => Location::Field(id.clone()),
        };
        let mut push =
            |rule: &'static str, message: String, severity: Severity, out: &mut Vec<Finding>| {
                if !reported.insert((id.clone(), rule)) {
                    return;
                }
                let mut finding = Finding::new(file.clone(), place.clone(), rule, message);
                finding.severity = severity;
                out.push(finding);
            };

        if speaker.is_none() {
            placement(id, node, &mut push, out);
            if covered(surface, *index).is_some() {
                push(
                    rules::UI_LAYOUT_COVERED,
                    covered_message(id),
                    Severity::Error,
                    out,
                );
            }
        }
        if node.opacity <= 0.0 {
            continue;
        }
        for (at, text) in words(surface, *index) {
            size(id, text, &mut push, out);
            if !surface.nodes[at].disabled {
                contrast(surface, at, id, text, &mut push, out);
            }
        }
    }
}

/// Placement: the rect inside the frame, with a width and a height, and the
/// effective opacity above zero (spec §9's first three rules).
fn placement(
    id: &str,
    node: &LaidNode,
    push: &mut impl FnMut(&'static str, String, Severity, &mut Vec<Finding>),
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
    let where_ = match node.clip {
        None => outside_frame(rect),
        Some(clip) => outside_clip(rect, &clip),
    };
    if let Some(where_) = where_ {
        push(
            rules::UI_LAYOUT_OUTSIDE,
            format!(
                "`{id}` at {:.0} {:.0} {:.0} {:.0} {where_}",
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

/// How a rect misses the frame, or `None` when it fits (spec §9).
fn outside_frame(rect: Rect) -> Option<String> {
    let fits =
        rect.min.x >= 0.0 && rect.min.y >= 0.0 && rect.max.x <= FRAME.x && rect.max.y <= FRAME.y;
    (!fits).then(|| "lies outside the 1280×720 frame".to_string())
}

/// How a rect misses the box its container clips it to, or `None` when it fits
/// (spec §9).
///
/// An axis the container does not clip at all — Bevy leaves its bounds infinite
/// — is judged by the frame, because nothing there hides anything. An axis the
/// player scrolls asks nothing of the node: a row may sit far past the window
/// until the player scrolls to it, which is exactly why the Settings body lays
/// its decisions out below the screen. What must hold is that the window itself
/// is on the frame, or no scroll can ever show what it holds. Every other
/// clipped axis must hold the node whole.
fn outside_clip(rect: Rect, clip: &Clip) -> Option<String> {
    let judged = [
        axis(
            (rect.min.x, rect.max.x),
            (clip.rect.min.x, clip.rect.max.x),
            clip.scroll_x,
            FRAME.x,
        ),
        axis(
            (rect.min.y, rect.max.y),
            (clip.rect.min.y, clip.rect.max.y),
            clip.scroll_y,
            FRAME.y,
        ),
    ];
    let shown = |verdict: Verdict| judged.contains(&verdict);
    let seen = Rect {
        min: clip.rect.min.max(Vec2::ZERO),
        max: clip.rect.max.min(FRAME),
    };
    if shown(Verdict::Window) {
        return Some(format!(
            "sits in a window the player cannot see all of, {:.0} {:.0} {:.0} {:.0}",
            seen.min.x,
            seen.min.y,
            seen.width(),
            seen.height()
        ));
    }
    if shown(Verdict::Node) {
        return Some(format!(
            "lies outside the box its container holds it in, {:.0} {:.0} {:.0} {:.0}",
            seen.min.x,
            seen.min.y,
            seen.width(),
            seen.height()
        ));
    }
    shown(Verdict::Frame).then(|| "lies outside the 1280×720 frame".to_string())
}

/// What one axis of [`outside_clip`] says.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    /// The axis is satisfied.
    Fits,
    /// The node leaves the box on an axis it cannot be scrolled along.
    Node,
    /// The node sits in a window that is itself off the frame.
    Window,
    /// Nothing clips this axis, and the node leaves the frame on it.
    Frame,
}

/// One axis of [`outside_clip`]: `node` and `box_` are `(min, max)` pairs and
/// `frame` is the frame's extent on this axis.
fn axis(node: (f32, f32), box_: (f32, f32), scroll: bool, frame: f32) -> Verdict {
    if !box_.0.is_finite() || !box_.1.is_finite() {
        let fits = node.0 >= 0.0 && node.1 <= frame;
        return if fits { Verdict::Fits } else { Verdict::Frame };
    }
    if scroll {
        let seen = box_.0 >= 0.0 && box_.1 <= frame;
        return if seen { Verdict::Fits } else { Verdict::Window };
    }
    let (low, high) = (box_.0.max(0.0), box_.1.min(frame));
    if node.0 >= low && node.1 <= high {
        Verdict::Fits
    } else {
        Verdict::Node
    }
}

/// Coverage: a whole rectangle inside a node drawn later that fills opaquely
/// (spec §9). Partial overlap is allowed, so an ornament may cross a control's
/// edge.
///
/// A node drawn under a veil covers nothing. A dialog is drawn over the page on
/// purpose — a confirm for Reset audio floats above the Settings section it asks
/// about — and the cover there is the point of the dialog, not a control the
/// author lost. The veil is the full-frame layer whose fill is translucent, the
/// thing every dialog in the reference look hangs from.
fn covered(surface: &LaidOut, index: usize) -> Option<()> {
    let node = &surface.nodes[index];
    let target = node.rect;
    surface
        .nodes
        .iter()
        .enumerate()
        .find_map(|(other_index, other)| {
            let later = other.stack > node.stack;
            let opaque = other.shown && other.opacity >= 1.0 && !other.image;
            let fills = other.fill.is_some_and(|fill| fill.a >= 1.0)
                || (!other.stops.is_empty() && other.stops.iter().all(|stop| stop.a >= 1.0));
            let holds = other.rect.min.x <= target.min.x
                && other.rect.min.y <= target.min.y
                && other.rect.max.x >= target.max.x
                && other.rect.max.y >= target.max.y;
            let hides = later && opaque && fills && holds && hides(surface, other_index, index);
            hides.then_some(())
        })
}

/// Whether a box drawn later really hides `under` (spec §9).
///
/// A dialog's veil hides the page it floats over on purpose, so a cover that
/// comes from inside a veil counts only against the nodes hanging from that same
/// veil. The dialog's own prompt and buttons are still judged: a panel that
/// paints over its own contents is the defect the rule exists for, and the veil
/// is no excuse for it.
fn hides(surface: &LaidOut, over: usize, under: usize) -> bool {
    match veil_of(surface, over) {
        None => true,
        Some(veil) => hangs_from(surface, under, veil),
    }
}

/// The nearest full-frame translucent layer `index` hangs from, itself included.
fn veil_of(surface: &LaidOut, index: usize) -> Option<usize> {
    let mut at = Some(index);
    while let Some(position) = at {
        if is_veil(&surface.nodes[position]) {
            return Some(position);
        }
        at = surface.nodes[position].parent;
    }
    None
}

/// Whether a node is a dialog's veil: it covers the frame and its fill is not
/// opaque, so the player sees through it.
fn is_veil(node: &LaidNode) -> bool {
    let full = node.rect.min.x <= 0.0
        && node.rect.min.y <= 0.0
        && node.rect.max.x >= FRAME.x
        && node.rect.max.y >= FRAME.y;
    let translucent = node.opacity < 1.0
        || node.fill.is_some_and(|fill| fill.a < 1.0)
        || node.stops.iter().any(|stop| stop.a < 1.0);
    full && translucent
}

/// Whether `index` sits inside `ancestor`'s subtree.
fn hangs_from(surface: &LaidOut, index: usize, ancestor: usize) -> bool {
    let mut at = surface.nodes[index].parent;
    while let Some(position) = at {
        if position == ancestor {
            return true;
        }
        at = surface.nodes[position].parent;
    }
    false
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
    push: &mut impl FnMut(&'static str, String, Severity, &mut Vec<Finding>),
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
    push: &mut impl FnMut(&'static str, String, Severity, &mut Vec<Finding>),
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
