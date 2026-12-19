//! The preview's `stage-positions` frame (stage plugin spec §12): one sprite
//! at each of the five named positions with today's play frame.
//!
//! The frame repeats the pack's first declared sprite across all five
//! positions, because a pack may declare fewer than five sprites. The sample
//! is read from the pack alone, in scene-id and line order, so the preview is
//! deterministic and changes no script or staging semantics.

use unmei_engine::{Line, Pack, Scene};

/// The pack's first available NPC and pose, repeated at each position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagePositionsSample {
    pub npc_id: String,
    pub pose: String,
}

impl StagePositionsSample {
    /// The first `sprite <npc_id> <pose>` line in scene-id and line order,
    /// falling back to the first NPC with the `neutral` pose when a pack
    /// declares no sprite line.
    pub fn first(pack: &Pack) -> Self {
        let mut scenes: Vec<&Scene> = pack.scenes.values().collect();
        scenes.sort_by(|left, right| left.id.cmp(&right.id));
        for scene in scenes {
            for line in &scene.lines {
                if let Line::Sprite { npc_id, pose, .. } = line {
                    return StagePositionsSample {
                        npc_id: npc_id.clone(),
                        pose: pose.clone(),
                    };
                }
            }
        }
        let mut npcs: Vec<&String> = pack.npcs.keys().collect();
        npcs.sort();
        let npc_id = npcs
            .first()
            .map(|id| (*id).clone())
            .unwrap_or_else(|| "actor".to_string());
        StagePositionsSample {
            npc_id,
            pose: "neutral".to_string(),
        }
    }
}
