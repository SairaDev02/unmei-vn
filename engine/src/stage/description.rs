//! The stage description: where the stage puts its background and sprites
//! (stage plugin spec §1, §2), and the backgrounds map's fit, image override
//! and treatment (spec §5, §6).
//!
//! The play surface draws every background and sprite from one [`Stage`]: the
//! background's frame and, for each sprite, the [`Placement`] its position or
//! the `auto` arrangement gives it, and the sprite tracks the stage plays. The
//! reference stage is that description's built-in value and reproduces the stage
//! the player drew before the plugin existed: a stretched 1280×720 background,
//! sprites 240 px apart in NPC-id order at y = −120, and no tracks.

use crate::motion::{Easing, Keyframe};

use super::ambients::Ambients;
use super::looks::Looks;
use super::loops::Loop;

/// One keyframed sprite track (stage plugin spec §7): its duration, easing and
/// evenly spaced keyframes. Omitted keyframe properties are neutral.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub duration_ms: u32,
    pub easing: Easing,
    pub keyframes: Vec<Keyframe>,
}

impl Track {
    /// Whether the first keyframe is neutral.
    pub fn starts_at_rest(&self) -> bool {
        self.keyframes.first().is_some_and(|frame| frame.is_rest())
    }

    /// Whether the last keyframe is neutral.
    pub fn ends_at_rest(&self) -> bool {
        self.keyframes.last().is_some_and(|frame| frame.is_rest())
    }
}

/// The `move` track: a duration and easing over which a placed sprite slides to
/// its new placement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveTrack {
    pub duration_ms: u32,
    pub easing: Easing,
}

/// A stage plugin's optional sprite tracks. `move_track` is the format's
/// `move` track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracks {
    pub appear: Option<Track>,
    pub hide: Option<Track>,
    pub move_track: Option<MoveTrack>,
}

/// One `transitions` entry (stage plugin spec §8): the track the old background
/// leaves with and the track the new background enters with.
#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub from: Track,
    pub to: Track,
}

/// The parsed `transitions` map and the optional `default_transition` naming
/// one of its entries (stage plugin spec §8). An id the map does not name cuts,
/// as the reference stage does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transitions {
    entries: BTreeMap<String, Transition>,
    default: Option<String>,
}

impl Transitions {
    /// The map with no entries and no default.
    pub const fn empty() -> Transitions {
        Transitions {
            entries: BTreeMap::new(),
            default: None,
        }
    }

    /// The transition `name` defines, when the map names it.
    pub fn get(&self, name: &str) -> Option<&Transition> {
        self.entries.get(name)
    }

    /// Whether the map defines `name`.
    pub fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// The `default_transition`'s name, when the plugin names one.
    pub fn default_name(&self) -> Option<&str> {
        self.default.as_deref()
    }

    /// The `default_transition`'s entry, when the plugin names one the map
    /// defines.
    pub fn default_entry(&self) -> Option<&Transition> {
        self.default.as_deref().and_then(|name| self.get(name))
    }

    /// The entries, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Transition)> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn insert(&mut self, name: String, transition: Transition) {
        self.entries.insert(name, transition);
    }

    pub(super) fn set_default(&mut self, name: String) {
        self.default = Some(name);
    }
}

impl Tracks {
    /// The reference stage's tracks: none, so every change stays instant.
    pub const NONE: Tracks = Tracks {
        appear: None,
        hide: None,
        move_track: None,
    };

    /// Whether the plugin defines no sprite track.
    pub fn is_empty(&self) -> bool {
        self.appear.is_none() && self.hide.is_none() && self.move_track.is_none()
    }
}

use std::collections::BTreeMap;

use super::effects::Effects;
use super::focus::Focus;

/// The width of the 1280×720 stage, in pixels.
pub const STAGE_WIDTH: f32 = 1280.0;

/// The height of the 1280×720 stage, in pixels.
pub const STAGE_HEIGHT: f32 = 720.0;

/// The z a sprite's layer 0 draws at, in front of the background's z = 0.
pub const SPRITE_Z_BASE: f32 = 1.0;

