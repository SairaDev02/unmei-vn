//! Script checks for `fx` cues (stage plugin spec §8, §13): whether the name
//! is an effect of the loaded stage plugin, whether the NPC argument count
//! matches the effect's kind, and whether a `sprite` effect targets a sprite on
//! stage within the straight run of lines that contains it.
//!
//! An unknown name is an error even when the pack has no stage plugin or its
//! plugin failed, so every `fx` a pack cannot run is reported by `--check`. The
//! run of lines for the on-stage warning ends at a label, jump, `if`, `else` or
//! `choice`, exactly as the shared-position warning's does.

use std::collections::BTreeSet;

use crate::content::{Line, Pack, Scene};
use crate::finding::{rules, Finding};

use super::description::Stage;
use super::effects::EffectKind;

/// The `stage.fx.unknown` and `stage.fx.target` findings of every scene in the
/// pack, ordered by file and line. `stage` is the loaded plugin's description,
/// or `None` when the pack has none or its plugin failed: then every `fx` names
/// an effect the stage does not have.
pub fn fx_findings(pack: &Pack, stage: Option<&Stage>) -> Vec<Finding> {
    let mut scenes: Vec<&Scene> = pack.scenes.values().collect();
    scenes.sort_by(|left, right| left.id.cmp(&right.id));
    let mut findings = Vec::new();
    for scene in scenes {
        let file = format!("scenes/{}.unmei", scene.id);
        let mut on_stage: BTreeSet<String> = BTreeSet::new();
        for (index, line) in scene.lines.iter().enumerate() {
            let source = scene.source_line(index);
            match line {
                Line::Label(_)
                | Line::Jump(_)
                | Line::If { .. }
                | Line::Else { .. }
                | Line::Choice(_) => on_stage.clear(),
                Line::Sprite { npc_id, .. } => {
                    on_stage.insert(npc_id.clone());
                }
                Line::Hide(npc_id) => {
                    on_stage.remove(npc_id);
                }
                Line::HideAll => on_stage.clear(),
                Line::Fx { name, args } => {
                    let Some(effect) = stage.and_then(|stage| stage.effects.get(name)) else {
                        findings.push(Finding::at_line(
                            &file,
                            source,
                            rules::STAGE_FX_UNKNOWN,
                            format!("`fx` names `{name}`, which is no effect of the stage"),
                        ));
                        continue;
                    };
                    match &effect.kind {
                        EffectKind::Stage
                        | EffectKind::AmbientOn { .. }
                        | EffectKind::AmbientOff { .. }
                        | EffectKind::LookOn { .. }
                        | EffectKind::LookOff => {
                            if !args.is_empty() {
                                findings.push(Finding::at_line(
                                    &file,
                                    source,
                                    rules::STAGE_FX_TARGET,
                                    format!(
                                        "`fx {name}` is a `{}` effect and takes no NPC id; found {}",
                                        effect.kind.name(),
                                        list(args)
                                    ),
                                ));
                            }
                        }
                        EffectKind::Sprite => match args.as_slice() {
                            [npc_id] => {
                                if !on_stage.contains(npc_id) {
                                    findings.push(Finding::warning_at_line(
                                        &file,
                                        source,
                                        rules::STAGE_FX_TARGET,
                                        format!(
                                            "`fx {name}` targets `{npc_id}`, which is not on stage in this straight run of lines"
                                        ),
                                    ));
                                }
                            }
                            [] => findings.push(Finding::at_line(
                                &file,
                                source,
                                rules::STAGE_FX_TARGET,
                                format!("`fx {name}` is a `sprite` effect and needs an NPC id"),
                            )),
                            _ => findings.push(Finding::at_line(
                                &file,
                                source,
                                rules::STAGE_FX_TARGET,
                                format!(
                                    "`fx {name}` is a `sprite` effect and takes one NPC id; found {}",
                                    list(args)
                                ),
                            )),
                        },
                    }
                }
                Line::Bg { .. }
                | Line::Play(_)
                | Line::Stop(_)
                | Line::Set { .. }
                | Line::Say { .. }
                | Line::Decide { .. } => {}
            }
        }
    }
    findings
}

fn list(args: &[String]) -> String {
    args.iter()
        .map(|arg| format!("`{arg}`"))
        .collect::<Vec<_>>()
        .join(", ")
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
    fn every_fx_is_unknown_without_a_stage_plugin() {
        let findings = fx_findings(&pack("fx shake\nfx shake ace\n"), None);
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert!(findings
            .iter()
            .all(|finding| finding.rule == rules::STAGE_FX_UNKNOWN));
        assert_eq!(findings[0].path, crate::finding::Location::Line(1));
        assert_eq!(findings[1].path, crate::finding::Location::Line(2));
    }
}
