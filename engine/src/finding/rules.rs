//! The finding rule ids, one per failure the engine or the player can report
//! (`docs/keiko-spec.md` §10, `docs/ui-plugin-spec.md` §13, and
//! `docs/ui-sounds-speaker-style-spec.md` §11 for the sound ids).

pub const CASE_VERSION: &str = "keiko.case.version";
pub const CASE_SYNTAX: &str = "keiko.case.syntax";
pub const CASE_HEADER_ORDER: &str = "keiko.case.header-order";
pub const CASE_REFERENCE: &str = "keiko.case.reference";
pub const STEP_NO_TARGET: &str = "keiko.step.no-target";
pub const STEP_DISABLED: &str = "keiko.step.disabled";
pub const EXPECT: &str = "keiko.expect";
pub const PANIC: &str = "keiko.panic";
pub const NOTICE: &str = "keiko.notice";
pub const DEFENSIVE: &str = "keiko.defensive";
pub const STUCK: &str = "keiko.stuck";
pub const UNSETTLED: &str = "keiko.unsettled";
pub const FOCUS_HIDDEN: &str = "keiko.focus.hidden";
pub const UNWIND: &str = "keiko.unwind";
pub const RENDER_UNAVAILABLE: &str = "keiko.render.unavailable";
pub const RENDER_WRITE: &str = "keiko.render.write";

pub const PACK_FILE_READ: &str = "pack.file.read";
pub const PACK_FILE_RON: &str = "pack.file.ron";
pub const PACK_MANIFEST: &str = "pack.manifest";
pub const PACK_MANIFEST_UNLISTED: &str = "pack.manifest.unlisted";
pub const PACK_MANIFEST_TAGLINE_LENGTH: &str = "pack.manifest.tagline-length";
pub const PACK_SCENE_SYNTAX: &str = "pack.scene.syntax";
pub const PACK_SCENE_TARGET: &str = "pack.scene.target";
pub const PACK_SCENE_CYCLE: &str = "pack.scene.cycle";
pub const PACK_STATE: &str = "pack.state";
pub const PACK_NPC: &str = "pack.npc";
pub const PACK_DECISION: &str = "pack.decision";
pub const PACK_DECISION_NO_NONE: &str = "pack.decision.no-none";
pub const PACK_ASSET_MISSING: &str = "pack.asset.missing";
pub const PACK_ASSET_DECODE: &str = "pack.asset.decode";

pub const FLOW_UNREACHABLE_SCENE: &str = "flow.unreachable-scene";
pub const FLOW_UNREACHABLE_LABEL: &str = "flow.unreachable-label";
pub const FLOW_NO_EXIT: &str = "flow.no-exit";

pub const PREVIEW_STATE_UNREACHABLE: &str = "preview.state.unreachable";

pub const AUTHOR_FILE_READ: &str = "author.file.read";
pub const AUTHOR_PARSE: &str = "author.parse";
pub const AUTHOR_VERSION: &str = "author.version";
pub const AUTHOR_PATH_ESCAPE: &str = "author.path.escape";
pub const AUTHOR_CAP: &str = "author.cap";
pub const AUTHOR_RULE_INVALID: &str = "author.rule.invalid";
pub const AUTHOR_VOICE_UNMATCHED: &str = "author.voice.unmatched";
pub const AUTHOR_LINT_LENGTH: &str = "author.lint.length";
pub const AUTHOR_LINT_BANNED: &str = "author.lint.banned";
pub const AUTHOR_LINT_SPEAKER: &str = "author.lint.speaker";
pub const AUTHOR_LINT_PUNCTUATION: &str = "author.lint.punctuation";
pub const AUTHOR_LINT_PATTERN: &str = "author.lint.pattern";