/// One of the five positions the stage places, the fixed list of spec §2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Position {
    FarLeft,
    Left,
    Center,
    Right,
    FarRight,
}

impl Position {
    /// Every position, in the spec's order.
    pub const ALL: [Position; 5] = [
        Position::FarLeft,
        Position::Left,
        Position::Center,
        Position::Right,
        Position::FarRight,
    ];

    /// The authored name of each position, in [`Position::ALL`]'s order.
    pub const NAMES: [&'static str; 5] = ["far_left", "left", "center", "right", "far_right"];

    /// The position `authored` names, or `None` when it is not one of the five.
    pub fn parse(authored: &str) -> Option<Position> {
        Position::ALL
            .iter()
            .position(|position| position.name() == authored)
            .map(|index| Position::ALL[index])
    }

    /// The position's authored name.
    pub fn name(self) -> &'static str {
        Position::NAMES[self.index()]
    }

    /// The position's index in [`Position::ALL`].
    pub fn index(self) -> usize {
        match self {
            Position::FarLeft => 0,
            Position::Left => 1,
            Position::Center => 2,
            Position::Right => 3,
            Position::FarRight => 4,
        }
    }
}

/// Where one sprite stands: its x centre and y baseline in stage pixels, its
/// scale, its layer and whether its art is mirrored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// The x centre, in pixels from the stage's centre, positive rightwards.
    pub x: f32,
    /// The y baseline, in pixels from the stage's centre, positive upwards.
    pub y: f32,
    /// The scale applied to the sprite's image.
    pub scale: f32,
    /// The layer: a higher layer draws in front, and equal layers draw in
    /// NPC-id order.
    pub layer: i32,
    /// Whether the sprite is mirrored left to right.
    pub flip: bool,
}

impl Placement {
    /// The z this placement draws at: the background is z = 0 and layer 0 sits
    /// at [`SPRITE_Z_BASE`], so a higher layer draws in front.
    pub fn z(self) -> f32 {
        SPRITE_Z_BASE + self.layer as f32
    }
}

/// A per-NPC translation, in stage pixels, added to every named position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Offset {
    /// Pixels from the stage's centre, positive rightwards.
    pub x: f32,
    /// Pixels from the stage's centre, positive upwards.
    pub y: f32,
}

/// One entry of the stage's `npcs` map: an `offset` added at every named
/// position, whether the NPC mirrors where its position asks and the optional
/// idle loop its sprite repeats while it is on stage (§9). The offset applies
/// to the five named positions only; unplaced sprites take the `auto`
/// arrangement unchanged and never flip.
#[derive(Clone, Debug, PartialEq)]
pub struct NpcEntry {
    /// The translation added at every named position.
    pub offset: Offset,
    /// `false` opts the NPC out of a position's mirroring.
    pub flip: bool,
    /// The loop the sprite repeats on real time while it is on stage.
    pub idle: Option<Loop>,
}

impl NpcEntry {
    /// The entry an NPC the map does not name takes: no offset, mirrors where
    /// the position asks and no idle loop.
    pub const DEFAULT: NpcEntry = NpcEntry {
        offset: Offset { x: 0.0, y: 0.0 },
        flip: true,
        idle: None,
    };
}

impl Default for NpcEntry {
    fn default() -> Self {
        NpcEntry::DEFAULT
    }
}

/// The place of each of the five positions, always all five.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Positions([Placement; 5]);

impl Positions {
    /// The reference stage's positions: x = −480, −240, 0, 240 and 480, all at
    /// y = −120, scale 1, layer 0, with no flip (spec §2).
    pub const fn reference() -> Positions {
        Positions([
            Placement {
                x: -480.0,
                y: -120.0,
                scale: 1.0,
                layer: 0,
                flip: false,
            },
            Placement {
                x: -240.0,
                y: -120.0,
                scale: 1.0,
                layer: 0,
                flip: false,
            },
            Placement {
                x: 0.0,
                y: -120.0,
                scale: 1.0,
                layer: 0,
                flip: false,
            },
            Placement {
                x: 240.0,
                y: -120.0,
                scale: 1.0,
                layer: 0,
                flip: false,
            },
            Placement {
                x: 480.0,
                y: -120.0,
                scale: 1.0,
                layer: 0,
                flip: false,
            },
        ])
    }

