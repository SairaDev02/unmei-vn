use unmei_engine::author::{AuthorProfile, Linter};
use unmei_engine::read_pack_text;

use crate::provider::{AuthorChat, Message};

use super::translate::TranslateInput;

pub(super) fn translate_prompt<C: AuthorChat>(
    input: &TranslateInput<'_, C>,
    corrections: &[String],
    feedback: Option<&str>,
) -> Vec<Message> {
    let profile = input.profile;
    let mut user = String::new();
    user.push_str(&format!("Translate into language tag: {}\n", input.tag));
    match input.scene_id {
        Some(scene_id) => user.push_str(&format!("Target scene: {scene_id}\n\n")),
        None => user.push_str("Target: pack metadata (lang.ron)\n\n"),
    }

    if let Some(scene_id) = input.scene_id {
        let path = input
            .pack_root
            .join("scenes")
            .join(format!("{scene_id}.unmei"));
        if let Ok(scene_text) = read_pack_text(&path) {
            user.push_str("The whole target scene (source language; translate only the listed entries):\n```\n");
            user.push_str(&scene_text);
            if !scene_text.ends_with('\n') {
                user.push('\n');
            }
            user.push_str("```\n\n");
        }
    } else {
        user.push_str("Source pack metadata:\n");
        user.push_str(&format!("- pack_name: {:?}\n", input.pack.manifest.name));
        if let Some(tagline) = &input.pack.manifest.tagline {
            user.push_str(&format!("- tagline: {tagline:?}\n"));
        }
        user.push('\n');
    }

    user.push_str("Entries to translate (use these source keys exactly):\n");
    for (index, entry) in input.entries.iter().enumerate() {
        user.push_str(&format!(
            "{}. {}\n   source: {:?}\n",
            index + 1,
            entry.label(),
            entry.source_text()
        ));
    }
    user.push('\n');

    if let Ok(glossary) = read_pack_text(&input.pack_root.join("pack.glossary.md")) {
        user.push_str("Pack glossary (pack.glossary.md):\n");
        user.push_str(&glossary);
        user.push_str("\n\n");
    }

    if let Some(profile) = profile {
        if let Some(style_guide) = &profile.style_guide {
            user.push_str(
                "Style guide (the author's prose rules for this pack; follow them in every line):\n",
            );
            user.push_str(style_guide.text.trim_end());
            user.push_str("\n\n");
        }
        if !profile.voices.is_empty() {
            user.push_str("Speaker voices — how each speaker talks:\n");
            for (key, voice) in &profile.voices {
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
        push_translation_context(&mut user, profile, input.tag, input.scene_id, input.pack);
    }

    if let Some(brief) = input.brief {
        user.push_str(&format!("Author brief for this translation:\n{brief}\n\n"));
    }

    if input.scene_id.is_some() {
        user.push_str(
            "Return ONLY one RON object shaped:\n\
             (\n\
                 say: {\n\
                     (\"Speaker\", \"source text\"): \"translated text\",\n\
                 },\n\
                 choices: {\n\
                     \"source choice\": \"translated choice\",\n\
                 },\n\
             )\n\
             Translate the listed say and choice entries only. Keep every `{var}` placeholder exactly as it appears in its source say-line. Do not translate scene ids, labels, commands or NPC decision configs.\n",
        );
    } else {
        user.push_str(
            "Return ONLY one RON object using only the fields requested, shaped:\n\
             (\n\
                 name: \"Language display name\",\n\
                 pack_name: \"...\",\n\
                 tagline: \"...\",\n\
                 speakers: {\n\
                     \"speaker key\": \"translated name\",\n\
                 },\n\
                 values: {\n\
                     \"state_key\": {\n\
                         \"value\": \"translated display\",\n\
                     },\n\
                 },\n\
                 copy: {\n\
                     \"copy.key\": \"translated interface string\",\n\
                 },\n\
             )\n\
             Fields not requested may be omitted. Keep every `{var}` placeholder of a copy key exactly. Copy overrides are at most 512 characters.\n",
        );
    }

    let system = "You translate visual-novel content for the unmei engine. \
         Reply with ONLY one RON object of the requested shape, no markdown fences \
         and no commentary. Translate values only, never keys, and preserve every \
         `{var}` placeholder exactly. Follow the pack's style guide, speaker voices, \
         translation guidance and lint rules.";

    let mut messages = vec![Message::system(system), Message::user(user)];
    if !corrections.is_empty() {
        let mut correction_msg = String::from(
            "Your reply was rejected. Fix these problems and reply again with the full corrected RON object:\n",
        );
        for (index, error) in corrections.iter().enumerate() {
            correction_msg.push_str(&format!("{}. {error}\n", index + 1));
        }
        if let Some(feedback) = feedback {
            correction_msg.push_str(&format!("\nAuthor feedback: {feedback}\n"));
        }
        messages.push(Message::assistant(String::new()));
        messages.push(Message::user(correction_msg));
    } else if let Some(feedback) = feedback {
        let mut msg = String::from("Author feedback on your previous translation: ");
        msg.push_str(feedback);
        msg.push('\n');
        if let Some(previous) = input.previous {
            msg.push_str(&format!(
                "Previous translation for this entry: {previous}\n"
            ));
        }
        msg.push_str("Regenerate the requested entry as one RON object of the requested shape.\n");
        messages.push(Message::user(msg));
    }
    messages
}

fn push_translation_context(
    user: &mut String,
    profile: &AuthorProfile,
    tag: &str,
    scene_id: Option<&str>,
    pack: &unmei_engine::Pack,
) {
    if let Some(translation) = profile.translations.get(tag) {
        if let Some(guidance) = &translation.guidance {
            user.push_str(&format!(
                "Translation guidance for `{tag}`:\n{}\n\n",
                guidance.text.trim_end()
            ));
        }
        if !translation.glossary.is_empty() {
            user.push_str(&format!(
                "Translation glossary for `{tag}` (source term => target term):\n"
            ));
            for (source, target) in &translation.glossary {
                user.push_str(&format!("- {source} => {target}\n"));
            }
            user.push('\n');
        }
    }
    if let Some(linter) = Linter::translation(profile, tag, pack) {
        let rules = linter.scene_rules(scene_id.unwrap_or(""));
        if !rules.is_empty() {
            user.push_str(&format!(
                "Translation lint rules for `{tag}` — the gate rejects an entry that breaks one, so keep every entry inside them:\n"
            ));
            for rule in rules {
                user.push_str(&format!("- {rule}\n"));
            }
            user.push('\n');
        }
    }
}
