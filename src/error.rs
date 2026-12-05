//! Error types for Wauldo SDK

use thiserror::Error;

use crate::agents::AgentsError;

/// Retry and quota counters returned with an HTTP 429 response.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RateLimitInfo {
    /// Seconds until the caller should retry.
    pub retry_after: Option<std::time::Duration>,
    /// Maximum requests in the current rate-limit window.
    pub limit: Option<u64>,
    /// Requests remaining in the current window.
    pub remaining: Option<u64>,
    /// Unix timestamp at which the rate limit resets.
    pub reset_at: Option<u64>,
}

impl RateLimitInfo {
    /// Read the standard rate-limit headers and Wauldo's quota error body.
    pub fn from_response(headers: &reqwest::header::HeaderMap, body: &str) -> Self {
        let header_number = |names: &[&str]| {
            names.iter().find_map(|name| {
                headers
                    .get(*name)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.parse::<u64>().ok())
            })
        };
        let parsed = serde_json::from_str::<serde_json::Value>(body).ok();
        let error = parsed.as_ref().and_then(|value| value.get("error"));
        let details = error.and_then(|value| value.get("details"));
        let body_number = |key: &str| {
            details
                .and_then(|value| value.get(key))
                .and_then(|value| value.as_u64())
        };
        let retry_after = header_number(&["retry-after"])
            .or_else(|| {
                error
                    .and_then(|value| value.get("retry_after"))
                    .and_then(|value| value.as_u64())
            })
            .or_else(|| body_number("retry_after_seconds"))
            .or_else(|| header_number(&["ratelimit-reset"]))
            .map(std::time::Duration::from_secs);
        let limit = header_number(&["ratelimit-limit", "x-ratelimit-limit"])
            .or_else(|| body_number("limit"));
        let remaining = header_number(&["ratelimit-remaining", "x-ratelimit-remaining"])
            .or_else(|| body_number("remaining"))
            .or_else(|| {
                limit
                    .zip(body_number("current"))
                    .map(|(limit, current)| limit.saturating_sub(current))
            });
        let reset_at = header_number(&["x-ratelimit-reset"])
            .or_else(|| body_number("reset_at_unix"))
            .or_else(|| body_number("reset_at"));
        Self {
            retry_after,
            limit,
            remaining,
            reset_at,
        }
    }
}

/// Result type alias for SDK operations
pub type Result<T> = std::result::Result<T, Error>;

/// SDK error types
#[derive(Debug, Error)]
pub enum Error {
    /// Connection to MCP server failed
    #[error("Connection error: {0}")]
    Connection(String),

    /// Server returned an error response
    #[error("Server error [{code}]: {message}")]
    Server {
        code: i32,
        message: String,
        data: Option<serde_json::Value>,
    },

    /// Server returned HTTP 429 after the client's configured retries.
    #[error("Rate limit exceeded: {message}")]
    RateLimit {
        message: String,
        info: RateLimitInfo,
    },

    /// Input validation failed
    #[error("Validation error: {message}")]
    Validation {
        message: String,
        field: Option<String>,
    },

    /// Operation timed out
    #[error("Timeout: {0}")]
    Timeout(String),

    /// Tool not found
    #[error("Tool not found: {0}")]
    ToolNotFound(String),

    /// JSON serialization/deserialization error
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// IO error
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

impl Error {
    /// Create a validation error
    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation {
            message: message.into(),
            field: None,
        }
    }

    /// Create a validation error with field name
    pub fn validation_field(message: impl Into<String>, field: impl Into<String>) -> Self {
        Self::Validation {
            message: message.into(),
            field: Some(field.into()),
        }
    }

    /// Create a connection error
    pub fn connection(message: impl Into<String>) -> Self {
        Self::Connection(message.into())
    }

    /// Create a server error
    pub fn server(code: i32, message: impl Into<String>) -> Self {
        Self::Server {
            code,
            message: message.into(),
            data: None,
        }
    }
}

