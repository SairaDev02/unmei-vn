//! The generation core (author-cli contract §3/§5/§6) and drafting core
//! (drafting contract §4/§5/§7): one shared three-attempt policy with two
//! command-specific prompts and complete attempts. The public surface is
//! re-exported here, so callers keep naming it from `unmei::gen`.
//!
//! Retained provider diagnostics are categorical
//! ([ADR 0014](../../../docs/adr/0014-cli-diagnostics-and-terminal-credential-safety.md)).

mod draft;
mod draft_prompt;
mod npc;
mod npc_prompt;
mod translate;
mod translate_prompt;

pub use crate::retry::{RetryOutcome, RETRY_LIMIT};
pub use draft::{
    draft_once, draft_with_session, validate_edited_scene, DraftError, DraftInput, DraftOutcome,
    DraftSession,
};
pub use draft_prompt::{assemble_draft_prompt, draft_structured_schema, DraftPromptData};
pub use npc::{
    generate_with_session, AttemptOutcome, GenerateInput, GenerationError, GenerationSession,
    NpcIdentity,
};
pub use npc_prompt::{assemble_prompt, PromptContext, PromptData, SampleConfig};
pub use translate::{
    translate_with_session, TranslateError, TranslateInput, TranslateOutcome, TranslatePromptData,
    TranslateSession,
};

/// The profile's style guide and speaker voices as both drafting prompts state
/// them (authoring-profile spec §2): one rendering, so the commands cannot
/// drift.
fn push_profile_prose(
    user: &mut String,
    style_guide: Option<&unmei_engine::author::StyleGuide>,
    voices: &std::collections::BTreeMap<String, unmei_engine::author::Voice>,
    voices_intro: &str,
) {
    if let Some(style_guide) = style_guide {
        user.push_str(
            "Style guide (the author's prose rules for this pack; follow them in every line):\n",
        );
        user.push_str(style_guide.text.trim_end());
        user.push_str("\n\n");
    }
    if voices.is_empty() {
        return;
    }
    user.push_str(voices_intro);
    for (key, voice) in voices {
        user.push_str(&format!(
            "--- voice `{key}` ---\n{}\n",
            voice.text.trim_end()
        ));
        if !voice.samples.is_empty() {
            user.push_str("Samples:\n");
            for sample in &voice.samples {
                user.push_str(&format!("- {sample}\n"));
            }
        }
    }
    user.push('\n');
}

/// The pipeline shape, spelled out for tests (and readers).
pub const PUBLIC_API_SHAPE: &str =
    "GenerateInput -> (complete attempt x RETRY_LIMIT) -> AttemptOutcome<DecisionConfig>";

const FAILED_REPLY_MARKER: &str = "";

/// The JSON object inside a model reply: the first `{` through the last `}`,
/// tolerating prose or markdown fences around it.
fn json_object_slice(raw: &str) -> Option<&str> {
    match (raw.find('{'), raw.rfind('}')) {
        (Some(open), Some(close)) if close > open => Some(&raw[open..=close]),
        _ => None,
    }
}
