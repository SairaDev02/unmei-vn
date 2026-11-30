//! `reqwest` client for NanoGPT's `POST /api/v1/decisions` (feature `network`).
//!
//! The client is a thin transport over the pure wire layer in [`super`]: build
//! the request from the author config + filtered state, POST it, validate the
//! body, and log the requested model pin (never the response-controlled echo).
//! All failures are [`DecisionError`]s, which the caller funnels into
//! [`super::resolve_or_fallback`].
//!
//! Credential safety is a hard contract here: diagnostics are
//! categorical, the API key is a sensitive bearer header, wire verbosity stays
//! off and redirects are never followed.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Duration;

use crate::content::{DecisionConfig, StateValue};

use super::{
    build_decision_request, decision_from_body, is_openrouter_key, resolve_or_fallback,
    verified_model, Decision, DecisionError, DecisionRequest, DecisionResolver, ResolvedDecision,
    DEFAULT_ENDPOINT,
};

/// Environment variable holding the NanoGPT API key. A non-empty value is
/// the **override** of the runtime's user-level credential file ([ADR 0010]);
/// the `unmei` CLI keeps its env-only contract for 0.1.0.
///
/// [ADR 0010]: ../../../docs/adr/0010-credentials-live-in-a-user-level-file.md
pub const API_KEY_ENV: &str = "NANOGPT_API_KEY";

/// Optional endpoint override (unsupported escape hatch to another compatible
/// endpoint; an OpenRouter key is still never sent).
pub const ENDPOINT_ENV: &str = "UNMEI_DECISIONS_URL";

/// Bounded request timeout: a hung endpoint must never hang the caller
/// (the fallback posture needs a failure, not a stall).
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// A NanoGPT Decisions HTTP client. Cloneable via the shared `reqwest::Client`.
///
/// Requests run on a process-lifetime Tokio runtime (see `shared_runtime`),
/// because `reqwest` needs a reactor and callers are not necessarily Tokio — the
/// Bevy runtime drives its async wait from a compute task pool. Owning a runtime
/// per client would instead panic when one is dropped inside an async context.
#[derive(Clone)]
pub struct DecisionsClient {
    endpoint: String,
    api_key: String,
    http: reqwest::Client,
}

impl std::fmt::Debug for DecisionsClient {
    /// Deliberately opaque: the endpoint and the API key are sensitive, and the
    /// HTTP client's internals are client configuration. A future log site must
    /// not be able to render any of them.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DecisionsClient").finish_non_exhaustive()
    }
}

impl DecisionsClient {
    /// Build a client against an explicit endpoint (tests, self-hosted proxies).
    pub fn new(endpoint: impl Into<String>, api_key: impl Into<String>) -> Self {
        DecisionsClient {
            endpoint: endpoint.into(),
            api_key: api_key.into(),
            http: reqwest::Client::builder()
                .timeout(REQUEST_TIMEOUT)
                // A permissive `RUST_LOG` must never authorize a raw wire dump:
                // reqwest's serialized bytes contain the Authorization header.
                // Enabling this (or hyper/h2 tracing) requires renewed
                // credential-safety validation.
                .connection_verbose(false)
                // Q16: a redirect's `Location` is response-controlled and can
                // reflect the credential into the next connection's logged
                // origin. Never follow one.
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("static reqwest client config always builds"),
        }
    }

    /// Build from the environment: `NANOGPT_API_KEY` (required) and an
    /// optional `UNMEI_DECISIONS_URL` override. Fails before any network call
    /// when the key is missing, naming exactly what to set.
    pub fn from_env() -> Result<Self, DecisionError> {
        let api_key = std::env::var(API_KEY_ENV).map_err(|_| {
            DecisionError::Config(format!(
                "{API_KEY_ENV} is not set — export it before making decision calls"
            ))
        })?;
        let endpoint = std::env::var(ENDPOINT_ENV).unwrap_or_else(|_| DEFAULT_ENDPOINT.to_string());
        Ok(DecisionsClient::new(endpoint, api_key))
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Ask one decision question and return the validated landing key.
    ///
    /// The question's shape follows `config.question_type` (ADR 0005): `choice`
    /// lands on the chosen action id, `noul` on `true`/`false`, `score` on the
    /// legend index with the highest probability.
    ///
    /// `model` is the pinned decision model (per-NPC config in content). The
    /// full `state` map is filtered to `config.state_keys` before sending.
    ///
    /// The returned `Decision.model` is `model` only when the response's echoed
    /// model matched it exactly; otherwise it is
    /// [`UNVERIFIED_MODEL`](super::UNVERIFIED_MODEL). `Decision.legend` is always
    /// `None` for a network result.
    pub async fn decide(
        &self,
        model: &str,
        question_id: &str,
        config: &DecisionConfig,
        state: &HashMap<String, StateValue>,
    ) -> Result<Decision, DecisionError> {
        // Defense in depth (`docs/nanogpt.md` N10): an OpenRouter-format key is
        // never sent, whatever the endpoint is. Refused before any network.
        if is_openrouter_key(&self.api_key) {
            return Err(DecisionError::OpenRouterKey);
        }
        let request = build_decision_request(model, question_id, config, state);
        // The call runs on the shared runtime: `reqwest` needs a Tokio reactor,
        // which a caller's executor (e.g. Bevy's task pool) may not be.
        let task = AbortOnDrop(shared_runtime().spawn(send_decision(
            self.http.clone(),
            self.endpoint.clone(),
            self.api_key.clone(),
            request,
            question_id.to_string(),
            config.clone(),
        )));
        task.await.map_err(|_| DecisionError::Task)?
    }

    /// [`decide`](Self::decide) with the author-fallback posture applied, and a
    /// warn log whenever the fallback fires — so a model quirk, a bad answer, or
    /// a missing key is never silent. This is the call the runtime makes.
    pub async fn decide_with_fallback(
        &self,
        model: &str,
        question_id: &str,
        config: &DecisionConfig,
        state: &HashMap<String, StateValue>,
    ) -> ResolvedDecision {
        let resolved =
            resolve_or_fallback(config, self.decide(model, question_id, config, state).await);
        if let Some(reason) = &resolved.fallback_reason {
            log::warn!(
                target: "unmei::decision",
                "decision `{question_id}` fell back to `{}`: {reason}",
                resolved.action,
            );
        }
        resolved
    }
}

impl DecisionResolver for DecisionsClient {
    /// Delegates to [`DecisionsClient::decide_with_fallback`] — one fallback
    /// path, and exactly the call the app makes through the concrete client.
    fn resolve<'a>(
        &'a self,
        model: &'a str,
        question_id: &'a str,
        config: &'a DecisionConfig,
        state: &'a HashMap<String, StateValue>,
    ) -> Pin<Box<dyn Future<Output = ResolvedDecision> + Send + 'a>> {
        Box::pin(self.decide_with_fallback(model, question_id, config, state))
    }
}