pub const UI_FILE_READ: &str = "ui.file.read";
pub const UI_PARSE: &str = "ui.parse";
pub const UI_VERSION: &str = "ui.version";
pub const UI_PATH_ESCAPE: &str = "ui.path.escape";
pub const UI_CAP: &str = "ui.cap";
pub const UI_TOKEN_UNKNOWN: &str = "ui.token.unknown";
pub const UI_TOKEN_CYCLE: &str = "ui.token.cycle";
pub const UI_SURFACE_UNKNOWN: &str = "ui.surface.unknown";
pub const UI_SLOT_UNKNOWN: &str = "ui.slot.unknown";
pub const UI_SLOT_MISSING: &str = "ui.slot.missing";
pub const UI_SLOT_DUPLICATE: &str = "ui.slot.duplicate";
pub const UI_COPY_UNKNOWN: &str = "ui.copy.unknown";
pub const UI_COPY_PLACEHOLDER: &str = "ui.copy.placeholder";
pub const UI_FONT_LICENSE: &str = "ui.font.license";
pub const UI_FONT_UNKNOWN: &str = "ui.font.unknown";
pub const UI_MOTION_FORBIDDEN: &str = "ui.motion.forbidden";
pub const UI_MOTION_FLASH: &str = "ui.motion.flash";
pub const UI_LAYOUT_OUTSIDE: &str = "ui.layout.outside";
pub const UI_LAYOUT_EMPTY: &str = "ui.layout.empty";
pub const UI_LAYOUT_HIDDEN: &str = "ui.layout.hidden";
pub const UI_LAYOUT_COVERED: &str = "ui.layout.covered";
pub const UI_CONTRAST: &str = "ui.contrast";
pub const UI_CONTRAST_UNKNOWN: &str = "ui.contrast.unknown";
pub const UI_TEXT_UNSTYLED: &str = "ui.text.unstyled";
pub const UI_TEXT_SIZE: &str = "ui.text.size";
pub const UI_IMAGE_FORMAT: &str = "ui.image.format";
pub const UI_SOUND_UNKNOWN: &str = "ui.sound.unknown";
pub const UI_SOUND_FORMAT: &str = "ui.sound.format";
pub const UI_SPEAKER_INVALID: &str = "ui.speaker.invalid";
pub const UI_SPEAKER_UNMATCHED: &str = "ui.speaker.unmatched";
pub const UI_SPEAKER_NO_TAB: &str = "ui.speaker.no_tab";

pub const STAGE_FILE_READ: &str = "stage.file.read";
pub const STAGE_PARSE: &str = "stage.parse";
pub const STAGE_VERSION: &str = "stage.version";
pub const STAGE_PATH_ESCAPE: &str = "stage.path.escape";
pub const STAGE_CAP: &str = "stage.cap";
pub const STAGE_IMAGE_FORMAT: &str = "stage.image.format";
pub const STAGE_NPC_UNKNOWN: &str = "stage.npc.unknown";
pub const STAGE_BACKGROUND_UNKNOWN: &str = "stage.background.unknown";
pub const STAGE_POSITION_SHARED: &str = "stage.position.shared";
pub const STAGE_MOTION_REST: &str = "stage.motion.rest";
pub const STAGE_MOTION_FLASH: &str = "stage.motion.flash";
pub const STAGE_TRANSITION_UNKNOWN: &str = "stage.transition.unknown";
pub const STAGE_FX_UNKNOWN: &str = "stage.fx.unknown";
pub const STAGE_FX_TARGET: &str = "stage.fx.target";

pub const LANG_FILE_READ: &str = "lang.file.read";
pub const LANG_PARSE: &str = "lang.parse";
pub const LANG_VERSION: &str = "lang.version";
pub const LANG_PATH_ESCAPE: &str = "lang.path.escape";
pub const LANG_CAP: &str = "lang.cap";
pub const LANG_TAG_INVALID: &str = "lang.tag.invalid";
pub const LANG_TAG_DUPLICATE_SOURCE: &str = "lang.tag.duplicate-source";
pub const LANG_COPY_UNKNOWN: &str = "lang.copy.unknown";
pub const LANG_PLACEHOLDER: &str = "lang.placeholder";
pub const LANG_PARTIAL: &str = "lang.partial";
pub const LANG_STALE: &str = "lang.stale";

/// The finding rule a failure row the pack causes is filed under.
pub fn log_row(row: u32) -> String {
    format!("keiko.log.row-{row}")
}
