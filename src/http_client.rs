//! HTTP client for Wauldo REST API (OpenAI-compatible)

use crate::agents::STREAM_CONNECT_TIMEOUT;
use crate::conversation::Conversation;
use crate::error::{Error, RateLimitInfo, Result};
use crate::http_config::{HttpConfig, STREAM_IDLE_TIMEOUT};
use crate::http_types::*;
pub use crate::rag_types::MAX_DOCUMENT_IDS;
use crate::rag_types::{check_document_ids, rag_query_body};
use crate::retry::RetryConfig;
use crate::sse_parser::{parse_sse_stream, read_final_transition};
use reqwest::header::{HeaderMap, AUTHORIZATION, CONTENT_TYPE};
use tokio::sync::mpsc;

/// HTTP client for the Wauldo REST API
#[derive(Clone)]
pub struct HttpClient {
    pub(crate) client: reqwest::Client,
    /// For `chat_stream`: no total timeout, only `STREAM_IDLE_TIMEOUT`.
    pub(crate) stream_client: reqwest::Client,
    pub(crate) base_url: String,
    managed_client_key: bool,
    pub(crate) retry_config: RetryConfig,
    pub(crate) on_request: Option<fn(&str, &str)>,
    pub(crate) on_response: Option<fn(u16, u64)>,
    pub(crate) on_error: Option<fn(&Error)>,
}

