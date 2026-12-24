//! HTTP API request/response types (OpenAI-compatible)

use serde::{Deserialize, Serialize};

// ── Chat Completions ────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// OpenAI's newer name for `max_tokens`: send one or the other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_completion_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<Vec<String>>,
    /// The groups of the person asking (at most 100), as
    /// [`crate::RagQueryOptions::access`]: the documents the answer draws on
    /// are those without access groups and those allowing one of these.
    /// `Some(vec![])` is a person in no group. `None`: every document of the
    /// key. Sent as `{"groups": [...]}`; set it with [`ChatRequest::with_access`].
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "reader_access"
    )]
    pub access: Option<Vec<String>>,
}

/// `access` in the shape the server reads, `{"groups": [...]}`.
fn reader_access<S: serde::Serializer>(
    groups: &Option<Vec<String>>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    groups
        .as_ref()
        .map(|groups| crate::rag_access::RagQueryAccess {
            groups: groups.clone(),
        })
        .serialize(serializer)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatResponse {
    pub id: String,
    pub object: String,
    pub created: i64,
    pub model: String,
    pub choices: Vec<ChatChoice>,
    pub usage: Usage,
}

impl ChatResponse {
    /// Get the text content of the first choice (None if no content)
    pub fn text(&self) -> Option<&str> {
        self.choices
            .first()
            .and_then(|c| c.message.content.as_deref())
    }

    /// Get the text content or an empty string — convenience for display
    pub fn content(&self) -> String {
        self.text().unwrap_or("").to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatChoice {
    pub index: u32,
    pub message: ChatMessage,
    pub finish_reason: Option<String>,
}

// ── Streaming ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatChunk {
    pub id: String,
    pub choices: Vec<ChatChunkChoice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatChunkChoice {
    pub delta: ChatDelta,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatDelta {
    pub content: Option<String>,
}

// ── Usage ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Usage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

// ── Usage ───────────────────────────────────────────────────────────────

/// Response from `GET /v1/usage`: the calling account's usage, for a Wauldo Studio API key
/// (`wld_live_`) only. `limit` and `remaining` are `None` on an unmetered plan; the `daily_*`
/// fields are set on the no-cost plans, whose requests are also capped per UTC day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageResponse {
    pub plan: String,
    pub period_start: String,
    pub period_end: String,
    pub used: u64,
    #[serde(default)]
    pub limit: Option<u64>,
    #[serde(default)]
    pub remaining: Option<u64>,
    #[serde(default)]
    pub daily_used: u64,
    #[serde(default)]
    pub daily_limit: Option<u64>,
    #[serde(default)]
    pub daily_remaining: Option<u64>,
    #[serde(default)]
    pub daily_reset_at: Option<String>,
}

/// One member account's requests this month (the counter its quota is enforced on).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgAccountUsage {
    pub account_id: String,
    pub used: u64,
}

/// Response from `GET /v1/org/usage`: this month's requests of each account of an
/// organization. `tier` is the organization's label, not its accounts' plans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgUsageResponse {
    pub org_id: String,
    pub org_name: String,
    pub tier: String,
    pub period_start: String,
    pub period_end: String,
    pub total_used: u64,
    pub accounts: Vec<OrgAccountUsage>,
}

// ── Models ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelList {
    pub object: String,
    pub data: Vec<Model>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub object: String,
    pub created: i64,
    pub owned_by: String,
}

