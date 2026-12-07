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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<Vec<String>>,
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

// ── RAG ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct RagUploadRequest {
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
}

/// What happens to personal data (emails, phone numbers…) in an upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PiiPolicy {
    /// Replace it with placeholders such as `[REDACTED_EMAIL]` (the server default).
    Redact,
    /// Store the text as sent — e.g. a support address answers must quote.
    Keep,
}

/// Options for [`crate::HttpClient::rag_upload_with_options`].
#[derive(Debug, Clone, Default)]
pub struct RagUploadOptions {
    /// `None`: the server default, [`PiiPolicy::Redact`].
    pub pii_policy: Option<PiiPolicy>,
    /// Per-request timeout override, in milliseconds.
    pub timeout_ms: Option<u64>,
}

/// Wire body of `POST /v1/upload` with options; [`RagUploadRequest`] stays
/// as it was so code that builds it keeps compiling.
#[derive(Debug, Serialize)]
pub(crate) struct RagUploadBody {
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pii_policy: Option<PiiPolicy>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagUploadResponse {
    pub document_id: String,
    pub chunks_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct RagQueryRequest {
    pub query: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_k: Option<usize>,
    /// Enable debug mode — returns retrieval funnel details
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug: Option<bool>,
    /// Enable SSE streaming (sources → token* → audit → \[DONE\])
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
    /// Quality mode: "fast", "balanced", "premium"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality_mode: Option<String>,
    /// Ask only these documents; `None`: every document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_ids: Option<Vec<String>>,
}

/// Options for [`crate::HttpClient::rag_query_with_options`].
#[derive(Debug, Clone, Default)]
pub struct RagQueryOptions {
    /// Number of sources to retrieve; `None`: the server default (5).
    pub top_k: Option<usize>,
    /// Return the retrieval funnel details (`debug_info`).
    pub debug: bool,
    /// `"fast"`, `"balanced"` or `"premium"`; `None`: the server default.
    pub quality_mode: Option<String>,
    /// Ask only these documents (the ids `rag_upload` and `upload_file`
    /// return, at most 100); `None`: every document. The answer's
    /// `audit.document_ids` echoes them: a server that predates the filter
    /// echoes nothing and searched every document.
    pub document_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagQueryResponse {
    pub answer: String,
    pub sources: Vec<RagSource>,
    /// Full audit trail — always present
    #[serde(default)]
    pub audit: Option<RagAuditInfo>,
    // Legacy flat fields (servers < v1.6.5 may return these at root level)
    #[serde(default)]
    pub confidence: Option<f32>,
    #[serde(default)]
    pub grounded: Option<bool>,
}

impl RagQueryResponse {
    /// Get confidence from audit (preferred) or legacy flat field
    pub fn confidence(&self) -> Option<f32> {
        self.audit
            .as_ref()
            .map(|a| a.confidence)
            .or(self.confidence)
    }

    /// Get grounded from audit (preferred) or legacy flat field
    pub fn grounded(&self) -> Option<bool> {
        self.audit.as_ref().map(|a| a.grounded).or(self.grounded)
    }
}

/// Audit trail for RAG responses — verification and accountability
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagAuditInfo {
    pub confidence: f32,
    pub retrieval_path: String,
    pub sources_evaluated: usize,
    pub sources_used: usize,
    pub best_score: f32,
    pub grounded: bool,
    pub confidence_label: String,
    pub model: String,
    pub latency_ms: u64,
    /// Retrieval funnel diagnostics (v1.6.5+)
    #[serde(default)]
    pub candidates_found: Option<usize>,
    #[serde(default)]
    pub candidates_after_tenant: Option<usize>,
    #[serde(default)]
    pub candidates_after_score: Option<usize>,
    #[serde(default)]
    pub query_type: Option<String>,
    /// The documents the question was asked of (`document_ids`); `None` when
    /// every document was, or when the server predates the filter.
    #[serde(default)]
    pub document_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagSource {
    pub document_id: String,
    pub content: String,
    pub score: f32,
    #[serde(default)]
    pub chunk_id: Option<String>,
    #[serde(default)]
    pub metadata: Option<serde_json::Value>,
}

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrchestratorResponse {
    pub final_output: String,
}

// ── Builders ────────────────────────────────────────────────────────────

impl ChatRequest {
    pub fn new(model: impl Into<String>, messages: Vec<ChatMessage>) -> Self {
        Self {
            model: model.into(),
            messages,
            temperature: None,
            max_tokens: None,
            stream: None,
            top_p: None,
            stop: None,
        }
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
        };
        let json = serde_json::to_value(&keep).expect("serializes");
        assert_eq!(json["pii_policy"], "keep");

        let unset = RagUploadBody {
            content: "x".into(),
            filename: None,
            pii_policy: None,
        };
        let json = serde_json::to_value(&unset).expect("serializes");
        assert!(json.get("pii_policy").is_none(), "{json}");
        assert_eq!(
            serde_json::to_value(PiiPolicy::Redact).expect("ok"),
            "redact"
        );
    }
}
