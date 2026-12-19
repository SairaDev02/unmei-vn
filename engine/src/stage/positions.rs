//! Script checks for named positions (stage plugin spec §2, §13, §16): two
//! sprites placed at one position in a straight run of lines are both drawn,
//! and `--check` warns once at the later placement.

use std::collections::BTreeMap;

use crate::content::{Line, Pack, Scene};
use crate::finding::{rules, Finding};

use super::description::Position;

/// The `stage.position.shared` warnings of every scene in the pack, ordered by
/// file and line.
///
/// A straight run ends at a label, jump, `if` or `choice` (and the `else` arm
/// marker): placements in different runs never share a warning. A hidden
/// sprite leaves the run, while a later `sprite` line without `at` keeps the
/// position it already had.
pub fn position_findings(pack: &Pack) -> Vec<Finding> {
    let mut scenes: Vec<&Scene> = pack.scenes.values().collect();
    scenes.sort_by(|left, right| left.id.cmp(&right.id));
    let mut findings = Vec::new();
    for scene in scenes {
        let file = format!("scenes/{}.unmei", scene.id);
        let mut placed: BTreeMap<String, Position> = BTreeMap::new();
        for (index, line) in scene.lines.iter().enumerate() {
            match line {
                Line::Label(_)
                | Line::Jump(_)
                | Line::If { .. }
                | Line::Else { .. }
                | Line::Choice(_) => placed.clear(),
                Line::Hide(npc_id) => {
                    placed.remove(npc_id);
                }
                Line::HideAll => placed.clear(),
                Line::Sprite {
                    npc_id,
                    position: Some(position),
                    ..
                } => {
                    let sharing: Vec<&str> = placed
                        .iter()
                        .filter(|(other, at)| other.as_str() != npc_id && *at == position)
                        .map(|(other, _)| other.as_str())
                        .collect();
                    if !sharing.is_empty() {
                        let others = sharing
                            .iter()
                            .map(|other| format!("`{other}`"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        findings.push(Finding::warning_at_line(
                            &file,
                            scene.source_line(index),
                            rules::STAGE_POSITION_SHARED,
                            format!(
                                "sprite `{npc_id}` is placed at `{}` alongside {others} in one straight run of lines",
                                position.name()
                            ),
                        ));
                    }
                    placed.insert(npc_id.clone(), *position);
                }
                Line::Sprite { .. }
                | Line::Bg { .. }
                | Line::Play(_)
                | Line::Stop(_)
                | Line::Fx { .. } => {}
                Line::Set { .. } | Line::Say { .. } | Line::Decide { .. } => {}
            }
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::Manifest;
    use crate::parser::Parser;
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn pack(scene: &str) -> Pack {
        let parsed = Parser::new("main.unmei")
            .parse("main", scene)
            .expect("the test scene parses");
        Pack {
            manifest: Manifest {
                name: "test".into(),
                entry: "main".into(),
                language: "en-US".to_string(),
                tagline: None,
                title_backdrop: None,
                scenes: Vec::new(),
            },
            state: HashMap::new(),
            scenes: HashMap::from([("main".to_string(), parsed)]),
            npcs: HashMap::new(),
            root: PathBuf::from("."),
        }
    }

    #[test]
    fn two_placements_at_one_position_warn_only_within_a_straight_run() {
        let findings = position_findings(&pack(
            "sprite ace neutral at left\nsprite mira happy at left\nlabel other\nsprite ace neutral at left\njump other\nhide all\nsprite mira happy at left\n",
        ));
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_POSITION_SHARED);
        assert_eq!(findings[0].severity, crate::finding::Severity::Warning);
        assert_eq!(findings[0].path, crate::finding::Location::Line(2));
        assert!(findings[0].message.contains("ace"), "{findings:?}");
        assert!(findings[0].message.contains("left"), "{findings:?}");
    }

    #[test]
    fn a_pose_change_keeps_a_position() {
        let findings = position_findings(&pack(
            "sprite ace neutral at left\nsprite ace happy\nsprite mira happy at left\n",
        ));
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].path, crate::finding::Location::Line(3));
        assert!(findings[0].message.contains("mira"), "{findings:?}");
        assert!(findings[0].message.contains("ace"), "{findings:?}");
    }

    #[test]
    fn hiding_one_sprite_frees_its_position() {
        let findings = position_findings(&pack(
            "sprite ace neutral at left\nsprite ace happy\nhide ace\nsprite zed neutral at left\n",
        ));
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn if_else_and_choice_end_a_run_and_replacing_a_sprite_is_not_a_shared_position() {
        let findings = position_findings(&pack(
            "sprite ace neutral at center\nsprite ace happy at center\nif met_ace\nsprite mira happy at center\nelse\nsprite zed happy at center\nendif\nchoice\n  \"Go\" -> main\nend\nsprite mira happy at center\n",
        ));
        assert!(findings.is_empty(), "{findings:?}");
    }
}
