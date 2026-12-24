//! Exponential backoff retry for transient HTTP errors

use crate::error::{Error, RateLimitInfo, Result};

/// Longest `Retry-After` worth waiting for inside one call. Beyond it the server is naming a
/// quota window (a daily quota answers with the time left until it resets), not a pause: the
/// error is returned at once, and its `retry_after` says when to come back.
pub const MAX_RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(30);

/// Retry configuration
#[derive(Debug, Clone, Copy)]
pub struct RetryConfig {
    pub max_retries: u32,
    pub backoff_ms: u64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            backoff_ms: 1000,
        }
    }
}

/// Execute an HTTP request with exponential backoff on transient errors
///
/// Retries on HTTP 429 (rate limit) and 503 (service unavailable), as well
/// as network-level failures. Respects the `Retry-After` header when present; one longer than
/// [`MAX_RETRY_AFTER`] returns the error at once instead of sleeping through it.
/// Non-retryable status codes (e.g. 400, 401, 404) fail immediately.
///
/// # Example
/// ```rust,no_run
/// # use wauldo::HttpClient;
/// // Retry is used internally by HttpClient; you do not call it directly.
/// let client = HttpClient::localhost().unwrap();
/// ```
pub async fn request_with_retry<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    config: &RetryConfig,
    build_request: impl Fn() -> std::result::Result<reqwest::Request, reqwest::Error>,
) -> Result<T> {
    let mut last_err = Error::connection("No attempts made");
    for attempt in 0..=config.max_retries {
        let request = build_request()
            .map_err(|e| Error::connection(format!("Build request error: {}", e)))?;
        match client.execute(request).await {
            Ok(resp) if resp.status().is_success() => {
                let status = resp.status().as_u16();
                let body = resp
                    .text()
                    .await
                    .map_err(|e| Error::connection(format!("Read body error: {}", e)))?;
                return serde_json::from_str::<T>(&body).map_err(|e| {
                    let preview: String = body.chars().take(200).collect();
                    Error::server(
                        status as i32,
                        format!("Invalid response: {} — body: {}", e, preview),
                    )
                });
            }
            Ok(resp) if is_retryable(resp.status()) => {
                let status = resp.status().as_u16();
                let retry_after = parse_retry_after(&resp);
                let response_headers = resp.headers().clone();
                let body = resp.text().await.unwrap_or_else(|e| {
                    tracing::warn!("Failed to read error body: {}", e);
                    String::new()
                });
                last_err = if status == 429 {
                    Error::RateLimit {
                        info: RateLimitInfo::from_response(&response_headers, &body),
                        message: body,
                    }
                } else {
                    Error::server(status as i32, body)
                };
                if retry_after.is_some_and(|wait| wait > MAX_RETRY_AFTER) {
                    return Err(last_err);
                }
                if attempt < config.max_retries {
                    let delay = retry_after.unwrap_or(backoff_duration(config, attempt));
                    tracing::warn!(attempt, status, ?delay, "Retrying request");
                    tokio::time::sleep(delay).await;
                }
            }
            Ok(resp) => {
                let status = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_else(|e| {
                    tracing::warn!("Failed to read error body: {}", e);
                    String::new()
                });
                return Err(Error::server(status as i32, body));
            }
            Err(e) => {
                last_err = if e.is_timeout() {
                    Error::Timeout(format!("Request timed out: {}", e))
                } else {
                    Error::connection(format!("Request failed: {}", e))
                };
                if attempt < config.max_retries {
                    let delay = backoff_duration(config, attempt);
                    tracing::warn!(attempt, %e, ?delay, "Retrying after network error");
                    tokio::time::sleep(delay).await;
                }
            }
        }
    }
    Err(last_err)
}

fn is_retryable(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 429 | 500 | 502 | 503 | 504)
}

fn backoff_duration(config: &RetryConfig, attempt: u32) -> std::time::Duration {
    std::time::Duration::from_millis(
        config
            .backoff_ms
            .saturating_mul(2u64.saturating_pow(attempt.min(20))),
    )
}

fn parse_retry_after(resp: &reqwest::Response) -> Option<std::time::Duration> {
    resp.headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .map(std::time::Duration::from_secs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    async fn call(server: &MockServer) -> Result<serde_json::Value> {
        let client = reqwest::Client::new();
        let config = RetryConfig {
            max_retries: 3,
            backoff_ms: 1,
        };
        let url = format!("{}/v1/models", server.uri());
        request_with_retry(&client, &config, || client.get(&url).build()).await
    }

    #[tokio::test]
    async fn invalid_body_cut_inside_a_character_is_an_error() {
        let server = MockServer::start().await;
        let body = format!("{}é, not JSON", "a".repeat(199)); // byte 200 is inside the é
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;
        let err = call(&server).await.expect_err("not JSON");
        assert!(err.to_string().contains("Invalid response"), "{err}");
    }

    #[tokio::test]
    async fn retry_after_beyond_the_cap_returns_the_429_at_once() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "3600"))
            .expect(1)
            .mount(&server)
            .await;
        let err = call(&server).await.unwrap_err();
        match err {
            Error::RateLimit { info, .. } => {
                assert_eq!(info.retry_after, Some(std::time::Duration::from_secs(3600)))
            }
            other => panic!("expected a rate limit, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn short_retry_after_is_waited_for_then_retried() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
            .mount(&server)
            .await;
        let body = call(&server).await.expect("second attempt");
        assert_eq!(body["ok"], true);
    }
}
