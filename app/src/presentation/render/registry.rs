//! What a spawned surface leaves in the world for later passes: the effective
//! opacity every node draws at, the weight its words draw in, and the record of
//! each surface's root and names that the layout rules read (ui-plugin spec §9).

use std::collections::BTreeMap;

use bevy::prelude::*;

/// The weight of the face a node's words draw in, which the large-text bar of
/// the contrast rule reads (ui-plugin spec §9).
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct TextWeight(pub(crate) u16);

/// A node's effective opacity: its own times every ancestor's (ui-plugin spec
/// §9). One component carries it, so the layout rules read the product the
/// drawing used instead of recomputing it from the tree.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct EffectiveOpacity(pub(crate) f32);

/// The name a node draws under, and whether the player operates it.
///
/// It is a component rather than a map per surface because a list's item
/// template is *not* the row the player sees: every row is spawned separately
/// from the template, so a name recorded once for the template would point at a
/// hidden node and the row itself would go unjudged (ui-plugin spec §9).
#[derive(Component, Clone, Debug)]
pub(crate) struct DrawnName {
    pub(crate) name: String,
    pub(crate) control: bool,
}

/// One spawned surface's root, recorded so a pass over the whole look — the
/// layout rules — finds the tree without asking each surface's owner.
#[derive(Clone, Debug, Default)]
pub(crate) struct SurfaceTree {
    pub(crate) root: Option<Entity>,
}

/// Every surface tree this build spawned, by surface id. A rebuilt surface
/// replaces its entry; an entry whose root is gone is skipped when read.
#[derive(Resource, Debug, Default)]
pub(crate) struct SurfaceTrees {
    pub(super) trees: BTreeMap<String, SurfaceTree>,
}

impl SurfaceTrees {
    /// The trees still on screen, by surface id.
    pub(crate) fn live<'a>(
        &'a self,
        world: &'a World,
    ) -> impl Iterator<Item = (&'a str, &'a SurfaceTree)> {
        self.trees.iter().filter_map(move |(id, tree)| {
            let alive = tree.root.is_some_and(|root| world.get_entity(root).is_ok());
            alive.then_some((id.as_str(), tree))
        })
    }
}