impl HttpClient {
    /// Create client with full configuration
    pub fn new(config: HttpConfig) -> Result<Self> {
        let managed_client_key =
            crate::http_config::is_managed_client_key(config.api_key.as_deref());
        let mut headers = HeaderMap::new();
        headers.insert(
            CONTENT_TYPE,
            "application/json".parse().expect("valid header"),
        );
        if let Some(key) = &config.api_key {
            let val = format!("Bearer {}", key)
                .parse()
                .map_err(|e| Error::connection(format!("Invalid API key: {}", e)))?;
            headers.insert(AUTHORIZATION, val);
        }
        for (name, value) in &config.extra_headers {
            if managed_client_key && name.eq_ignore_ascii_case("x-rapidapi-user") {
                continue;
            }
            let header_name: reqwest::header::HeaderName = name
                .parse()
                .map_err(|e| Error::connection(format!("Invalid header name '{}': {}", name, e)))?;
            let header_value = value.parse().map_err(|e| {
                Error::connection(format!("Invalid header value '{}': {}", value, e))
            })?;
            headers.insert(header_name, header_value);
        }
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(config.timeout_secs))
            .default_headers(headers.clone())
            .redirect(reqwest::redirect::Policy::none()) // the default headers would follow
            .build()
            .map_err(|e| Error::connection(format!("HTTP client error: {}", e)))?;
        // A total timeout would cut a stream that is still alive.
        let stream_client = reqwest::Client::builder()
            .connect_timeout(STREAM_CONNECT_TIMEOUT)
            .read_timeout(STREAM_IDLE_TIMEOUT)
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| Error::connection(format!("HTTP client error: {}", e)))?;
        Ok(Self {
            client,
            stream_client,
            base_url: config.base_url,
            managed_client_key,
            retry_config: RetryConfig {
                max_retries: config.max_retries,
                backoff_ms: config.retry_backoff_ms,
            },
            on_request: config.on_request,
            on_response: config.on_response,
            on_error: config.on_error,
        })
    }

    /// Create client pointing to localhost:3000
    pub fn localhost() -> Result<Self> {
        Self::new(HttpConfig::default())
    }

    /// Create client with custom base URL
    pub fn with_url(base_url: impl Into<String>) -> Result<Self> {
        Self::new(HttpConfig {
            base_url: base_url.into(),
            ..Default::default()
        })
    }

    /// List available models -- GET /v1/models
    pub async fn list_models(&self) -> Result<ModelList> {
        self.get("/v1/models").await
    }

    /// The calling account's requests this month (and today on a no-cost plan) --
    /// GET /v1/usage. Needs a Wauldo Studio API key (`wld_live_`).
    pub async fn get_usage(&self) -> Result<UsageResponse> {
        self.get("/v1/usage").await
    }

    /// This month's requests of each account of an organization -- GET /v1/org/usage.
    /// With a member account's Wauldo Studio API key (`wld_live_`), pass `None`: the
    /// server reads that account's organization. The API operator's admin credential
    /// passes `Some(org_id)` (HTTP 400 with `None`). Any other credential, or another
    /// organization's id, gets HTTP 403.
    pub async fn get_org_usage(&self, org_id: Option<&str>) -> Result<OrgUsageResponse> {
        match org_id {
            None => self.get("/v1/org/usage").await,
            Some(id) => {
                let path = format!("/v1/org/usage?org_id={}", crate::history::urlencode(id));
                self.get(&path).await
            }
        }
    }

    /// Chat completion (non-streaming) -- POST /v1/chat/completions
    pub async fn chat(&self, request: ChatRequest) -> Result<ChatResponse> {
        if request.messages.is_empty() {
            return Err(Error::validation("messages cannot be empty"));
        }
        self.chat_with_timeout(request, None).await
    }

    /// Chat completion with an optional per-request timeout override
    pub async fn chat_with_timeout(
        &self,
        request: ChatRequest,
        timeout_ms: Option<u64>,
    ) -> Result<ChatResponse> {
        crate::rag_access::check_access(request.access.as_deref())?;
        let mut req = request;
        req.stream = Some(false);
        self.post_with_timeout("/v1/chat/completions", &req, timeout_ms)
            .await
    }

    /// Chat completion with SSE streaming -- POST /v1/chat/completions
    ///
    /// The stream is not bounded by `timeout_secs`; 45 s without a byte
    /// bounds each wait instead. Response headers that take longer make this
    /// call return `Error::Timeout`; once the stream is open, a silence that
    /// long (not even a keep-alive) makes the channel yield `Error::Timeout`
    /// and close. Connecting is bounded at 10 s. Dropping the receiver closes
    /// the connection.
    pub async fn chat_stream(
        &self,
        request: ChatRequest,
    ) -> Result<mpsc::Receiver<Result<String>>> {
        crate::rag_access::check_access(request.access.as_deref())?;
        let mut req = request;
        req.stream = Some(true);
        let resp = self.open_stream("/v1/chat/completions", &req).await?;
        let (tx, rx) = mpsc::channel(32);
        tokio::spawn(async move {
            if let Err(e) = parse_sse_stream(resp, tx).await {
                tracing::error!("SSE stream error: {}", e);
            }
        });
        Ok(rx)
    }

    /// POST `body` to `path` with the streaming client and hand back the open
    /// response: connecting and the wait for headers are bounded, the body has
    /// no total timeout.
    async fn open_stream<B: serde::Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<reqwest::Response> {
        if let Some(hook) = self.on_request {
            hook("POST", path);
        }
        let url = format!("{}{}", self.base_url, path);
        let start = std::time::Instant::now();
        let resp = self
            .stream_client
            .post(&url)
            .json(body)
            .send()
            .await
            .map_err(|e| {
                let err = if e.is_timeout() {
                    Error::Timeout(format!("Request timed out: {}", e))
                } else {
                    Error::connection(format!("Request failed: {}", e))
                };
                if let Some(hook) = self.on_error {
                    hook(&err);
                }
                err
            })?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let headers = resp.headers().clone();
            let body = resp.text().await.unwrap_or_default();
            let message = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("error")?.get("message")?.as_str().map(String::from))
                .unwrap_or_else(|| body.clone());
            let err = if status == reqwest::StatusCode::TOO_MANY_REQUESTS.as_u16() {
                Error::RateLimit {
                    message,
                    info: RateLimitInfo::from_response(&headers, &body),
                }
            } else {
                Error::server(status as i32, message)
            };
            if let Some(hook) = self.on_error {
                hook(&err);
            }
            return Err(err);
        }
        if let Some(hook) = self.on_response {
            hook(status, start.elapsed().as_millis() as u64);
        }
        Ok(resp)
    }

    /// Generate embeddings -- POST /v1/embeddings
    pub async fn embeddings(
        &self,
        input: EmbeddingInput,
        model: impl Into<String>,
    ) -> Result<EmbeddingResponse> {
        if self.managed_client_key {
            return Err(Error::server(
                403,
                "POST /v1/embeddings is not available to managed client keys",
            ));
        }
        self.post(
            "/v1/embeddings",
            &EmbeddingRequest {
                input,
                model: model.into(),
            },
        )
        .await
    }

    /// Upload document for RAG -- POST /v1/upload
    pub async fn rag_upload(
        &self,
        content: impl Into<String>,
        filename: Option<String>,
    ) -> Result<RagUploadResponse> {
        self.rag_upload_with_timeout(content, filename, None).await
    }

    /// Upload document for RAG with an optional per-request timeout override
    pub async fn rag_upload_with_timeout(
        &self,
        content: impl Into<String>,
        filename: Option<String>,
        timeout_ms: Option<u64>,
    ) -> Result<RagUploadResponse> {
        self.rag_upload_with_options(
            content,
            filename,
            RagUploadOptions {
                timeout_ms,
                ..Default::default()
            },
        )
        .await
    }

    /// Upload document for RAG with options: the PII policy
    /// ([`PiiPolicy::Keep`] stores contact details as sent) and a timeout.
    ///
    /// The request is 10 MB at most, counted in UTF-8 bytes with the file
    /// name: a larger one is refused with [`Error::Validation`] before
    /// sending (this applies to [`Self::rag_upload`] too).
    pub async fn rag_upload_with_options(
        &self,
        content: impl Into<String>,
        filename: Option<String>,
        options: RagUploadOptions,
    ) -> Result<RagUploadResponse> {
        let tags = options.tags.filter(|t| !t.is_empty());
        if let Some(tags) = &tags {
            crate::rag_filters::check_tags(tags, "tags")?;
        }
        let access_groups = options.access_groups.filter(|g| !g.is_empty());
        if let Some(groups) = &access_groups {
            crate::rag_access::check_access_groups(groups)?;
        }
        let source_url = options.source_url.filter(|s| !s.trim().is_empty());
        let metadata = (tags.is_some() || access_groups.is_some() || source_url.is_some())
            .then_some(RagUploadMetadata {
                tags,
                access_groups,
                source_url,
            });
        let body = RagUploadBody {
            content: content.into(),
            filename,
            pii_policy: options.pii_policy,
            metadata,
        };
        crate::upload_file::check_text_upload_size(&body)?;
        self.post_with_timeout("/v1/upload", &body, options.timeout_ms)
            .await
    }

    /// Query RAG -- POST /v1/query
    pub async fn rag_query(
        &self,
        query: impl Into<String>,
        top_k: Option<usize>,
    ) -> Result<RagQueryResponse> {
        let options = RagQueryOptions {
            top_k,
            ..Default::default()
        };
        self.rag_query_with_options(query, options).await
    }

    /// Query RAG with `debug` set; see [`RagQueryOptions::debug`] for what the
    /// server does with it.
    pub async fn rag_query_debug(
        &self,
        query: impl Into<String>,
        top_k: Option<usize>,
    ) -> Result<RagQueryResponse> {
        let options = RagQueryOptions {
            top_k,
            debug: true,
            ..Default::default()
        };
        self.rag_query_with_options(query, options).await
    }

    /// Query RAG with every option -- POST /v1/query: `top_k`, `debug`,
    /// `quality_mode` (`"fast"`, `"balanced"` or `"premium"`) and
    /// `document_ids`. An empty `document_ids`, or one naming more than
    /// [`MAX_DOCUMENT_IDS`] documents, is an `Error::Validation` before any
    /// request: leave it `None` to ask every document. So are `messages`
    /// over the limits of [`crate::rag_messages`], and `filters` that are
    /// empty or carry tags over [`crate::rag_filters`]'s limits, and an
    /// `access` over [`crate::rag_access`]'s.
    pub async fn rag_query_with_options(
        &self,
        query: impl Into<String>,
        options: RagQueryOptions,
    ) -> Result<RagQueryResponse> {
        check_document_ids(options.document_ids.as_deref())?;
        crate::rag_messages::check_messages(options.messages.as_deref())?;
        crate::rag_filters::check_filters(options.filters.as_ref())?;
        crate::rag_access::check_access(options.access.as_deref())?;
        self.post("/v1/query", &rag_query_body(query.into(), options))
            .await
    }

    /// Execute orchestrator (best agent) -- POST /v1/orchestrator/execute
    pub async fn orchestrate(&self, prompt: impl Into<String>) -> Result<OrchestratorResponse> {
        self.post(
            "/v1/orchestrator/execute",
            &OrchestratorRequest {
                prompt: prompt.into(),
            },
        )
        .await
    }

    /// Execute parallel swarm (all specialists) -- POST /v1/orchestrator/parallel
    ///
    /// The route answers a stream of state transitions (SSE): this reads it to
    /// its terminal event and returns the run's output. `Error::Server` when
    /// the run fails or the stream is cut before its result.
    pub async fn orchestrate_parallel(
        &self,
        prompt: impl Into<String>,
    ) -> Result<OrchestratorResponse> {
        let request = OrchestratorRequest {
            prompt: prompt.into(),
        };
        let resp = self
            .open_stream("/v1/orchestrator/parallel", &request)
            .await?;
        let final_output = read_final_transition(resp).await?;
        Ok(OrchestratorResponse {
            final_output,
            ..Default::default()
        })
    }

    /// Verify text claims against source context -- POST /v1/fact-check
    ///
    /// Guard is a hallucination firewall: checks whether LLM output is
    /// supported by source documents, and flags the claims the sources do not support.
    /// The server rejects a `text` over 64 KB or a `source_context` over 1 MiB with 400.
    ///
    /// When `query` is provided, the response carries a `relevance` block
    /// scoring how well `text` addresses the question — fully decoupled from
    /// the factual verdict (verified + off_topic is a valid combination).
    /// `relevance_mode`: only `"fast"` (embedding cosine) is currently
    /// supported server-side; requires `query`.
    ///
    /// # Example
    /// ```no_run
    /// # async fn example() -> wauldo::Result<()> {
    /// # let client = wauldo::HttpClient::localhost()?;
    /// let result = client.guard(
    ///     "Returns accepted within 60 days",
    ///     "Our return policy: 14 days.",
    ///     None,
    ///     Some("What is the return window?"),
    ///     None,
    /// ).await?;
    /// if result.is_blocked() {
    ///     println!("Hallucination caught: {:?}", result.claims[0].reason);
    /// }
    /// if let Some(relevance) = &result.relevance {
    ///     println!("Relevance: {} ({:.2})", relevance.verdict, relevance.score);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn fact_check(
        &self,
        text: impl Into<String>,
        source_context: impl Into<String>,
        mode: Option<&str>,
        query: Option<&str>,
        relevance_mode: Option<&str>,
    ) -> Result<GuardResponse> {
        let text = text.into();
        let source_context = source_context.into();
        if text.is_empty() {
            return Err(Error::validation_field("text cannot be empty", "text"));
        }
        if source_context.is_empty() {
            return Err(Error::validation_field(
                "source_context is required for verification",
                "source_context",
            ));
        }
        if let Some(m) = mode {
            if !matches!(m, "lexical" | "hybrid" | "semantic") {
                return Err(Error::validation_field(
                    "mode must be one of: lexical, hybrid, semantic",
                    "mode",
                ));
            }
        }
        if relevance_mode.is_some() && query.is_none() {
            return Err(Error::validation_field(
                "relevance_mode requires query to be provided",
                "relevance_mode",
            ));
        }
        self.post(
            "/v1/fact-check",
            &GuardRequest {
                text,
                source_context,
                mode: mode.map(|m| m.to_string()),
                query: query.map(|q| q.to_string()),
                relevance_mode: relevance_mode.map(|r| r.to_string()),
            },
        )
        .await
    }

    /// Alias for [`HttpClient::fact_check`], kept for parity with the other
    /// SDKs (all expose `guard`).
    pub async fn guard(
        &self,
        text: impl Into<String>,
        source_context: impl Into<String>,
        mode: Option<&str>,
        query: Option<&str>,
        relevance_mode: Option<&str>,
    ) -> Result<GuardResponse> {
        self.fact_check(text, source_context, mode, query, relevance_mode)
            .await
    }

    /// Validate inline citations against sources -- POST /v1/verify
    pub async fn verify_citation(
        &self,
        text: impl Into<String>,
        sources: Option<Vec<SourceChunk>>,
        threshold: Option<f64>,
    ) -> Result<VerifyCitationResponse> {
        self.post(
            "/v1/verify",
            &VerifyCitationRequest {
                text: text.into(),
                sources,
                threshold,
            },
        )
        .await
    }

    /// Create a stateful conversation helper using this client
    pub fn conversation(&self) -> Conversation {
        Conversation::new(self.clone())
    }

    /// Upload text into RAG and immediately query it -- convenience one-shot
    pub async fn rag_ask(&self, question: &str, text: &str) -> Result<String> {
        self.rag_upload(text, None).await?;
        Ok(self.rag_query(question, None).await?.answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> HttpClient {
        HttpClient::new(HttpConfig::new("http://localhost:3000").with_api_key("k")).unwrap()
    }

    #[tokio::test]
    async fn managed_client_key_rejects_embeddings_before_network_io() {
        let client =
            HttpClient::new(HttpConfig::new("http://127.0.0.1:1").with_api_key("wld_live_test"))
                .unwrap();
        let error = client
            .embeddings(EmbeddingInput::Single("hello".into()), "model")
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Server { code: 403, .. }));
    }

    #[tokio::test]
    async fn rag_query_with_options_sends_quality_mode_and_debug() {
        use wiremock::matchers::{body_json, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/query"))
            .and(body_json(serde_json::json!({
                "query": "What are the payment terms?",
                "top_k": 3,
                "debug": true,
                "quality_mode": "premium",
            })))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"answer": "30 days", "sources": []})),
            )
            .expect(1)
            .mount(&server)
            .await;
        let client = HttpClient::new(HttpConfig::new(server.uri())).unwrap();
        let options = RagQueryOptions {
            top_k: Some(3),
            debug: true,
            quality_mode: Some("premium".into()),
            ..Default::default()
        };
        let resp = client
            .rag_query_with_options("What are the payment terms?", options)
            .await
            .expect("query");
        assert_eq!(resp.answer, "30 days");
    }

    #[test]
    fn rag_query_body_leaves_unset_options_out() {
        let body = rag_query_body("q".into(), RagQueryOptions::default());
        let json = serde_json::to_value(&body).expect("serializes");
        assert_eq!(json, serde_json::json!({"query": "q"}));
    }

    #[tokio::test]
    async fn rag_query_sends_document_ids_and_reads_the_echo() {
        use wiremock::matchers::{body_partial_json, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/query"))
            .and(body_partial_json(
                serde_json::json!({"document_ids": ["t::a"]}),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "answer": "a", "sources": [],
                "audit": {"confidence": 0.9, "retrieval_path": "hybrid",
                    "sources_evaluated": 1, "sources_used": 1, "best_score": 0.9,
                    "grounded": true, "confidence_label": "high", "model": "m",
                    "latency_ms": 5, "document_ids": ["t::a"]},
            })))
            .expect(1)
            .mount(&server)
            .await;
        let client = HttpClient::new(HttpConfig::new(server.uri())).unwrap();
        let options = RagQueryOptions {
            document_ids: Some(vec!["t::a".into()]),
            ..Default::default()
        };
        let resp = client
            .rag_query_with_options("q", options)
            .await
            .expect("query");
        let echo = resp.audit.and_then(|a| a.document_ids);
        assert_eq!(echo, Some(vec!["t::a".to_string()]));
    }

    #[tokio::test]
    async fn rag_query_sends_messages_and_reads_the_rewrite() {
        use wiremock::matchers::{body_partial_json, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/query"))
            .and(body_partial_json(serde_json::json!({"messages": [
                {"role": "user", "content": "How much is Starter?"},
                {"role": "assistant", "content": "9 euros."},
            ]})))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "answer": "a", "sources": [],
                "audit": {"confidence": 0.9, "retrieval_path": "hybrid",
                    "sources_evaluated": 1, "sources_used": 1, "best_score": 0.9,
                    "grounded": true, "confidence_label": "high", "model": "m",
                    "latency_ms": 5, "standalone_query": "How much is the Pro plan?"},
            })))
            .expect(1)
            .mount(&server)
            .await;
        let client = HttpClient::new(HttpConfig::new(server.uri())).unwrap();
        let options = RagQueryOptions {
            messages: Some(vec![
                crate::RagMessage::user("How much is Starter?"),
                crate::RagMessage::assistant("9 euros."),
            ]),
            ..Default::default()
        };
        let resp = client
            .rag_query_with_options("And Pro?", options)
            .await
            .expect("query");
        let rewrite = resp.audit.and_then(|a| a.standalone_query);
        assert_eq!(rewrite.as_deref(), Some("How much is the Pro plan?"));
    }

    #[tokio::test]
    async fn rag_query_sends_filters_and_reads_the_match_count() {
        use wiremock::matchers::{body_partial_json, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/query"))
            .and(body_partial_json(serde_json::json!({"filters": {
                "tags": ["rh"], "indexed_from": "2025-01-01",
            }})))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "answer": "a", "sources": [],
                "audit": {"confidence": 0.9, "retrieval_path": "hybrid",
                    "sources_evaluated": 1, "sources_used": 1, "best_score": 0.9,
                    "grounded": true, "confidence_label": "high", "model": "m",
                    "latency_ms": 5, "documents_matched": 2},
            })))
            .expect(1)
            .mount(&server)
            .await;
        let client = HttpClient::new(HttpConfig::new(server.uri())).unwrap();
        let options = RagQueryOptions {
            filters: Some(crate::RagQueryFilters {
                tags: Some(vec!["rh".into()]),
                indexed_from: Some("2025-01-01".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let resp = client
            .rag_query_with_options("q", options)
            .await
            .expect("query");
        assert_eq!(resp.audit.and_then(|a| a.documents_matched), Some(2));
    }

    #[tokio::test]
    async fn rag_query_refuses_an_empty_filter_before_sending() {
        let client = HttpClient::new(HttpConfig::new("http://127.0.0.1:1")).unwrap();
        let options = RagQueryOptions {
            filters: Some(crate::RagQueryFilters::default()),
            ..Default::default()
        };
        let err = client
            .rag_query_with_options("q", options)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Validation { .. }), "{err:?}");
    }

    #[tokio::test]
    async fn rag_upload_sends_tags_in_metadata_only_when_given() {
        use wiremock::matchers::{body_json, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let reply = serde_json::json!({"document_id": "d", "chunks_count": 1});
        Mock::given(method("POST"))
            .and(path("/v1/upload"))
            .and(body_json(serde_json::json!({
                "content": "x", "metadata": {"tags": ["RH"]},
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply.clone()))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/v1/upload"))
            .and(body_json(serde_json::json!({"content": "y"})))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply))
            .expect(1)
            .mount(&server)
            .await;
        let client = HttpClient::new(HttpConfig::new(server.uri())).unwrap();
        let tagged = RagUploadOptions {
            tags: Some(vec!["RH".into()]),
            ..Default::default()
        };
        client
            .rag_upload_with_options("x", None, tagged)
            .await
            .expect("tagged upload");
        let untagged = RagUploadOptions {
            tags: Some(Vec::new()),
            ..Default::default()
        };
        client
            .rag_upload_with_options("y", None, untagged)
            .await
            .expect("untagged upload");
    }

    #[tokio::test]
    async fn rag_upload_sends_the_source_of_the_text_and_leaves_a_blank_one_out() {
        use wiremock::matchers::{body_json, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let reply = serde_json::json!({"document_id": "d", "chunks_count": 1});
        for body in [
            serde_json::json!({"content": "x", "metadata": {"source_url": "https://example.com/refunds"}}),
            serde_json::json!({"content": "y"}),
        ] {
            Mock::given(method("POST"))
                .and(path("/v1/upload"))
                .and(body_json(body))
                .respond_with(ResponseTemplate::new(200).set_body_json(reply.clone()))
                .expect(1)
                .mount(&server)
                .await;
        }
        let client = HttpClient::new(HttpConfig::new(server.uri())).unwrap();
        for (content, source) in [("x", "https://example.com/refunds"), ("y", "  ")] {
            let options = RagUploadOptions {
                source_url: Some(source.into()),
                ..Default::default()
            };
            client
                .rag_upload_with_options(content, None, options)
                .await
                .expect("upload");
        }
    }

    #[tokio::test]
    async fn rag_query_bad_messages_are_refused_before_sending() {
        let options = RagQueryOptions {
            messages: Some(vec![crate::RagMessage::user("hi"); crate::MAX_MESSAGES + 1]),
            ..Default::default()
        };
        let err = HttpClient::new(HttpConfig::new("http://127.0.0.1:1"))
            .unwrap()
            .rag_query_with_options("q", options)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Validation { .. }), "got {err:?}");
    }

    #[tokio::test]
    async fn rag_query_bad_document_ids_are_refused_before_sending() {
        let many: Vec<String> = (0..=MAX_DOCUMENT_IDS).map(|i| format!("t::{i}")).collect();
        for ids in [vec![], many] {
            let options = RagQueryOptions {
                document_ids: Some(ids),
                ..Default::default()
            };
            // Port 1: a request that went out would be a connection error.
            let err = HttpClient::new(HttpConfig::new("http://127.0.0.1:1"))
                .unwrap()
                .rag_query_with_options("q", options)
                .await
                .unwrap_err();
            assert!(matches!(err, Error::Validation { .. }), "got {err:?}");
        }
    }

    #[tokio::test]
    async fn fact_check_empty_source_context_is_validation_error() {
        // Validation fires before any network call.
        let err = client()
            .fact_check("Some claim.", "", None, None, None)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Validation { .. }), "got {err:?}");
    }

    #[tokio::test]
    async fn fact_check_invalid_mode_is_validation_error() {
        let err = client()
            .fact_check("Some claim.", "ctx", Some("banana"), None, None)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Validation { .. }), "got {err:?}");
    }

    #[tokio::test]
    async fn fact_check_relevance_mode_without_query_is_validation_error() {
        let err = client()
            .fact_check("Some claim.", "ctx", None, None, Some("fast"))
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Validation { .. }), "got {err:?}");
    }

    #[test]
    fn guard_request_omits_relevance_fields_when_none() {
        let req = GuardRequest {
            text: "claim".into(),
            source_context: "ctx".into(),
            mode: None,
            query: None,
            relevance_mode: None,
        };
        let json = serde_json::to_value(&req).unwrap();
        assert!(json.get("query").is_none());
        assert!(json.get("relevance_mode").is_none());
    }
}