    /// The five positions, in [`Position::ALL`]'s order.
    pub const fn new(placements: [Placement; 5]) -> Positions {
        Positions(placements)
    }

    /// The placement of one position.
    pub fn of(&self, at: Position) -> Placement {
        self.0[at.index()]
    }
}

/// The arrangement unplaced sprites take, in NPC-id order among themselves and
/// centred on x = 0 (spec §2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoArrangement {
    /// The distance between two neighbouring sprites, in pixels.
    pub spacing: f32,
    /// The y baseline every unplaced sprite stands at.
    pub y: f32,
    /// The scale every unplaced sprite draws at.
    pub scale: f32,
    /// The layer every unplaced sprite draws on.
    pub layer: i32,
}

impl AutoArrangement {
    /// The placement of the unplaced sprite at `index` of `count` sprites in
    /// NPC-id order. Unplaced sprites never flip.
    pub fn arrange(&self, index: usize, count: usize) -> Placement {
        let x = (index as f32 - (count.saturating_sub(1)) as f32 / 2.0) * self.spacing;
        Placement {
            x,
            y: self.y,
            scale: self.scale,
            layer: self.layer,
            flip: false,
        }
    }
}

/// The frame the stage draws the background in, in stage pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackgroundFrame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl BackgroundFrame {
    /// The frame the reference stage stretches a background across: the whole
    /// 1280×720 stage, centred on the origin.
    pub const STAGE: BackgroundFrame = BackgroundFrame {
        x: 0.0,
        y: 0.0,
        width: STAGE_WIDTH,
        height: STAGE_HEIGHT,
    };

    /// The z the background draws at, behind every sprite layer.
    pub fn z(self) -> f32 {
        0.0
    }
}

/// An sRGB colour with alpha, each channel from 0 to 1, as the UI plugin's
/// colour literals spell one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    /// The neutral tint: white, which multiplies an image by one.
    pub const WHITE: Color = Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
}

impl Default for Color {
    fn default() -> Color {
        Color::WHITE
    }
}

/// The treatment a stage image draws with through the stage shader (spec §6):
/// its tint, brightness and saturation, and the vignette strength a background
/// or a look may add. Neutral values draw an image unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Treatment {
    /// The colour multiplied into the image; white is neutral.
    pub tint: Color,
    /// The multiplier on every channel; 1 is neutral.
    pub brightness: f32,
    /// The saturation factor; 1 is neutral and 0 is greyscale.
    pub saturation: f32,
    /// The vignette strength from 0 to 1; 0 is none.
    pub vignette: f32,
}

impl Treatment {
    /// The treatment that draws every stage image as a plain sprite.
    pub const NEUTRAL: Treatment = Treatment {
        tint: Color::WHITE,
        brightness: 1.0,
        saturation: 1.0,
        vignette: 0.0,
    };

    /// This treatment with `other` applied on top of it: the tints,
    /// brightnesses and saturations multiply, and the vignette strengths
    /// screen together (`1 - (1 - a)(1 - b)`), so a sum of strengths stays
    /// within 0..1 and either one alone is unchanged.
    pub fn combine(self, other: Treatment) -> Treatment {
        Treatment {
            tint: Color {
                r: self.tint.r * other.tint.r,
                g: self.tint.g * other.tint.g,
                b: self.tint.b * other.tint.b,
                a: self.tint.a * other.tint.a,
            },
            brightness: self.brightness * other.brightness,
            saturation: self.saturation * other.saturation,
            vignette: (1.0 - (1.0 - self.vignette) * (1.0 - other.vignette)).clamp(0.0, 1.0),
        }
    }
}

impl Default for Treatment {
    fn default() -> Treatment {
        Treatment::NEUTRAL
    }
}

