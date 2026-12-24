//! RAG request/response types (`/v1/upload`, `/v1/query`), re-exported by `http_types`.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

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
    /// Tags of the document (at most [`crate::MAX_TAGS`] of
    /// [`crate::MAX_TAG_CHARS`] characters, no comma), which
    /// [`RagQueryOptions::filters`] can select. The server folds case and
    /// spaces; the document listing shows them as stored.
    pub tags: Option<Vec<String>>,
    /// Groups allowed to read the document (at most
    /// [`crate::MAX_DOCUMENT_GROUPS`] of [`crate::MAX_GROUP_CHARS`]
    /// characters, no comma), matched against [`RagQueryOptions::access`].
    /// `None` or empty: every question reads it.
    pub access_groups: Option<Vec<String>>,
    /// Where the text comes from (a URL or any reference). Answers cite the
    /// document's passages under it, in place of the file name. `None` or
    /// blank: not sent. At most 2,048 characters, without a control
    /// character (400 from the server otherwise).
    pub source_url: Option<String>,
}

/// `metadata` of the upload body: the tags, the access groups and the source.
#[derive(Debug, Serialize)]
pub(crate) struct RagUploadMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access_groups: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<RagUploadMetadata>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RagUploadResponse {
    pub document_id: String,
    pub chunks_count: usize,
    #[serde(default)]
    pub indexed_at: Option<String>,
    #[serde(default)]
    pub content_type: Option<String>,
    #[serde(default)]
    pub trace_id: Option<String>,
    /// Never set for a text upload: nothing was extracted from a file.
    #[serde(default)]
    pub quality: Option<crate::upload_file::DocumentQuality>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RagQueryRequest {
    pub query: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_k: Option<usize>,
    /// Ask for debug details; see [`RagQueryOptions::debug`].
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
    /// The conversation before `query`, oldest first; `None`: none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub messages: Option<Vec<crate::rag_messages::RagMessage>>,
    /// Search only the documents these tags and dates select; `None`: every
    /// document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filters: Option<crate::rag_filters::RagQueryFilters>,
    /// The groups of the person asking; `None`: every document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<crate::rag_access::RagQueryAccess>,
}

/// Options for [`crate::HttpClient::rag_query_with_options`].
#[derive(Debug, Clone, Default)]
pub struct RagQueryOptions {
    /// Upper limit on the sources an answer uses; `None`: the server default
    /// (5). A value above 10 counts as 10. Often fewer are used; a question
    /// about several subjects, or a summary of a whole document, can use more.
    pub top_k: Option<usize>,
    /// Ask the server for debug details. The hosted API ignores it, and this
    /// SDK does not read `debug_info`; the retrieval funnel is in `audit`
    /// (`candidates_found`, `candidates_after_tenant`, `candidates_after_score`).
    pub debug: bool,
    /// `"fast"`, `"balanced"` or `"premium"`; `None`: the server default.
    pub quality_mode: Option<String>,
    /// Ask only these documents (the ids `rag_upload` and `upload_file`
    /// return, at most 100); `None`: every document. The answer's
    /// `audit.document_ids` echoes them: a server that predates the filter
    /// echoes nothing and searched every document.
    pub document_ids: Option<Vec<String>>,
    /// The conversation before `query`, oldest first (at most
    /// [`crate::MAX_MESSAGES`] messages of [`crate::MAX_MESSAGE_CHARS`]
    /// characters), when `query` is a follow-up. The server rewrites it to
    /// stand alone, then searches and answers that rewrite;
    /// `audit.standalone_query` shows it. `None` or empty: the question is
    /// searched as asked.
    pub messages: Option<Vec<crate::rag_messages::RagMessage>>,
    /// Search only the documents carrying one of these tags, or first
    /// indexed in a date range; with `document_ids`, a document must pass
    /// both. `audit.documents_matched` counts the documents selected: a
    /// filter that selects none searches nothing (no sources). An empty
    /// filter, or an empty part of one, is an `Error::Validation`.
    pub filters: Option<crate::rag_filters::RagQueryFilters>,
    /// The groups of the person asking (at most [`crate::MAX_READER_GROUPS`]):
    /// the question reads only the documents without `access_groups` and
    /// those allowing one of these; `Some(vec![])` is a person in no group.
    /// `None`: every document (your own view, as the key holder).
    /// `audit.documents_matched` counts the documents left.
    pub access: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagQueryResponse {
    pub answer: String,
    pub sources: Vec<RagSource>,
    /// Full audit trail — always present
    #[serde(default)]
    pub audit: Option<RagAuditInfo>,
    /// `text`, `vision`, `fusion` or `fallback`.
    #[serde(default)]
    pub retrieval_mode: Option<String>,
    #[serde(default)]
    pub trace_id: Option<String>,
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

/// The answer was written by another provider than the one routed to.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderFallback {
    pub from: String,
    pub to: String,
    /// `from` was not called at all.
    pub circuit_open: bool,
}

/// How the answer was routed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingInfo {
    pub strategy: String,
    pub grounding_risk: f32,
    pub llm_calls: u8,
    /// Retried with a stronger model.
    pub fallback_used: bool,
    #[serde(default)]
    pub provider_fallback: Option<ProviderFallback>,
}

/// Entities a comparison question asked about, and those covered.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityCoverage {
    pub expected: usize,
    pub covered: usize,
    pub recovered: usize,
    pub missing: Vec<String>,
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
    /// The question as searched and answered, when `messages` made it a
    /// follow-up and the server rewrote it to stand alone.
    #[serde(default)]
    pub standalone_query: Option<String>,
    /// How many documents `filters` or `access` left; `None` without them, or
    /// from a server that predates them (it searched every document).
    #[serde(default)]
    pub documents_matched: Option<usize>,
    /// Parent passages were added.
    #[serde(default)]
    pub hierarchical: Option<bool>,
    /// Tokens after / before.
    #[serde(default)]
    pub compression_ratio: Option<f32>,
    #[serde(default)]
    pub parent_fallback: Option<bool>,
    #[serde(default)]
    pub routing: Option<RoutingInfo>,
    #[serde(default)]
    pub entity_coverage: Option<EntityCoverage>,
    /// Always `false` on current servers.
    #[serde(default)]
    pub fast_path: Option<bool>,
    /// `false`: no model wrote `answer` (e.g. the not-enough-evidence message).
    #[serde(default)]
    pub answer_generated: Option<bool>,
    /// How `confidence` was read: `cross_encoder_judge`, `cross_encoder`,
    /// `passage_score` or `no_passage` (other values may come). `None` on a
    /// greeting, where nothing is read, and on servers that predate it.
    #[serde(default)]
    pub reading_method: Option<String>,
    /// True when a configured reader did not answer and a weaker one read
    /// `confidence`.
    #[serde(default)]
    pub degraded: Option<bool>,
    /// Why, when `degraded`: `cross_encoder_unavailable`,
    /// `cross_encoder_timeout`, `cross_encoder_error`, `judge_timeout`,
    /// `judge_error`, `judge_unavailable` or `reading_error` (other values may come).
    #[serde(default)]
    pub degradation_reason: Option<String>,
    /// Passages that contradict each other on what the answer states, one entry
    /// per answer sentence: another figure for the same thing, or a yes against
    /// a no when the answer only says that two passages differ. Two sentences
    /// to read, not a ruling: the two values may hold for two periods, two
    /// dates or two sections. Only a sentence that repeats a passage nearly
    /// word for word, or that gives both values, is compared. `None`: none
    /// was found, not that the passages agree.
    #[serde(default)]
    pub sources_conflicts: Option<Vec<SourcesConflict>>,
}