// ── Embeddings ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct EmbeddingRequest {
    pub input: EmbeddingInput,
    pub model: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum EmbeddingInput {
    Single(String),
    Multiple(Vec<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingResponse {
    pub data: Vec<EmbeddingData>,
    pub model: String,
    pub usage: EmbeddingUsage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingData {
    pub embedding: Vec<f32>,
    pub index: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingUsage {
    pub prompt_tokens: u32,
    pub total_tokens: u32,
}

// ── RAG (in `rag_types`) ────────────────────────────────────────────────

pub use crate::rag_types::*;

// ── Guard (Fact-Check) ──────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct GuardRequest {
    pub text: String,
    /// Required — the server's `/v1/fact-check` rejects a missing context
    /// with HTTP 400.
    pub source_context: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Original user question. When provided, the response includes a
    /// `relevance` block — decoupled from the factual verdict.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Relevance scoring mode. Only "fast" is currently supported
    /// server-side. Requires `query`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relevance_mode: Option<String>,
}

/// Relevance of the answer to the user query — decoupled from factuality.
///
/// A response can be fully verified against sources AND off-topic for the
/// question asked. This block never influences `verdict` / `confidence`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelevanceResult {
    /// Raw cosine similarity between query and text embeddings (0.0-1.0).
    /// Model-specific scale — interpret through `verdict`, not absolute value.
    pub score: f64,
    /// relevant | partial | off_topic
    pub verdict: String,
    /// Explanation (only populated by future judge modes)
    #[serde(default)]
    pub rationale: Option<String>,
}

/// A single verified claim from the Guard response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardClaim {
    pub text: String,
    #[serde(default)]
    pub claim_type: Option<String>,
    /// `verified`, or `weak` once every claim was fully checked (no
    /// `support_check_warning`); never with `conflicting_sources`.
    pub supported: bool,
    pub confidence: f32,
    #[serde(default)]
    pub confidence_label: Option<String>,
    pub verdict: String,
    pub action: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub evidence: Option<String>,
    /// Another source statement giving a different value
    /// (`reason == "conflicting_sources"`).
    #[serde(default)]
    pub conflicting_evidence: Option<String>,
    /// A condition the source puts on a verified claim: show it alongside.
    #[serde(default)]
    pub caveat: Option<String>,
}

/// Response from POST /v1/fact-check — the Guard verification API
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardResponse {
    pub verdict: String,
    pub action: String,
    pub hallucination_rate: f32,
    pub mode: String,
    pub total_claims: usize,
    pub supported_claims: usize,
    pub confidence: f32,
    pub claims: Vec<GuardClaim>,
    #[serde(default)]
    pub mode_warning: Option<String>,
    /// Only present when `query` was provided AND computable. Decoupled
    /// from the factual verdict.
    #[serde(default)]
    pub relevance: Option<RelevanceResult>,
    /// Why relevance could not be computed. Never set when `relevance`
    /// is present.
    #[serde(default)]
    pub relevance_warning: Option<String>,
    /// Why the check that the source states each accepted claim did not cover
    /// every claim; `None` when it ran in full.
    #[serde(default)]
    pub support_check_warning: Option<String>,
    #[serde(default)]
    pub processing_time_ms: Option<u64>,
}

impl GuardResponse {
    /// True if the verdict allows the content through
    pub fn is_safe(&self) -> bool {
        self.verdict == "verified"
    }

    /// True if the content should be blocked
    pub fn is_blocked(&self) -> bool {
        self.action == "block"
    }
}

// ── Citation verification (POST /v1/verify) ─────────────────────────────

/// A source chunk to validate citations against.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceChunk {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyCitationRequest {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<SourceChunk>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
}

/// One citation validation result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationDetail {
    pub citation: String,
    pub source_name: String,
    pub is_valid: bool,
}

/// Response from POST /v1/verify — citation validation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyCitationResponse {
    pub citation_ratio: f64,
    pub has_sufficient_citations: bool,
    pub sentence_count: usize,
    pub citation_count: usize,
    pub uncited_sentences: Vec<String>,
    #[serde(default)]
    pub citations: Option<Vec<CitationDetail>>,
    #[serde(default)]
    pub phantom_count: Option<usize>,
    pub processing_time_ms: u64,
}

// ── Orchestrator ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct OrchestratorRequest {
    pub prompt: String,
}

/// Response of `POST /v1/orchestrator/execute`. Everything but
/// `final_output` is `None` from an older server, and from
/// `orchestrate_parallel`, which reads the output alone from its stream.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OrchestratorResponse {
    pub final_output: String,
    /// The run's record, an open object: its steps in order
    /// (`state_transitions`) and how it ended.
    #[serde(default)]
    pub journal: Option<serde_json::Value>,
    /// The answer was already stored for this exact prompt.
    #[serde(default)]
    pub result_reuse_hit: Option<bool>,
    /// The answer was already stored for a prompt close to this one.
    #[serde(default)]
    pub semantic_cache_hit: Option<bool>,
    /// The tier of model the run used, as the server labels it.
    #[serde(default)]
    pub model_tier: Option<String>,
    #[serde(default)]
    pub prompt_tokens: Option<u32>,
}

// ── Builders ────────────────────────────────────────────────────────────

impl ChatRequest {
    pub fn new(model: impl Into<String>, messages: Vec<ChatMessage>) -> Self {
        Self {
            model: model.into(),
            messages,
            temperature: None,
            max_tokens: None,
            max_completion_tokens: None,
            stream: None,
            top_p: None,
            stop: None,
            access: None,
        }
    }

    /// Answer for a person in these groups (see [`ChatRequest::access`]).
    pub fn with_access(mut self, groups: Vec<String>) -> Self {
        self.access = Some(groups);
        self
    }

    /// Create a quick single-message chat request
    pub fn quick(model: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(model, vec![ChatMessage::user(message)])
    }
}

impl ChatMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: Some(content.into()),
            name: None,
        }
    }

    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: Some(content.into()),
            name: None,
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".into(),
            content: Some(content.into()),
            name: None,
        }
    }
}

#[cfg(test)]
mod pii_policy_tests {
    use super::{PiiPolicy, RagUploadBody};

    #[test]
    fn test_upload_body_sends_pii_policy_only_when_set() {
        let keep = RagUploadBody {
            content: "Write to help@acme.example".into(),
            filename: None,
            pii_policy: Some(PiiPolicy::Keep),
            metadata: None,
        };
        let json = serde_json::to_value(&keep).expect("serializes");
        assert_eq!(json["pii_policy"], "keep");

        let unset = RagUploadBody {
            content: "x".into(),
            filename: None,
            pii_policy: None,
            metadata: None,
        };
        let json = serde_json::to_value(&unset).expect("serializes");
        assert!(json.get("pii_policy").is_none(), "{json}");
        assert_eq!(
            serde_json::to_value(PiiPolicy::Redact).expect("ok"),
            "redact"
        );
    }
}