/// How a background image fits the 1280×720 stage (spec §5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    /// Preserve the aspect, fill the stage and crop the overflow.
    Cover,
    /// Preserve the aspect and fit inside the stage, letterboxing on the
    /// stage's clear colour.
    Contain,
    /// Fill the 1280×720 stage exactly, today's behaviour.
    #[default]
    Stretch,
}

impl Fit {
    /// Each fit with the spelling a stage file authors.
    const ALL: [(Fit, &'static str); 3] = [
        (Fit::Cover, "cover"),
        (Fit::Contain, "contain"),
        (Fit::Stretch, "stretch"),
    ];

    /// The three authored spellings, in the order a message names them.
    pub const NAMES: [&'static str; 3] = [Fit::ALL[0].1, Fit::ALL[1].1, Fit::ALL[2].1];

    /// The fit `authored` names, or `None` when it is not one of the three.
    pub fn parse(authored: &str) -> Option<Fit> {
        Fit::ALL
            .iter()
            .find(|(_, name)| *name == authored)
            .map(|(fit, _)| *fit)
    }
}

impl<'de> serde::Deserialize<'de> for Fit {
    fn deserialize<D>(deserializer: D) -> Result<Fit, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let authored: String = serde::Deserialize::deserialize(deserializer)?;
        Fit::parse(&authored).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "`{authored}` is not one of `{}`",
                Fit::NAMES.join("`, `")
            ))
        })
    }
}

/// One `backgrounds` entry: its fit, an optional PNG inside `stage/` drawn
/// instead of the pack's own background, its treatment and the ambient loops
/// that run while it shows (spec §5, §9).
#[derive(Clone, Debug, PartialEq)]
pub struct BackgroundStyle {
    pub fit: Fit,
    /// A path inside `stage/` replacing `assets/backgrounds/<id>.png`.
    pub image: Option<String>,
    pub treatment: Treatment,
    /// The names of the ambient loops that run while this background shows.
    pub ambient: Vec<String>,
}

impl Default for BackgroundStyle {
    fn default() -> BackgroundStyle {
        BackgroundStyle {
            fit: Fit::Stretch,
            image: None,
            treatment: Treatment::NEUTRAL,
            ambient: Vec::new(),
        }
    }
}

/// The parsed `backgrounds` map, keyed by background id. An id the map does not
/// name draws the default style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Backgrounds {
    entries: BTreeMap<String, BackgroundStyle>,
}

impl Backgrounds {
    /// The map with no entries.
    pub const fn empty() -> Backgrounds {
        Backgrounds {
            entries: BTreeMap::new(),
        }
    }

    /// The style `id` draws with, defaulting to stretch and neutral.
    pub fn style(&self, id: &str) -> BackgroundStyle {
        self.entries.get(id).cloned().unwrap_or_default()
    }

    /// One entry, when the map names it.
    pub fn get(&self, id: &str) -> Option<&BackgroundStyle> {
        self.entries.get(id)
    }

    /// The entries, in id order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &BackgroundStyle)> {
        self.entries.iter()
    }

    /// The ids, in order, which the preview writes one frame per.
    pub fn ids(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn insert(&mut self, id: String, style: BackgroundStyle) {
        self.entries.insert(id, style);
    }
}

/// One stage description: the value the play surface draws every background
/// and sprite from.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// The frame the background is drawn in.
    pub background: BackgroundFrame,
    /// The place of each of the five named positions.
    pub positions: Positions,
    /// The arrangement unplaced sprites take.
    pub auto: AutoArrangement,
    /// Per-NPC offsets and mirroring opt-outs, keyed by NPC id.
    pub npcs: BTreeMap<String, NpcEntry>,
    /// The per-background fit, image override and treatment.
    pub backgrounds: Backgrounds,
    /// The sprite tracks the stage plays.
    pub tracks: Tracks,
    /// The background transitions the stage's `transitions` map defines and its
    /// optional `default_transition`.
    pub transitions: Transitions,
    /// The brightness and saturation the sprites that are not speaking draw
    /// with while a matched say-line is shown (spec §6); `None` leaves every
    /// sprite unfocused, as the reference stage does.
    pub focus: Option<Focus>,
    /// The named one-shot tracks a script's `fx` cues run (spec §8).
    pub effects: Effects,
    /// The named stage-wide treatments an `fx` switches on (spec §6).
    pub looks: Looks,
    /// The named overlay loops a background or an `fx` runs (spec §9).
    pub ambients: Ambients,
}

