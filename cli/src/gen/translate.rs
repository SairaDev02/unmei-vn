use std::collections::BTreeMap;
use std::path::Path;

use unmei_engine::author::AuthorProfile;
use unmei_engine::{read_pack_text, Pack};

use crate::provider::{AuthorChat, ProviderError};
use crate::retry::{self, Attempt, AttemptReport, ReportOutcome, RetryState, RETRY_LIMIT};
use crate::translate::gate::{self, Accepted};
use crate::translate::DraftEntry;

use super::translate_prompt::translate_prompt;

pub struct TranslateInput<'a, C: AuthorChat> {
    pub pack: &'a Pack,
    pub pack_root: &'a Path,
    pub profile: Option<&'a AuthorProfile>,
    pub tag: &'a str,
    pub scene_id: Option<&'a str>,
    pub entries: &'a [DraftEntry],
    pub previous: Option<&'a str>,
    pub brief: Option<&'a str>,
    pub client: &'a C,
    pub model: &'a str,
}

#[derive(Debug)]
pub struct TranslateOutcome {
    pub entries: BTreeMap<DraftEntry, String>,
    pub name: Option<String>,
    pub attempt: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum TranslateError {
    #[error("provider error: {0}")]
    Provider(#[from] ProviderError),
    #[error("all {RETRY_LIMIT} attempts failed validation")]
    AttemptsExhausted {
        raw_outputs: Vec<String>,
        errors: Vec<String>,
    },
}

/// The prompt inputs one translation command reads from disk: the target
/// scene's authored bytes and the pack glossary.
#[derive(Clone, Debug, Default)]
pub struct TranslatePromptData {
    pub scene_text: Option<String>,
    pub glossary: Option<String>,
}

impl TranslatePromptData {
    pub fn from_input<C: AuthorChat>(input: &TranslateInput<'_, C>) -> Self {
        let scene_text = input.scene_id.and_then(|scene_id| {
            let path = input
                .pack_root
                .join("scenes")
                .join(format!("{scene_id}.unmei"));
            read_pack_text(&path).ok()
        });
        let glossary = read_pack_text(&input.pack_root.join("pack.glossary.md")).ok();
        TranslatePromptData {
            scene_text,
            glossary,
        }
    }
}

/// The translation command's session: the corrections and feedback of one
/// round plus the prompt inputs the command read once.
#[derive(Debug, Default)]
pub struct TranslateSession {
    retry: RetryState,
    feedback: Option<String>,
    prompt: TranslatePromptData,
}

impl TranslateSession {
    /// A session bound to one command's target: the scene text and the
    /// glossary are read here, once, before the retry loop.
    pub fn for_input<C: AuthorChat>(input: &TranslateInput<'_, C>) -> Self {
        TranslateSession {
            prompt: TranslatePromptData::from_input(input),
            ..Self::default()
        }
    }

    /// A fresh correction state over the same command's prompt inputs.
    pub fn for_regeneration(&self) -> Self {
        TranslateSession {
            prompt: self.prompt.clone(),
            ..Self::default()
        }
    }

    pub fn set_feedback(&mut self, feedback: Option<String>) {
        self.feedback = feedback;
    }

    pub fn corrections(&self) -> &[String] {
        self.retry.corrections()
    }
}

struct TranslateAttempt<'a, C: AuthorChat> {
    input: &'a TranslateInput<'a, C>,
    prompt: &'a TranslatePromptData,
    feedback: Option<&'a str>,
}

impl<C: AuthorChat> Attempt for TranslateAttempt<'_, C> {
    type Payload = Accepted;

    async fn run(
        &mut self,
        corrections: &[String],
    ) -> Result<AttemptReport<Accepted>, ProviderError> {
        let messages = translate_prompt(self.input, self.prompt, corrections, self.feedback);
        let raw = self
            .input
            .client
            .complete(self.input.model, &messages)
            .await?;
        let outcome = match self.input.scene_id {
            Some(scene_id) => gate::validate_scene(
                &raw,
                self.input.pack,
                self.input.profile,
                self.input.tag,
                scene_id,
                self.input.entries,
            ),
            None => gate::validate_meta(
                &raw,
                self.input.pack,
                self.input.profile,
                self.input.tag,
                self.input.entries,
            ),
        };
        Ok(match outcome {
            Ok(payload) => AttemptReport {
                raw,
                outcome: ReportOutcome::Accepted(payload),
            },
            Err(errors) => AttemptReport {
                raw,
                outcome: ReportOutcome::Rejected(errors),
            },
        })
    }
}

pub async fn translate_with_session<C: AuthorChat>(
    input: &TranslateInput<'_, C>,
    session: &mut TranslateSession,
) -> Result<TranslateOutcome, TranslateError> {
    let outcome = {
        let TranslateSession {
            retry,
            feedback,
            prompt,
        } = session;
        let mut attempt = TranslateAttempt {
            input,
            prompt,
            feedback: feedback.as_deref(),
        };
        retry::drive(&mut attempt, retry).await
    };
    match outcome {
        Ok(retry::RetryOutcome { payload, attempt }) => {
            session.feedback = None;
            Ok(TranslateOutcome {
                entries: payload.entries,
                name: payload.name,
                attempt,
            })
        }
        Err(retry::RetryFailure::Provider(error)) => Err(TranslateError::Provider(error)),
        Err(retry::RetryFailure::Preparation(_)) => {
            unreachable!("the translation attempt does not produce preparation failures")
        }
        Err(retry::RetryFailure::Exhausted {
            raw_outputs,
            errors,
        }) => Err(TranslateError::AttemptsExhausted {
            raw_outputs,
            errors,
        }),
    }
}
