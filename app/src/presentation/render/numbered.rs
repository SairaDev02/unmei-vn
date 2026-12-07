//! A list item's indexed control family, numbered for the item it draws.

use unmei_engine::ui::{Node as PluginNode, NodeKind};

/// The one item template with its placed family member numbered for this item:
/// the format numbers `<family>.<n>` per item, 1-based, so item `index` places
/// `<family>.<index + 1>` (`docs/ui-plugin-format.md` § Lists).
pub(crate) fn numbered_item(item: &PluginNode, family: &str, control: &str) -> PluginNode {
    let mut numbered = item.clone();
    renumber(&mut numbered, family, control);
    numbered
}

fn renumber(node: &mut PluginNode, family: &str, control: &str) {
    match &mut node.kind {
        NodeKind::Box(kind) => kind
            .children
            .iter_mut()
            .for_each(|child| renumber(child, family, control)),
        NodeKind::Slot(kind) => {
            if family_member(&kind.slot, family) {
                kind.slot = control.to_string();
            }
            kind.children
                .iter_mut()
                .for_each(|child| renumber(child, family, control));
        }
        _ => {}
    }
}

/// Whether `name` is a placed member of `family`, rather than one of the
/// family's named slots such as `gallery.card.art` or `choice.text`.
fn family_member(name: &str, family: &str) -> bool {
    name.strip_prefix(family)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|number| number.parse::<usize>().is_ok())
}