/// Two passages that contradict each other on what the answer states.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourcesConflict {
    pub statement: String,
    pub evidence: String,
    pub conflicting_evidence: String,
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

/// Wire body of `POST /v1/query`: `debug` is sent only when set.
pub(crate) fn rag_query_body(query: String, options: RagQueryOptions) -> RagQueryRequest {
    RagQueryRequest {
        query,
        top_k: options.top_k,
        debug: options.debug.then_some(true),
        stream: None,
        quality_mode: options.quality_mode,
        document_ids: options.document_ids,
        messages: options.messages.filter(|m| !m.is_empty()),
        filters: options.filters,
        access: options
            .access
            .map(|groups| crate::rag_access::RagQueryAccess { groups }),
    }
}

/// Most documents one question may name.
pub const MAX_DOCUMENT_IDS: usize = 100;

/// An empty list is refused rather than read as "every document".
pub(crate) fn check_document_ids(ids: Option<&[String]>) -> Result<()> {
    match ids {
        Some([]) => Err(Error::validation_field(
            "document_ids is empty: leave it out to ask every document",
            "document_ids",
        )),
        Some(ids) if ids.len() > MAX_DOCUMENT_IDS => Err(Error::validation_field(
            format!(
                "document_ids names {} documents, at most {MAX_DOCUMENT_IDS}",
                ids.len()
            ),
            "document_ids",
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod reading_tests {
    use super::RagAuditInfo;

    fn audit(extra: serde_json::Value) -> RagAuditInfo {
        let mut v = serde_json::json!({
            "confidence": 0.4, "retrieval_path": "hybrid", "sources_evaluated": 1,
            "sources_used": 1, "best_score": 0.4, "grounded": true,
            "confidence_label": "low", "model": "m", "latency_ms": 5
        });
        if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
            o.extend(e.clone());
        }
        serde_json::from_value(v).expect("parses")
    }

    #[test]
    fn test_audit_reads_a_degraded_reading_even_with_an_unknown_reason() {
        let a = audit(serde_json::json!({
            "reading_method": "passage_score", "degraded": true,
            "degradation_reason": "a_reason_from_a_newer_server",
            "sources_conflicts": [{"statement": "s", "evidence": "e", "conflicting_evidence": "c"}]
        }));
        assert_eq!(a.reading_method.as_deref(), Some("passage_score"));
        assert_eq!(a.degraded, Some(true));
        assert_eq!(
            a.degradation_reason.as_deref(),
            Some("a_reason_from_a_newer_server")
        );
        assert_eq!(
            a.sources_conflicts
                .and_then(|v| v.into_iter().next())
                .map(|c| c.conflicting_evidence)
                .as_deref(),
            Some("c")
        );
    }

    #[test]
    fn test_audit_from_an_older_server_says_nothing_about_the_reading() {
        let a = audit(serde_json::json!({}));
        assert_eq!(a.degraded, None);
        assert_eq!(a.reading_method, None);
    }
}
