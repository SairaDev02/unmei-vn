//! The stage's draw order (stage plugin spec §2, §8, §9): a sprite's layer and
//! its NPC id decide its z, and the ambient overlays and the full-stage colour
//! layer draw above every sprite.

use std::collections::BTreeMap;

use super::description::{Placement, SPRITE_Z_BASE};

/// The z each sprite on stage draws at, keyed by NPC id: a higher layer draws
/// in front, and equal layers draw in NPC-id order (spec §2). The lowest NPC
/// id of a layer draws at the layer's own [`Placement::z`] and each later id
/// steps up within the layer's band, so every sprite of a layer stays in front
/// of the layer below and behind the layer above.
pub fn sprite_z(placements: &BTreeMap<String, Placement>) -> BTreeMap<String, f32> {
    let mut counts: BTreeMap<i32, usize> = BTreeMap::new();
    for placement in placements.values() {
        *counts.entry(placement.layer).or_default() += 1;
    }
    let mut seen: BTreeMap<i32, usize> = BTreeMap::new();
    placements
        .iter()
        .map(|(npc_id, placement)| {
            let total = counts[&placement.layer];
            let rank = seen.entry(placement.layer).or_default();
            let step = *rank as f32 / total as f32;
            *rank += 1;
            (npc_id.clone(), placement.z() + step)
        })
        .collect()
}

/// The z the ambient overlays draw at above `top_sprite_z`, the frontmost
/// sprite's z: strictly above every sprite and the background, and below the
/// full-stage colour layer (spec §9).
pub fn ambient_z(top_sprite_z: f32) -> f32 {
    above(top_sprite_z.max(SPRITE_Z_BASE))
}

/// The z the full-stage colour layer draws at above `top_sprite_z`: strictly
/// above every stage image, the ambient overlays included (spec §8).
pub fn colour_layer_z(top_sprite_z: f32) -> f32 {
    above(ambient_z(top_sprite_z))
}

/// The smallest z strictly above `z`: one above where that is representable,
/// so even a sprite on the highest layer the format allows leaves room.
fn above(z: f32) -> f32 {
    let stepped = z + 1.0;
    if stepped > z {
        stepped
    } else {
        z.next_up()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(layer: i32) -> Placement {
        Placement {
            x: 0.0,
            y: -120.0,
            scale: 1.0,
            layer,
            flip: false,
        }
    }

    /// Spec §2: sprites sharing a layer draw in NPC-id order, and every sprite
    /// of a higher layer draws in front of every sprite of a lower one.
    #[test]
    fn equal_layers_draw_in_npc_id_order_within_the_layers_band() {
        let placements = BTreeMap::from([
            ("mira".to_string(), placement(0)),
            ("ace".to_string(), placement(0)),
            ("zed".to_string(), placement(1)),
            ("boa".to_string(), placement(1)),
        ]);
        let z = sprite_z(&placements);
        assert_eq!(z["ace"], 1.0, "the layer's lowest NPC id draws at its z");
        assert!(z["ace"] < z["mira"], "ascending NPC id draws in front");
        assert!(z["boa"] < z["zed"]);
        assert!(
            z["mira"] < z["boa"],
            "the lower layer's last sprite stays behind the higher layer"
        );
    }

    /// A single sprite on a layer draws at the layer's own z, as before.
    #[test]
    fn a_lone_sprite_draws_at_its_layers_z() {
        let placements = BTreeMap::from([("ace".to_string(), placement(2))]);
        assert_eq!(sprite_z(&placements)["ace"], 3.0);
    }

    /// Spec §8, §9: the ambient overlays and the colour layer stay strictly
    /// above every sprite, whatever layer the format's `i32` names.
    #[test]
    fn the_ambient_and_colour_layers_stay_above_every_sprite_layer() {
        for layer in [-4, 0, 20, i32::MAX] {
            let placements = BTreeMap::from([
                ("ace".to_string(), placement(layer)),
                ("zed".to_string(), placement(layer)),
            ]);
            let top = sprite_z(&placements)
                .into_values()
                .fold(SPRITE_Z_BASE, f32::max);
            let ambient = ambient_z(top);
            let colour = colour_layer_z(top);
            assert!(ambient > top, "layer {layer}: {ambient} > {top}");
            assert!(colour > ambient, "layer {layer}: {colour} > {ambient}");
        }
    }

    /// An empty stage leaves the ambient overlay above the background and
    /// above the sprite base layer.
    #[test]
    fn the_ambient_layer_stays_above_an_empty_stage() {
        let ambient = ambient_z(SPRITE_Z_BASE);
        assert!(ambient > SPRITE_Z_BASE);
        assert!(colour_layer_z(SPRITE_Z_BASE) > ambient);
    }
}
