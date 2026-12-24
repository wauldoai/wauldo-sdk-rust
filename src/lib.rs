//! Official Rust client for the Wauldo API: AI agents whose answers are checked
//! against their sources, fact-checking of any text, answers from your documents,
//! and OpenAI-compatible chat.
//!
//! The clients:
//! - [`HttpClient`] — fact-check ([`HttpClient::fact_check`]), document upload and
//!   query, chat and streaming. Works with a direct API key.
//! - [`AgentsClient`] — create agents, run them ([`AgentsClient::run_and_wait`]),
//!   stream a run, pause and approve it; each finished run carries a
//!   [`TaskVerification`] with its verdict and support score. Needs a direct API key.
//! - [`memory::MemoryClient`], [`WorkflowsClient`], [`history::HistoryClient`] — memory,
//!   state-machine workflows and the log of finished tasks.
//! - [`MockHttpClient`] — a stand-in for `HttpClient` in tests.
//! - [`AgentClient`] — a different thing: the client of a local MCP server (stdio).
//!
//! # Quick start
//!
//! ```rust,no_run
//! use wauldo::{HttpClient, HttpConfig};
//!
//! #[tokio::main]
//! async fn main() -> wauldo::Result<()> {
//!     let client = HttpClient::new(
//!         HttpConfig::new("https://api.wauldo.com").with_api_key("YOUR_API_KEY"),
//!     )?;
//!     let result = client
//!         .fact_check(
//!             "Returns are accepted within 60 days.",
//!             "Returns are accepted within 14 days of purchase.",
//!             None,
//!             None,
//!             None,
//!         )
//!         .await?;
//!     println!("{} {}", result.verdict, result.action); // rejected block
//!     Ok(())
//! }
//! ```
//!
//! The README (on crates.io and GitHub) covers keys, agents, documents, errors,
//! retries and timeouts: <https://github.com/wauldoai/wauldo-sdk-rust>.

mod client;
pub mod conversation;
mod error;
pub mod http_client;
pub mod http_config;
mod http_request;
pub mod http_types;
pub mod mock_client;
pub mod rag_access;
pub mod rag_filters;
pub mod rag_messages;
pub mod rag_types;
mod retry;
mod sse_parser;
mod transport;
mod types;
pub mod upload_file;

// Wauldo Deploy — standalone clients for /v1/agents, /v1/memory,
// /v1/a2a. Keep separate from HttpClient so they don't depend on
// Guard/http_types which are undergoing pre-existing modifications.
pub mod agents;
// Audit history (read + export + right to be forgotten). Same standalone shape
// as memory and agents — no coupling to HttpClient.
pub mod history;
pub mod memory;
// Workflow Runtime — state-machine workflows (Step Functions style).
pub mod workflows;

pub use client::AgentClient;
pub use conversation::Conversation;
pub use error::{Error, RateLimitInfo, Result};
pub use http_client::{HttpClient, MAX_DOCUMENT_IDS};
pub use http_config::HttpConfig;
pub use http_types::*;
pub use mock_client::MockHttpClient;
pub use rag_access::{
    DocumentAccessResponse, RagQueryAccess, MAX_DOCUMENT_GROUPS, MAX_GROUP_CHARS, MAX_READER_GROUPS,
};
pub use rag_filters::{RagQueryFilters, MAX_TAGS, MAX_TAG_CHARS};
pub use rag_messages::{RagMessage, RagRole, MAX_MESSAGES, MAX_MESSAGE_CHARS};
pub use types::*;
pub use upload_file::{
    DocumentQuality, UploadFileOptions, UploadFileResponse, MAX_UPLOAD_FILE_SIZE,
};

// Re-export the deployed-agents + tasks surface so callers can
// `use wauldo::AgentsClient;` without reaching into `wauldo::agents`.
pub use agents::{
    A2aResponse, AgentListResponse, AgentPagination, AgentRevision, AgentRunResponse, AgentsClient,
    AgentsError, AgentsResult, ContractAttestation, ContractVerdict, ContractViolation,
    CreateAgentRequest, CreateRevisionRequest, CreateRevisionResponse, DeployedAgent, HitlResponse,
    HonestySignals, ListRevisionsResponse, RaceCandidate, RaceResult, RunOptions, ShareResponse,
    StateTransition, Task, TaskClaim, TaskDecision, TaskErrorInfo, TaskStatus, TaskVerification,
    TerminalPayload, UpdateAgentRequest, Verdict, ALREADY_FINISHED_CONDITION, DEFAULT_WAIT_TIMEOUT,
    LONG_POLL_SECS, MAX_HITL_REASON_CHARS, MAX_WAIT_SECS, PAUSED_EXPIRED_ERROR, RETRY_STATUSES,
    RETRY_STATUSES_IDEMPOTENT, STREAM_FALLBACK_TIMEOUT, STREAM_IDLE_TIMEOUT, STREAM_LAGGED,
    TERMINAL_CONDITIONS, TERMINAL_STATE_NAMES, WITHHELD_RESULT,
};

// Re-export the workflows surface so callers can
// `use wauldo::WorkflowsClient;` without reaching into `wauldo::workflows`.
pub use workflows::{
    is_workflow_run_terminal, CreateWorkflowRequest, StartRunResponse, Workflow, WorkflowExecution,
    WorkflowListResponse, WorkflowsClient, TERMINAL_WORKFLOW_STATUSES,
};
