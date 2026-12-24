# Changelog

All notable changes to the Wauldo Rust SDK.

## [0.23.0] - 2026-12-24

### Added
- `UpdateAgentRequest::name` renames an agent, which keeps its id. A name another agent of the account holds is refused (HTTP 409). An older server ignores it: compare the `name` of the returned agent.

### Breaking
- `UpdateAgentRequest` gains the public field `name`: a struct literal of it must add it (`None` to keep the name), or end with `..Default::default()`.

## [0.22.0] - 2026-12-24

### Added
- `RagUploadOptions::source_url` (`Option<String>`): where a text comes from, a URL or any reference. Answers cite the document's passages under it, in place of the file name. Blank: not sent. `upload_file` does not take it.
- Responses keep more of what the server sends: `RagUploadResponse::indexed_at`, `content_type` and `trace_id` (and `quality`, which a text upload leaves `None`); `OrchestratorResponse::journal` (the run's record, a `serde_json::Value`), `result_reuse_hit`, `semantic_cache_hit`, `model_tier` and `prompt_tokens`; `DeployedAgent::custom_preset_json`, `head_rev` and `active_rev`; `StateTransition::model`, `temperature`, `seed` and `tool_calls` (the tool calls of a state, as `serde_json::Value`). `None`, 0 or empty from an older server. Until now these fields were dropped.
- `RagAuditInfo::sources_conflicts` (`Option<Vec<SourcesConflict>>`): passages that contradict each other on what the answer states, one entry per answer sentence (`statement`, `evidence`, `conflicting_evidence`). Two sentences to read, not a ruling. `None` when none was found.
- `RagAuditInfo::reading_method`, `degraded`, `degradation_reason` (`Option`): how `confidence` was read, and whether a configured reader was missing. `None` from older servers and on a greeting; unknown values are kept as strings.
- `ChatRequest::max_completion_tokens`: OpenAI's newer name for `max_tokens`. The server now applies `max_tokens`, `temperature`, `top_p` and `stop` to every chat answer, and refuses a value out of bounds (400).
- Fact-check responses keep what the server sends beside the verdict: `GuardClaim::conflicting_evidence` and `::caveat`, `GuardResponse::support_check_warning`. They were dropped.
- `RagAuditInfo` has `hierarchical`, `compression_ratio`, `parent_fallback`, `routing` (`RoutingInfo`, `ProviderFallback`), `entity_coverage` (`EntityCoverage`), `fast_path` and `answer_generated`; `RagQueryResponse` has `retrieval_mode` and `trace_id`. All optional; they were dropped.
- `ChatRequest::access` with `ChatRequest::with_access(groups)` (`chat`, `chat_with_timeout`, `chat_stream`) and `RunOptions::access` (`run_with_options`, `run_and_wait`): the groups of the person asking, sent as `{"groups": [...]}`; the answer draws on, and is checked against, only the documents without groups and those allowing one of these. Malformed groups are an `Error::Validation` (`AgentsError::InvalidInput` on a run) before any request.
- `RagUploadOptions::access_groups` and `UploadFileOptions::access_groups` (`Option<Vec<String>>`): the groups allowed to read the document (at most `MAX_DOCUMENT_GROUPS` of `MAX_GROUP_CHARS` characters, no comma). `HttpClient::set_document_access(document_id, groups)` replaces them later (empty: every question reads it) and returns `DocumentAccessResponse`; `MockHttpClient` has it too. `RagQueryOptions::access` (`Option<Vec<String>>`) reads only the documents without groups and those allowing one of the groups of the person asking (at most `MAX_READER_GROUPS`; `Some(vec![])`: a person in no group); `RagAuditInfo::documents_matched` counts the documents left. Groups over the limits are an `Error::Validation` before any request.
- `UploadFileResponse::content_type` can read `"spreadsheet"` (XLSX, XLSM, XLS) or `"pptx"`: `upload_file` now indexes those files.
- `RagUploadOptions::tags` and `UploadFileOptions::tags` (`Option<Vec<String>>`): the document's tags (at most `MAX_TAGS` of `MAX_TAG_CHARS` characters, no comma). `RagQueryOptions::filters` (`Option<RagQueryFilters>`, with `tags`, `indexed_from`, `indexed_before`, each date RFC 3339 or `YYYY-MM-DD`) searches only the documents carrying one of the tags, first indexed in the range; `RagAuditInfo::documents_matched` counts the documents selected. An empty filter, an empty part of one, or tags over the limits are an `Error::Validation` before any request.
- `RagQueryOptions::messages` (`Option<Vec<RagMessage>>`, with `RagMessage::user` / `RagMessage::assistant` and `RagRole`): the conversation before a follow-up question, oldest first (at most `MAX_MESSAGES` messages of `MAX_MESSAGE_CHARS` characters). The server rewrites the question to stand alone, then searches and answers that rewrite; `RagAuditInfo::standalone_query` shows the rewrite, `None` when the question was used as asked. Messages over the limits are an `Error::Validation` before any request.
- `TaskErrorInfo::INPUT_REFUSED` (`input_refused`), in `TaskErrorInfo::KNOWN_CODES`: a failed task whose input the model provider's content filter refused. Rephrase it; the request still counts against your quota.
- `TaskErrorInfo::SOURCES_UNAVAILABLE` (`sources_unavailable`), in `TaskErrorInfo::KNOWN_CODES`: a failed task whose documents could not be read, so no answer was given. Retry later; the request does not count against your quota.
- `TaskClaim::reason` (`Option<String>`): why the sources contradict a claim of a task or agent run (`negation_conflict`, `numerical_mismatch` or `contradicted`), or disagree on it (`conflicting_sources`: one states it, another gives another value); absent on a claim they support or do not state.
- `TaskHistoryEntry::cost_known` (`bool`): whether `cost_micro_usd` is the whole cost of the run. `false`, also from a server that predates the field: the amount is a minimum, and 0 does not mean the run was free.

### Breaking
- `ChatRequest`, `RunOptions`, `RagQueryOptions`, `RagQueryRequest`, `RagAuditInfo`, `RagQueryResponse`, `GuardClaim`, `GuardResponse`, `RagUploadOptions` and `UploadFileOptions` gain public fields (`messages`, `filters`, `standalone_query`, `documents_matched`, `tags`, `access`, `access_groups`, `source_url`, the audit and fact-check fields above), as do `TaskClaim` (`reason`), `RagUploadResponse`, `OrchestratorResponse`, `DeployedAgent` and `StateTransition` (the response fields above): a struct literal of them must add these fields as `None` (0 for a revision number, an empty `Vec` for `tool_calls`), or end with `..Default::default()` where the type has it (`OrchestratorResponse` and `RagUploadResponse` now do). `TaskHistoryEntry` gains `cost_known`, a `bool`.
- A redirect answer is an error (`Error::Server`, `AgentsError::Status`) instead of being followed, by every client, streams included: the `tenant` header and the extra headers were sent on to the new address. Set the base URL to the final address (`https://`, no redirecting proxy path).

### Changed
- README and crate documentation: the RapidAPI option is gone. Create an API key in [Wauldo Studio](https://wauldo.com/studio/keys) and use it on `https://api.wauldo.com`. The quickstart says that agent runs need a paid plan. No code change.

### Fixed
- `WorkflowsClient::wait_for_run` gave up after 90 s by default while the server lets a run go on for 180 s: a slower run was reported as timed out. The default is now 200 s.
- A 200 response that is not the expected JSON is an `Error::Server` in every case; it panicked when byte 200 of the body fell inside a multi-byte character.
- The docs of `RagQueryOptions::top_k` say that the service counts a value above 10 as 10.
- The docs of `RagQueryOptions::debug` and `rag_query_debug` no longer promise details this SDK does not return: the retrieval funnel is in `audit`.

## [0.21.0] - 2026-12-07

### Added
- `DocumentQuality::issues` (`Option<Vec<String>>`): extraction defects the server found in an uploaded file's text, `"fragmented"` (words broken into single letters) or `"garbled"` (characters lost or misread). `Some(vec![])` means none was found; `None`, from a server that predates the field, means unknown, never "no defect".

### Changed
- `DocumentQuality::label` is documented as the server now computes it: `"low"` when `issues` names a defect, `"high"` otherwise (`"medium"` only from an older server). `score` describes the shape of the text, not extraction fidelity.

### Breaking
- `DocumentQuality` gains a public field, `issues`: a struct literal of it must add `issues: None`.

### Fixed
- `HttpClient::orchestrate_parallel` reads the event stream `/v1/orchestrator/parallel` answers and returns the run's output; it used to parse that stream as one JSON document and fail on every call. A failed run or a stream cut before its result is an `Error::Server`.
- `MockHttpClient::embeddings` reports `model: "wauldo-lexical-hash-v1"`, like the server, instead of echoing the requested model.

## [0.20.0] - 2026-12-07

### Added
- `RagQueryOptions::document_ids` for `rag_query_with_options`: ask only these documents (at most `MAX_DOCUMENT_IDS`, 100); `RagAuditInfo::document_ids` echoes them, `None` from a server that predates the filter (it searched every document). An empty list is an `Error::Validation`.
- `HttpClient::get_org_usage(org_id: Option<&str>)` (`GET /v1/org/usage`), returning `OrgUsageResponse` and `OrgAccountUsage`: this month's requests of each account of an organization (`total_used`, `accounts[].used`). With a member account's Wauldo Studio API key, pass `None`; the API operator's admin credential passes `Some(org_id)`. `MockHttpClient::get_org_usage()` mirrors it.

### Breaking
- `RagQueryOptions`, `RagQueryRequest` and `RagAuditInfo` gain a public field, `document_ids`. A struct literal of `RagQueryOptions` compiles again with `..Default::default()`; one of `RagQueryRequest` or `RagAuditInfo` (as built for `MockHttpClient::with_rag_query`) must add `document_ids: None`.

## [0.19.0] - 2026-12-05

### Breaking
- A final HTTP 429 is now `Error::RateLimit` (with `RateLimitInfo`), where it was `Error::Server { code: 429, .. }`, from `HttpClient`, `MemoryClient`, `WorkflowsClient` and `HistoryClient`; `AgentsClient` returns `AgentsError::RateLimit` where it returned `AgentsError::Status { status: 429, .. }`. A `match` on the old variants no longer sees a 429: match `Error::RateLimit { .. }` or `AgentsError::RateLimit { .. }` instead. `Error` is not `#[non_exhaustive]`: an exhaustive `match` on it must also add an arm for the new variant to compile.

### Added
- `TaskErrorInfo::INPUT_TOO_LARGE` (`input_too_large`), in `TaskErrorInfo::KNOWN_CODES`: a failed task whose input every model refused as too large. Shorten the prompt or use fewer or smaller documents; retrying it unchanged fails again.
- `HttpClient::get_usage()` (`GET /v1/usage`), returning `UsageResponse`: the account's requests this month and, on the free plans, today. For a Wauldo Studio API key (`wld_live_`). `MockHttpClient::get_usage()` mirrors it.
- `RateLimitInfo` and `Error::RateLimit` for final HTTP 429 responses from `HttpClient`, `AgentsClient`, `MemoryClient`, `WorkflowsClient` and `HistoryClient`. Retry delay, request limit, remaining requests and reset time are available when the response provides them; the agents clients also expose `AgentsError::RateLimit`.
- Quota 429 responses expose `details.reset_at_unix` alongside the existing human-readable `details.reset_at`; `RateLimitInfo.reset_at` reads the Unix timestamp.

### Documentation
- Quickstart now starts with a direct API key from Wauldo Studio; RapidAPI remains documented as a legacy `HttpClient` option.

### Deprecated
- `AgentClient::reason()` and `AgentClient::reason_with_options()` (`#[deprecated]`): the MCP server has no reasoning tool (`reason_tree_of_thought`), so every call failed with a server error. They now validate their arguments and return `Error::ToolNotFound("reason_tree_of_thought")` without calling the server. Removed in the next major version; ask a model through `HttpClient::chat()` instead.

### Fixed
- `HttpClient`: a `Retry-After` longer than 30 s (a daily quota answers with the hours left until it resets) returns `Error::RateLimit` at once instead of sleeping through it inside the call; `RateLimitInfo.retry_after` says when to come back. Shorter waits are still honoured.
- `HttpClient::chat_stream`: dropping the receiver closes the connection at once. Keep-alives never reach the channel and the stream has no total timeout, so since 0.18.0 a caller that dropped the receiver while no content was coming kept the connection open until the server's next content (for as long as the server only sent keep-alives; before 0.18.0, the 120 s total timeout ended it).
- `HttpClient::chat_stream`: connecting is bounded at 10 s, like `AgentsClient::stream_task`. The 45 s bound also covers the wait for the response headers, whatever `timeout_secs` is: `chat_stream` then returns `Error::Timeout` (documented now).
- `HttpClient::upload_file`: when reading the file fails inside its worker task (a panic), the error says the read panicked or was cancelled, and no longer carries the panic's message, which could quote the file's path or content.

### Changed
- **Compatibility: Rust 1.88 or later.** `rust-version` is 1.88 (was 1.70): the latest versions of the crate's dependencies need it. Checked on a new project: it builds with Rust 1.88 and fails with 1.87. A project on an older compiler stays on 0.18.0 or pins those dependencies.

### Documentation
- The crate documentation (the docs.rs landing page) describes the clients as they are — `HttpClient`, `AgentsClient`, the memory, workflow and history clients, `MockHttpClient`, and `AgentClient` as the local MCP client — with a fact-check quick start against `api.wauldo.com`. It announced "two client interfaces" and a chat sample on localhost.
- `TaskVerification::support_score`: the score rises with the share of claims the sources support (0 when none are, up to 1 when all are). Depending on the verification path it is that share or a stricter function of it, and it is capped when the verdict is downgraded: read it with the verdict, not as a ratio.
- `TaskVerification::verification_retries`: always 0, kept for compatibility; the verification never starts a new run of the agent.
- `Verdict::InsufficientClaims`: the answer states nothing that can be checked (empty, only greetings, opinions or code, or a statement that the sources do not cover the question); it used to say "too short or empty". The server no longer lists such sentences as claims.

## [0.18.0] - 2026-11-23

The first release on crates.io since 0.16.0: it also carries the changes listed under 0.17.0 and 0.17.1, which were never published there.

### Fixed
- `HttpClient::chat_stream` is no longer cut after `timeout_secs` (120 s by default): the stream has no total timeout. One that sends nothing for 45 s, not even a keep-alive, yields `Error::Timeout` and closes. Other requests keep their timeout. `AgentsError::Http` says "(timed out)" when the request timed out.

### Added
- `AgentsClient::run_and_wait(agent_id, input, RunOptions, timeout)`: run an agent and get the settled `Task` back in one call. The server holds the response for up to `MAX_WAIT_SECS` (50 s), so a quick run comes back verified in a single round-trip; a longer one is followed with `wait_for_task`.
- `AgentsClient::run_with_options(agent_id, input, RunOptions { verification_mode, fact_check_mode, wait })` and `get_task_wait(task_id, Some(duration))`: the server holds the response until the task settles or the delay elapses (`?wait=`). `AgentRunResponse.task` carries the task when a wait was given.
- `TaskStatus::PausedForApproval`, `TaskStatus::is_settled`, `Task::is_settled`, `MAX_WAIT_SECS`, `LONG_POLL_SECS`.
- `AgentsClient::with_max_retries(n)` (default 3) and `with_retry_backoff(duration)` (default 500 ms): transient failures are retried — 429 and 503 on any call, 500/502/504 and connection failures on `GET` only, so a replayed `POST` can never run an agent twice and a replayed cancel never answers 409 for a cancel that worked. `Retry-After` is honoured (capped at 30 s), the wait otherwise doubles (capped at 8 s, with jitter); timeouts are never retried. `with_max_retries(0)` disables. `RETRY_STATUSES` and `RETRY_STATUSES_IDEMPOTENT` are exported.
- `StateTransition::is_terminal`, `StateTransition::terminal_payload` and `TerminalPayload`: the stream's last event (`TASK_COMPLETED` / `TASK_FAILED` / `TASK_CANCELLED`) carries `task_id`, `status`, `result`, `error` and `verification`, so a streaming client has nothing left to fetch.
- `AgentsClient` is `Clone`; `TaskVerification`, `TaskClaim` and `TerminalPayload` implement `Serialize`.
- `RunOptions { webhook_url, max_retries, auto_share }`: the server POSTs the task to `webhook_url` when the run completes or fails (a private or internal address is refused with a 400); `max_retries` sets the retries of the run on the server (default 3, capped at 10 — not `with_max_retries`, the client's HTTP retries); `auto_share: Some(true)` publishes the run at creation and `AgentRunResponse::share_id` / `share_url` carry the link.
- `CreateAgentRequest::custom_preset`: an inline workflow at creation, used from the agent's first run (it used to need `create` then `create_revision`).
- `pause_task`, `approve_task`, `reject_task` (optional `reason`), returning `HitlResponse { task_id, previous_status, new_status }`: pause a queued or running task for a human decision, then approve it (it is queued and runs again) or reject it (cancelled). The `reason` (at most 1000 characters, `MAX_HITL_REASON_CHARS`) is stored with the decision and listed in `Task::decisions` (`TaskDecision`), which keeps the 20 most recent decisions. A task left paused 7 days without a decision is cancelled by the server (its `error` is `PAUSED_EXPIRED_ERROR`); approving or rejecting it then answers HTTP 409.
- `resume_task(task_id)`: run a failed or cancelled task again, as a new task (`AgentRunResponse` with the new `task_id`; `agent_id` is empty). `AgentRunResponse::agent_id` defaults to empty when absent.
- `get_task_with(task_id, wait, include_journal)`: every read option of `GET /v1/tasks/:id`; `Some(false)` leaves the execution journal out of the response. `get_task` and `get_task_wait` are unchanged.
- `AgentsError::Timeout { task_id, last_status, waited }`: what `wait_for_task`, `run_and_wait` and the fallback of `stream_task` return when the wait runs out. They returned `AgentsError::InvalidInput`, the error of a malformed call. Its message says the task may still be running and how to keep waiting (`wait_for_task` again with `task_id`).
- `DEFAULT_WAIT_TIMEOUT` (360 s): a `timeout` for `wait_for_task` / `run_and_wait` that covers ordinary runs. It is not a bound on how long a run may take: for a long run, pass a larger timeout, use `stream_task`, or give the run a `webhook_url`.
- `Task::error_info()`, `TerminalPayload::error_info()` and `TaskErrorInfo::parse(error)`: a failed task's `error` (`code: message`) split into its stable `code` and its `message` (`TaskErrorInfo::KNOWN_CODES`: `invalid_preset`, `invalid_agent_config`, `rate_limited`, `timeout`, `model_unavailable`, `run_failed`, one associated constant each). An unknown code is kept as sent; an error that does not start with a code has `code: None`. `Task::error` is unchanged. `TaskErrorInfo` is re-exported at the crate root.
- `impl From<AgentsError> for wauldo::Error`: `?` works on the agents, memory and workflows clients in a function that returns `wauldo::Result`. `Status { status, body }` becomes `Error::Server { code: status, message: body }`, a timed-out request `Error::Timeout`, another transport failure `Error::Connection`, `InvalidInput` `Error::Validation`.
- The crate root re-exports the rest of the agents surface: `HitlResponse`, `TaskDecision`, `DEFAULT_WAIT_TIMEOUT`, `A2aResponse`, `ShareResponse`, `PAUSED_EXPIRED_ERROR`, `MAX_HITL_REASON_CHARS`, `RETRY_STATUSES`, `RETRY_STATUSES_IDEMPOTENT`, `STREAM_FALLBACK_TIMEOUT`, `STREAM_IDLE_TIMEOUT`, `ALREADY_FINISHED_CONDITION`, `TERMINAL_CONDITIONS`, `TERMINAL_STATE_NAMES`, `WITHHELD_RESULT` (`use wauldo::DEFAULT_WAIT_TIMEOUT;` works like `use wauldo::agents::DEFAULT_WAIT_TIMEOUT;`).
- `STREAM_LAGGED` (also at the crate root): the `state_name` of the notice the server sends when the stream fell behind the run. It is not a workflow state and not terminal: the run goes on, the terminal event still comes, and `get_task` holds the full run. `stream_task` passes it on and keeps reading.
- `HttpClient::upload_file(path, title, Option<UploadFileOptions>)` and `upload_file_bytes(data, filename, title, options)`: upload a PDF, DOCX, image or text file (`POST /v1/upload-file`, multipart, 10 MB at most for the whole request: file, file name and form fields, `MAX_UPLOAD_FILE_SIZE`), with `UploadFileOptions { pii_policy, timeout_ms }`; returns `UploadFileResponse` (with `DocumentQuality`). A missing or empty file, or one whose request would exceed the limit, is an `Error::Validation` before anything is sent. The README example now compiles against it.
- `HttpClient::rag_query_with_options(query, RagQueryOptions { top_k, debug, quality_mode })`: `quality_mode` (`"fast"`, `"balanced"`, `"premium"`) on `/v1/query`, as the Python and TypeScript SDKs already allowed. `rag_query` and `rag_query_debug` are unchanged.
- `TaskVerification::honesty_signals` (`HonestySignals`), `contract_attestation` (`ContractAttestation`, `ContractVerdict`, `ContractViolation`), `failure_reason` and `failure_stage`; `Task::share_id`, `Task::share_url` and `Task::race_result` (`RaceResult`, `RaceCandidate`). All `Option`, `None` when the server does not send them; re-exported at the crate root.

### Fixed
- `rag_upload`, `rag_upload_with_timeout` and `rag_upload_with_options` refuse a request over the 10 MB limit with `Error::Validation` before sending it, instead of letting the server refuse it. The limit counts the JSON body in UTF-8 bytes, file name included, not the characters of the text (an accented letter is two bytes).
- `cancel_task` sent `DELETE /v1/tasks/:id`, which the server maps to *deleting a finished task*: a running task could not be cancelled, and a finished one was erased. It now sends `PUT` (the server's cancel) and returns the cancelled `Task` (**BREAKING:** it used to return `()`). The old behaviour is available as `delete_task`.
- `stream_task` always ends on the terminal event. When the server has no stream for the task (404: still queued, server restarted) or the stream closes before its last event (connection cut, 30-minute limit), the task is long-polled until it settles (`STREAM_FALLBACK_TIMEOUT`, waiting out the 429/5xx/refused connections of a server restarting) and a terminal event built from it is yielded — condition `"Already finished"` (`ALREADY_FINISHED_CONDITION`), same payload, with the verification exactly as the server sent it, and `WITHHELD_RESULT` in place of the result when the stream withheld the run's output (`Task::output_withheld`) — so a loop that stops on `is_terminal` always gets the result. It used to return the 404, or end without the result. A task paused for approval ends the stream without a terminal event: approve it, then stream again.
- `stream_task` no longer shares the 120 s request timeout, which cut every stream at two minutes while the server keeps it open for thirty. The stream has a connect timeout and treats a minute without data (`STREAM_IDLE_TIMEOUT`; the server sends keep-alives far more often), or without response headers, as a cut, recovered as above.
- `StateTransition::is_terminal` also requires a terminal `condition` (`"terminal"` or `"Already finished"`, `TERMINAL_CONDITIONS`): a workflow state named `TASK_COMPLETED` no longer ends `stream_task` before the run's real terminal event.
- `Task::output_withheld`: true when the run's stream withheld its output.
- Two broken links in the API documentation (`HistoryClient`, `WorkflowsClient::update`).
- README: the install line asked for `wauldo = "0.1"`, which Cargo resolves to 0.1.1, without the agents client and most of what the README shows. It names the current minor version.

### Changed
- **BREAKING:** `AgentsError` is `#[non_exhaustive]` and gains `Timeout`: an exhaustive `match` needs a wildcard arm (once, so that later variants are not breaking), and code that matched a wait's timeout as `InvalidInput` must match `Timeout`. `CreateAgentRequest` and `RunOptions` gain fields: build them with `..Default::default()`. `Task` gains `decisions`.
- **BREAKING:** `TaskStatus` gains `PausedForApproval` (exhaustive `match`es must add an arm; the value used to fall into `Unknown`), and `wait_for_task` returns such a task (the caller has to act) instead of erroring on timeout. It also long-polls the server (`LONG_POLL_SECS`, 30 s per request) instead of sleeping `poll_interval` between polls, so the result arrives the moment it lands; the sleep remains as the fallback against a server that answers at once.
- **BREAKING:** `Verdict` gains `InsufficientClaims` (`"INSUFFICIENT_CLAIMS"`, an answer too short or empty to extract a claim to verify; it used to fall into `Unknown`): an exhaustive `match` must add an arm. `TaskVerification` and `Task` gain fields: code that builds them with a struct literal must set them.

## [0.17.1] - 2026-11-15

### Changed
- README and package metadata: the RapidAPI example now uses the RapidAPI host (a free-plan key does not work on `api.wauldo.com`), the free tier is 500 verifications/month, claims that could not be checked were removed, and benchmarks link to the public weekly page. No code change.

## [0.17.0] - 2026-11-15

### Added
- `rag_upload_with_options` with `RagUploadOptions { pii_policy, timeout_ms }` and the `PiiPolicy` enum (`Redact`, the server default, or `Keep` to store contact details as sent). `RagUploadRequest` is unchanged.

### Fixed
- `chat_stream`: a failure reported by the server mid-stream (`data: {"error": {...}}`) is now delivered on the channel as `Error::Server` (code `0`: the HTTP status was already 200) with the server's message and error body, and the stream stops. It was skipped, so the stream ended as an empty, apparently successful answer.

### Removed
- **Breaking:** `agents_md` and `mcp_json` are removed from agent create/update and from the agent type. The server never used them and now ignores them; requests that still send them are accepted unchanged.

## [0.16.0] - 2026-06-10

### Added
- `fact_check` / `guard`: optional `query` and `relevance_mode` args — when `query` is provided, the response carries a `relevance` block (`RelevanceResult`: `score`, `verdict` relevant/partial/off_topic, `rationale`) scoring how well the text answers the question, fully decoupled from the factual verdict. `relevance_warning` explains when relevance could not be computed. Only `relevance_mode = Some("fast")` is supported server-side today.

### Breaking
- `fact_check` / `guard` signatures gained two trailing `Option<&str>` parameters (`query`, `relevance_mode`). Existing callers must append `None, None`.

## [0.15.1] - 2026-06-07

### Fixed
- `fact_check`: `source_context` is now **required** (`impl Into<String>`, was `Option<String>`). The server rejects a missing context with 400, so the optional form always failed at runtime. Surfaced by a live dogfooding pass.

### Added
- Client-side validation on `fact_check` (empty `text` / `source_context`, invalid `mode`) — returns `Error::Validation` instead of a server round-trip.

## [0.15.0] - 2026-06-07

### Added
- `HttpClient::fact_check(text, source_context, mode)` — canonical name for the `/v1/fact-check` verify call, matching the `fact_check` naming used across the Python and TypeScript SDKs. `source_context` is now `Option<String>` (the server accepts a missing context).
- `HttpClient::verify_citation(text, sources, threshold)` — validate inline citations via `POST /v1/verify`. Closes the cross-SDK parity gap (was Python-only). New types `VerifyCitationResponse`, `CitationDetail`, `SourceChunk`, `VerifyCitationRequest`.

### Changed
- `guard()` is now a deprecated back-compat alias delegating to `fact_check()`.

## [0.14.0] - 2026-05-16

### Added
- `WorkflowsClient::update(workflow_id, req)` — edit a workflow in place via `PATCH /v1/workflows/:id`. Body shape is identical to `create` (reuses `CreateWorkflowRequest`). Server keeps id/tenant_id/created_at, bumps `updated_at` and the monotonic `version`. Closes the SDK-parity gap left when the PATCH endpoint shipped in monorepo commit `54d533b` without the matching SDK method.

## [0.13.0] - 2026-05-14

### Added
- `wauldo::workflows::WorkflowsClient` — six methods covering the Wauldo Workflow Runtime surface (`create`, `list`, `get`, `delete`, `start_run`, `get_run`) plus a `wait_for_run` polling helper. Mirrors the `/v1/workflows*` endpoints shipped in rev 63 (Phase 1+2 runtime: Task / Choice / Wait / Pass / Fail / Succeed state machines).
- Re-exports at the crate root: `WorkflowsClient`, `is_workflow_run_terminal`, `TERMINAL_WORKFLOW_STATUSES`, plus types `Workflow`, `CreateWorkflowRequest`, `WorkflowListResponse`, `StartRunResponse`, `WorkflowExecution`.

## [0.12.0] - 2026-05-08

### Added
- `AgentsClient::share_task(task_id)` → `AgentsResult<ShareResponse>` — publish a verified run as a public URL (`https://wauldo.com/r/<id>`). Idempotent ; free tier gets a 30-day TTL, paid tenants get `expires_at = None`.
- `AgentsClient::unshare_task(task_id)` → `AgentsResult<()>` — revoke a published run.
- `ShareResponse` struct (re-exported from crate root).

## [0.11.0] - 2026-05-05

### Added
- `AgentsClient::create_revision()`, `list_revisions()`, `get_revision()`, `set_active_revision()` — ECS-style immutable revisions for `custom_preset` agents (O(1) rollback, no LLM cost).
- Types: `AgentRevision`, `CreateRevisionRequest`, `CreateRevisionResponse`, `ListRevisionsResponse` (re-exported from crate root).

## [0.10.0] - 2026-04-30

### Added
- `src/agents.rs` and `src/memory.rs` modules — Tasks API client + agent memory bindings.
- `tests/guard_test.rs` integration test.

### Changed
- Repository URL migrated to github.com/wauldoai.
- README hero refresh + footer alignment with WAULDO_README_TEMPLATE.

## [0.8.0] - 2026-04-15

### Added
- Typed deserialisable structs for the Tasks API: `Task`, `TaskClaim`,
  `TaskVerification`, `StateTransition`, plus `Verdict` and
  `TaskStatus` `#[serde(rename_all)]` enums with `#[serde(other)]`
  fallback so new server-side variants don't break old SDK builds.
  All re-exported from the crate root.
- `AgentsClient::get_task(&str) -> Task`.
- `AgentsClient::cancel_task(&str)` (`DELETE /v1/tasks/:id`).
- `AgentsClient::wait_for_task(&str, Duration, Duration) -> Task` —
  async blocking poll helper; returns `AgentsError::InvalidInput` on
  timeout.
- `AgentsClient::stream_task(&str) -> impl Stream<Item = AgentsResult<StateTransition>>`
  — consumes the new SSE endpoint `GET /v1/tasks/:id/stream`. Built on
  `reqwest::bytes_stream` + `async_stream`, yields one typed
  `StateTransition` per server-sent frame.
- `Task::is_done()` and `TaskStatus::is_terminal()` helpers for UI
  state machines.
- `TaskVerification.message: Option<String>` — human-readable context
  for non-SAFE verdicts (e.g. explains `Verdict::Unverified` +
  `prompt_only` combo so callers don't have to decode the
  `confidence=1.0 / trust_score=0.0` discrepancy alone).

## [0.1.0] - 2026-03-16

### Added
- `HttpClient` — REST API client (OpenAI-compatible)
  - `chat()`, `chat_stream()`, `list_models()`, `embeddings()`
  - `rag_upload()`, `rag_query()`, `rag_ask()`
  - `orchestrate()`, `orchestrate_parallel()`
- `AgentClient` — MCP client (stdio JSON-RPC)
  - `reason()`, `extract_concepts()`, `plan_task()`
  - `chunk_document()`, `retrieve_context()`, `summarize()`
  - `search_knowledge()`, `add_to_knowledge()`
- `Conversation` — automatic chat history management
- `MockHttpClient` — offline testing without server
- Retry with exponential backoff (429/503/network errors)
- Structured logging via `tracing` crate
- Response validation with detailed error messages
- 30 unit tests + 22 doc tests