/// So `?` works on the agents, memory and workflows clients in a function
/// that returns [`Result`].
impl From<AgentsError> for Error {
    fn from(e: AgentsError) -> Self {
        match e {
            AgentsError::Status { status, body } => Self::Server {
                code: i32::from(status),
                message: body,
                data: None,
            },
            AgentsError::RateLimit { body, info } => Self::RateLimit {
                message: body,
                info,
            },
            AgentsError::Http(e) if e.is_timeout() => {
                Self::Timeout(format!("Request timed out: {e}"))
            }
            AgentsError::Http(e) => Self::connection(format!("Request failed: {e}")),
            AgentsError::Json(e) => Self::Json(e),
            AgentsError::InvalidInput(message) => Self::validation(message),
            e @ AgentsError::Timeout { .. } => Self::Timeout(e.to_string()),
            e @ AgentsError::BodyTooLarge(_) => Self::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                e.to_string(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Error, RateLimitInfo};
    use crate::agents::{AgentsError, TaskStatus};

    #[test]
    fn rate_limit_info_reads_additive_unix_reset_timestamp() {
        let info = RateLimitInfo::from_response(
            &reqwest::header::HeaderMap::new(),
            r#"{"error":{"details":{"reset_at":"First day of next month (UTC)","reset_at_unix":1793491200}}}"#,
        );
        assert_eq!(info.reset_at, Some(1793491200));
    }

    #[test]
    fn test_error_from_agents_status_is_server_error() {
        let e: Error = AgentsError::Status {
            status: 401,
            body: r#"{"error":"bad key"}"#.into(),
        }
        .into();
        match e {
            Error::Server { code, message, .. } => {
                assert_eq!(code, 401);
                assert_eq!(message, r#"{"error":"bad key"}"#);
            }
            other => panic!("expected Error::Server, got {other:?}"),
        }
    }

    #[test]
    fn test_error_from_agents_other_variants() {
        let timeout: Error = AgentsError::Timeout {
            task_id: "t1".into(),
            last_status: TaskStatus::Running,
            waited: std::time::Duration::from_secs(5),
        }
        .into();
        assert!(matches!(timeout, Error::Timeout(ref m) if m.contains("t1")));
        let invalid: Error = AgentsError::InvalidInput("empty input".into()).into();
        assert!(
            matches!(invalid, Error::Validation { ref message, .. } if message == "empty input")
        );
        let big: Error = AgentsError::BodyTooLarge(10).into();
        assert!(matches!(big, Error::Io(_)));
    }

    /// A stubbed 401 from the agents client reaches a `wauldo::Result` caller
    /// as `Error::Server`, with the status and the server's body.
    #[tokio::test]
    async fn test_error_agents_client_http_status_is_server_error() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/tasks/t1"))
            .respond_with(ResponseTemplate::new(401).set_body_string(r#"{"error":"bad key"}"#))
            .mount(&server)
            .await;
        async fn read(url: &str) -> crate::Result<crate::agents::Task> {
            let client = crate::agents::AgentsClient::new(url).with_max_retries(0);
            Ok(client.get_task("t1").await?)
        }
        match read(&server.uri()).await {
            Err(Error::Server { code, message, .. }) => {
                assert_eq!(code, 401);
                assert_eq!(message, r#"{"error":"bad key"}"#);
            }
            other => panic!("expected Error::Server, got {other:?}"),
        }
    }

    /// The point of the conversion: `?` on an agents call inside a function
    /// that returns `wauldo::Result`.
    #[test]
    fn test_error_question_mark_on_agents_result() {
        fn call() -> crate::Result<()> {
            let failed: crate::agents::AgentsResult<()> = Err(AgentsError::Status {
                status: 429,
                body: "slow down".into(),
            });
            failed?;
            Ok(())
        }
        assert!(matches!(call(), Err(Error::Server { code: 429, .. })));
    }
}
