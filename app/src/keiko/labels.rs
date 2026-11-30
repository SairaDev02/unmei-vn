//! What a control's words are: the label the renderer recorded on the control,
//! or the text its drawn parts hold in reading order (`docs/keiko-spec.md` §5.1).

use bevy::prelude::*;

pub(super) fn node_label(world: &World, entity: Entity) -> String {
    if let Some(words) = world.get::<crate::presentation::render::ControlLabel>(entity) {
        return words.0.clone();
    }
    let mut label = String::new();
    collect_label(world, entity, &mut label, 0);
    label.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn collect_label(world: &World, entity: Entity, out: &mut String, depth: usize) {
    if depth > 6 {
        return;
    }
    // A hidden node's text is not on screen, so it is not part of the
    // control's label. The key row's placeholder is the one such child: it is
    // drawn only while the row is `Not set` and the field empty.
    if world.get::<Visibility>(entity) == Some(&Visibility::Hidden) {
        return;
    }
    // Separate fragments with one space: a control's label is the text its
    // parts show, in reading order, not those parts run together. `node_label`
    // then collapses the result to single spaces.
    if out.chars().last().is_some_and(|last| last != ' ') {
        out.push(' ');
    }
    if let Some(text) = world.get::<Text>(entity) {
        out.push_str(text.as_str());
    }
    if let Some(span) = world.get::<bevy::text::TextSpan>(entity) {
        out.push_str(&span.0);
    }
    if let Some(children) = world.get::<Children>(entity) {
        for child in children.iter() {
            collect_label(world, child, out, depth + 1);
        }
    }
}