impl Stage {
    /// The reference stage: the stage with no plugin and the fallback when a
    /// plugin fails (spec §1, §2). Its `auto` arrangement of spacing 240, y
    /// −120, scale 1 and layer 0 is the layout the player drew before the
    /// plugin existed; it defines no tracks, so everything stays instant.
    pub const fn reference() -> Stage {
        Stage {
            background: BackgroundFrame::STAGE,
            positions: Positions::reference(),
            auto: AutoArrangement {
                spacing: 240.0,
                y: -120.0,
                scale: 1.0,
                layer: 0,
            },
            npcs: BTreeMap::new(),
            backgrounds: Backgrounds::empty(),
            tracks: Tracks::NONE,
            transitions: Transitions::empty(),
            focus: None,
            effects: Effects::empty(),
            looks: Looks::empty(),
            ambients: Ambients::empty(),
        }
    }

    /// The entry for `npc_id`, or the defaults (no offset, mirrors where the
    /// position asks, no idle loop) when the plugin names no entry for it.
    pub fn npc(&self, npc_id: &str) -> &NpcEntry {
        self.npcs.get(npc_id).unwrap_or(&NpcEntry::DEFAULT)
    }

    /// The idle loop `npc_id`'s sprite repeats while it is on stage, when the
    /// plugin gives the NPC one (spec §9).
    pub fn idle(&self, npc_id: &str) -> Option<&Loop> {
        self.npc(npc_id).idle.as_ref()
    }

    /// The placement of one named position, before any NPC entry.
    pub fn placement(&self, at: Position) -> Placement {
        self.positions.of(at)
    }

    /// The final placement of `npc_id` at the named position `at`: the
    /// position's placement with the NPC's offset added and its `flip: false`
    /// opting out of mirroring.
    pub fn placed(&self, npc_id: &str, at: Position) -> Placement {
        let base = self.positions.of(at);
        let entry = self.npc(npc_id);
        Placement {
            x: base.x + entry.offset.x,
            y: base.y + entry.offset.y,
            flip: base.flip && entry.flip,
            ..base
        }
    }

    /// The placement of the unplaced sprite at `index` of `count` sprites in
    /// NPC-id order. Unplaced sprites never flip, and an NPC entry's offset
    /// applies only to the five named positions.
    pub fn arranged(&self, index: usize, count: usize) -> Placement {
        self.auto.arrange(index, count)
    }

