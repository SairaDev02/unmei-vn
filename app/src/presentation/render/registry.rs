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

/// One spawned surface's root and its names, recorded so a pass over the whole
/// look — the layout rules — finds every control and slot the player draws
/// without asking each surface's owner.
#[derive(Clone, Debug, Default)]
pub(crate) struct SurfaceTree {
    pub(crate) root: Option<Entity>,
    pub(crate) controls: BTreeMap<String, Entity>,
    pub(crate) slots: BTreeMap<String, Entity>,
    pub(crate) art: BTreeMap<String, Entity>,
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
