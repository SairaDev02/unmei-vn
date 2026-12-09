//! Rule 27: together, the three mood fixtures use every node kind, gradients, a
//! shadow and a glow, a shipped OFL font, alternative numbering, copy overrides,
//! a loop and a rotation (UI plugin spec §13, rule 27).
//!
//! Each mood is loaded through the same [`ui::load_from`] a pack's `ui/` folder
//! reaches, then walked as the renderer would: every surface, every node and
//! every state override. A property the union lacks fails with the set each mood
//! contributed, so the fix is one file rather than a search.

use std::collections::BTreeSet;
use std::path::PathBuf;

use unmei_engine::ui::{self, DirSource, Fill, Node, NodeKind, Numbering, PluginOutcome, Shadow};

/// The fixtures' folder, relative to the app crate.
const MOODS: [&str; 3] = ["mood-gothic", "mood-cottagecore", "mood-aero"];

fn mood_ui(mood: &str) -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/preview")
        .join(mood)
        .join("ui")
}

/// The loaded plugin, failing with the findings when a mood no longer passes
/// the format's own rules.
fn load(mood: &str) -> ui::UiPlugin {
    let source = DirSource::open(&mood_ui(mood))
        .unwrap_or_else(|findings| panic!("{mood}: the folder opens: {findings:?}"));
    match ui::load_from(&source) {
        PluginOutcome::Loaded(plugin) => plugin,
        other => panic!("{mood}: the plugin loads: {other:?}"),
    }
}

/// What one mood's trees and manifest contribute to rule 27.
#[derive(Default)]
struct Uses {
    kinds: BTreeSet<&'static str>,
    linear: bool,
    radial: bool,
    offset_shadow: bool,
    glow: bool,
    looped: bool,
    rotation: bool,
    ofl_font: bool,
    alternative_numbering: bool,
    copy: bool,
}

fn kind_name(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Box(_) => "box",
        NodeKind::Image(_) => "image",
        NodeKind::Glyph(_) => "glyph",
        NodeKind::Text(_) => "text",
        NodeKind::Slot(_) => "slot",
        NodeKind::List(_) => "list",
    }
}

impl Uses {
    fn fill(&mut self, fill: &Option<Fill>) {
        match fill {
            Some(Fill::Linear { .. }) => self.linear = true,
            Some(Fill::Radial { .. }) => self.radial = true,
            Some(Fill::Color(_)) | None => {}
        }
    }

    fn shadows(&mut self, shadows: &[Shadow]) {
        for shadow in shadows {
            if shadow.x == 0.0 && shadow.y == 0.0 {
                self.glow |= shadow.blur > 0.0;
            } else {
                self.offset_shadow = true;
            }
        }
    }

    fn node(&mut self, node: &Node) {
        self.kinds.insert(kind_name(&node.kind));
        let paint = &node.style.paint;
        self.fill(&paint.fill);
        self.shadows(&paint.shadows);
        self.rotation |= paint.transform.rotation_deg != 0.0;
        self.looped |= node.style.motion.is_some();
        for state in [
            &node.states.focused,
            &node.states.disabled,
            &node.states.lit,
            &node.states.current,
        ]
        .into_iter()
        .flatten()
        {
            self.fill(&state.fill);
            self.shadows(state.shadows.as_deref().unwrap_or_default());
            if let Some(transform) = state.transform {
                self.rotation |= transform.rotation_deg != 0.0;
            }
        }
        match &node.kind {
            NodeKind::Box(container) => {
                container.children.iter().for_each(|child| self.node(child))
            }
            NodeKind::Slot(slot) => slot.children.iter().for_each(|child| self.node(child)),
            NodeKind::List(list) => self.node(&list.item),
            NodeKind::Image(_) | NodeKind::Glyph(_) | NodeKind::Text(_) => {}
        }
    }
}

/// Walk one mood: its ten surfaces, its manifest's declarations.
fn uses(mood: &str) -> Uses {
    let plugin = load(mood);
    assert_eq!(
        plugin.surfaces.len(),
        ui::SURFACE_IDS.len(),
        "{mood} restyles every surface"
    );
    let mut uses = Uses::default();
    for tree in plugin.surfaces.values() {
        uses.node(tree);
    }
    uses.ofl_font = plugin
        .manifest
        .fonts
        .iter()
        .any(|font| font.license == "OFL-1.1");
    uses.alternative_numbering = plugin.manifest.numbering != Numbering::Arabic;
    uses.copy = !plugin.manifest.copy.is_empty();
    uses
}

/// Rule 27: the union of the three moods covers every property the rule names.
#[test]
fn the_three_moods_together_cover_rule_27() {
    let moods: Vec<(&str, Uses)> = MOODS.iter().map(|mood| (*mood, uses(mood))).collect();
    let kinds: BTreeSet<&'static str> = moods
        .iter()
        .flat_map(|(_, uses)| uses.kinds.iter().copied())
        .collect();
    let property = |check: fn(&Uses) -> bool| moods.iter().any(|(_, uses)| check(uses));

    assert_eq!(
        kinds,
        ["box", "glyph", "image", "list", "slot", "text"]
            .into_iter()
            .collect(),
        "every node kind is drawn by one of the moods"
    );
    assert!(
        property(|uses| uses.linear),
        "a linear gradient is drawn by one of the moods"
    );
    assert!(
        property(|uses| uses.radial),
        "a radial gradient is drawn by one of the moods"
    );
    assert!(
        property(|uses| uses.offset_shadow),
        "a shadow with an offset is drawn by one of the moods"
    );
    assert!(
        property(|uses| uses.glow),
        "a glow (a centred, blurred shadow) is drawn by one of the moods"
    );
    assert!(
        property(|uses| uses.ofl_font),
        "a shipped SIL OFL font is declared by one of the moods"
    );
    assert!(
        property(|uses| uses.alternative_numbering),
        "a choice numbering other than Arabic is declared by one of the moods"
    );
    assert!(
        property(|uses| uses.copy),
        "a copy override is declared by one of the moods"
    );
    assert!(
        property(|uses| uses.looped),
        "a loop is drawn by one of the moods"
    );
    assert!(
        property(|uses| uses.rotation),
        "a rotation is drawn by one of the moods"
    );
}
