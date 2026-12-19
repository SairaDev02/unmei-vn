use std::collections::BTreeMap;
use std::path::Path;

use unmei_engine::author::AuthorProfile;
use unmei_engine::Pack;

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

#[derive(Debug, Default)]
pub struct TranslateSession {
    retry: RetryState,
    feedback: Option<String>,
}

impl TranslateSession {
    pub fn new() -> Self {
        Self::default()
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
    feedback: Option<&'a str>,
}

impl<C: AuthorChat> Attempt for TranslateAttempt<'_, C> {
    type Payload = Accepted;

    async fn run(
        &mut self,
        corrections: &[String],
    ) -> Result<AttemptReport<Accepted>, ProviderError> {
        let messages = translate_prompt(self.input, corrections, self.feedback);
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
        let TranslateSession { retry, feedback } = session;
        let mut attempt = TranslateAttempt {
            input,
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

pub async fn translate_once<C: AuthorChat>(
    input: &TranslateInput<'_, C>,
) -> Result<TranslateOutcome, TranslateError> {
    let mut session = TranslateSession::new();
    translate_with_session(input, &mut session).await
}