/// Build one `POST` decisions request builder. Kept separate from
/// [`send_decision`] so a test can inspect the constructed request (the bearer
/// header must be marked sensitive).
fn decision_request(
    http: &reqwest::Client,
    endpoint: &str,
    api_key: &str,
    request: &DecisionRequest,
) -> reqwest::RequestBuilder {
    // `bearer_auth` builds a sensitive `HeaderValue`, so the typed header
    // renders as `Sensitive` rather than the key.
    http.post(endpoint).bearer_auth(api_key).json(request)
}

/// One decisions `POST`, validated. Runs on the shared runtime, so
/// everything it needs is owned rather than borrowed.
async fn send_decision(
    http: reqwest::Client,
    endpoint: String,
    api_key: String,
    request: DecisionRequest,
    question_id: String,
    config: DecisionConfig,
) -> Result<Decision, DecisionError> {
    let response = decision_request(&http, &endpoint, &api_key, &request)
        .send()
        .await
        .map_err(|_| DecisionError::Http)?;

    let status = response.status();
    // A non-success body is response-controlled and can reflect the credential,
    // so it is never read or retained. Only the fixed status code is diagnostic.
    if !status.is_success() {
        return Err(DecisionError::Status {
            status: status.as_u16(),
        });
    }
    let body = response.text().await.map_err(|_| DecisionError::Http)?;

    let mut decision = decision_from_body(&body, &question_id, &config)?;

    // A response `model` is uncontrolled text that could reflect a credential;
    // restrict it to the requested pin, and never log the request-controlled
    // echoed legend.
    let requested = request.model.as_str();
    let responded = verified_model(requested, &decision.model);
    decision.model = responded.clone();
    decision.legend = None;

    let cost = decision
        .cost_usd
        .map(|c| format!(" (${c:.8})"))
        .unwrap_or_default();
    // `score` provenance only: the scalar is numeric and safe; the legend
    // detail comes from the authored config and is explicitly labelled as such.
    let score = decision
        .score
        .map(|score| {
            let authored = config
                .score_criteria()
                .map(|levels| format!(", authored legend {levels:?}"))
                .unwrap_or_default();
            format!(" [score {score}{authored}]")
        })
        .unwrap_or_default();
    log::info!(
        target: "unmei::decision",
        "decision `{question_id}` -> `{}` requested model `{requested}` response model `{responded}`{cost}{score}",
        decision.action,
    );
    Ok(decision)
}

/// The process-lifetime Tokio runtime Decisions requests run on.
///
/// Shared rather than per-client: `reqwest` needs a reactor, callers may be on
/// any executor (Bevy's compute task pool is not one), and a runtime dropped
/// inside an async context panics — a `'static` one is never dropped at all.
pub(super) fn shared_runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("unmei-decisions")
            .build()
            .expect("static tokio runtime config always builds")
    })
}

/// A spawned task's handle that aborts the task when dropped, so dropping the
/// app-side future cancels the request instead of detaching it.
pub(super) struct AbortOnDrop<T>(pub(super) tokio::task::JoinHandle<T>);

impl<T> Future for AbortOnDrop<T> {
    type Output = Result<T, tokio::task::JoinError>;

    fn poll(
        mut self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        Pin::new(&mut self.0).poll(cx)
    }
}

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

mod key_check;

pub use key_check::HttpKeyCheck;

#[cfg(test)]
mod tests;