    /// The transition a `bg` line plays: the entry `requested` names, or the
    /// `default_transition` when the line names none (spec §8). An unknown name
    /// cuts, as the reference stage does.
    pub fn transition(&self, requested: Option<&str>) -> Option<&Transition> {
        match requested {
            Some(name) => self.transitions.get(name),
            None => self.transitions.default_entry(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec §2's numbers for the reference stage: the five positions, the
    /// background frame and the `auto` arrangement are today's layout.
    #[test]
    fn the_reference_stage_places_todays_layout() {
        let stage = Stage::reference();
        let expected = [
            (Position::FarLeft, -480.0),
            (Position::Left, -240.0),
            (Position::Center, 0.0),
            (Position::Right, 240.0),
            (Position::FarRight, 480.0),
        ];
        for (position, x) in expected {
            let placement = stage.placement(position);
            assert_eq!(placement.x, x, "{position:?} x");
            assert_eq!(placement.y, -120.0, "{position:?} y");
            assert_eq!(placement.scale, 1.0, "{position:?} scale");
            assert_eq!(placement.layer, 0, "{position:?} layer");
            assert!(!placement.flip, "{position:?} does not mirror");
            assert_eq!(placement.z(), 1.0, "{position:?} draws at today's z");
        }
        assert_eq!(stage.auto.spacing, 240.0);
        assert_eq!(stage.auto.y, -120.0);
        assert_eq!(stage.auto.scale, 1.0);
        assert_eq!(stage.auto.layer, 0);
        assert_eq!(
            stage.background,
            BackgroundFrame {
                x: 0.0,
                y: 0.0,
                width: 1280.0,
                height: 720.0,
            }
        );
        assert_eq!(stage.background.z(), 0.0);
        assert!(
            stage.npcs.is_empty(),
            "the reference stage has no npcs entries"
        );
    }

    /// Spec §2: an NPC's offset is added at every named position, while a
    /// position's `flip` mirrors the sprite unless the NPC's entry opts out.
    #[test]
    fn an_npc_offset_is_added_at_every_position_and_flip_false_opts_out() {
        let mut placements = [Placement {
            x: 0.0,
            y: -120.0,
            scale: 1.0,
            layer: 0,
            flip: true,
        }; 5];
        for (index, placement) in placements.iter_mut().enumerate() {
            placement.x = index as f32 * 240.0;
        }
        let stage = Stage {
            positions: Positions::new(placements),
            npcs: BTreeMap::from([(
                "ace".to_string(),
                NpcEntry {
                    offset: Offset { x: 12.0, y: -8.0 },
                    flip: false,
                    idle: None,
                },
            )]),
            ..Stage::reference()
        };
        for position in Position::ALL {
            let base = stage.placement(position);
            let ace = stage.placed("ace", position);
            assert_eq!(ace.x, base.x + 12.0, "{position:?} x");
            assert_eq!(ace.y, base.y - 8.0, "{position:?} y");
            assert_eq!((ace.scale, ace.layer), (base.scale, base.layer));
            assert!(!ace.flip, "ace opts out at {position:?}");
            let mira = stage.placed("mira", position);
            assert_eq!((mira.x, mira.y), (base.x, base.y));
            assert!(mira.flip, "an NPC with no entry mirrors at {position:?}");
        }
        let unplaced = stage.arranged(0, 1);
        assert!(!unplaced.flip, "unplaced sprites never flip");
        assert_eq!(unplaced.x, 0.0, "auto ignores an NPC offset");
        assert_eq!(unplaced.y, -120.0);
    }

    /// Unplaced sprites are centred on x = 0 in NPC-id order: one at the
    /// centre, two either side of it, three at −240, 0 and 240.
    #[test]
    fn unplaced_sprites_are_spaced_and_centred() {
        let stage = Stage::reference();
        assert_eq!(stage.arranged(0, 1).x, 0.0);
        assert_eq!(stage.arranged(0, 2).x, -120.0);
        assert_eq!(stage.arranged(1, 2).x, 120.0);
        assert_eq!(stage.arranged(0, 3).x, -240.0);
        assert_eq!(stage.arranged(1, 3).x, 0.0);
        assert_eq!(stage.arranged(2, 3).x, 240.0);
        let first = stage.arranged(0, 3);
        assert_eq!((first.y, first.scale, first.layer), (-120.0, 1.0, 0));
        assert_eq!(first.z(), 1.0);
        assert!(!first.flip);
    }

    /// The five names are the spec's fixed list, and an unknown name is none.
    #[test]
    fn the_five_position_names_parse() {
        for (position, name) in Position::ALL.iter().zip(Position::NAMES) {
            assert_eq!(position.name(), name);
            assert_eq!(Position::parse(name), Some(*position));
        }
        assert_eq!(Position::parse("middle"), None);
        assert_eq!(Position::parse("far-left"), None);
    }

    /// A higher layer draws in front of a lower one, and both in front of the
    /// background.
    #[test]
    fn a_higher_layer_draws_in_front() {
        let low = Placement {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            layer: 0,
            flip: false,
        };
        let high = Placement { layer: 1, ..low };
        assert!(high.z() > low.z());
        assert!(low.z() > BackgroundFrame::STAGE.z());
    }
}
