//! SSE stream parser for chat completion streaming

use crate::error::{Error, Result};
use crate::http_config::STREAM_IDLE_TIMEOUT;
use crate::http_types::ChatChunk;
use tokio::sync::mpsc;

/// Parse SSE stream and send content chunks through channel
pub async fn parse_sse_stream(
    resp: reqwest::Response,
    tx: mpsc::Sender<Result<String>>,
) -> Result<()> {
    use futures_util::StreamExt;
    let mut stream = resp.bytes_stream();
    let mut buf = Vec::<u8>::new();
    loop {
        // The caller dropped the receiver: stop reading and release the
        // connection now. Keep-alives never reach `tx`, and the stream has
        // no total timeout, so nothing else would notice.
        let next = tokio::select! {
            _ = tx.closed() => return Ok(()),
            next = stream.next() => next,
        };
        let Some(chunk) = next else { break };
        match chunk {
            Ok(bytes) => {
                buf.extend_from_slice(&bytes);
                if process_byte_buffer(&mut buf, &tx).await? {
                    return Ok(());
                }
            }
            Err(e) => {
                // Best-effort send; receiver may already be dropped
                let _ = tx.send(Err(read_error(&e))).await;
                return Err(read_error(&e));
            }
        }
    }
    Ok(())
}

/// One state-transition event of an orchestrator stream: the run's output on
/// the terminal `Done`, an error on the terminal `Error`, `None` for progress.
pub(crate) fn transition_result(data: &str) -> Result<Option<String>> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(data) else {
        let head: String = data.chars().take(100).collect();
        tracing::warn!("Malformed SSE event skipped: {}", head);
        return Ok(None);
    };
    let text = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };
    match value.get("state_name").and_then(|s| s.as_str()) {
        Some("Done") => Ok(Some(text("raw_output"))),
        Some("Error") => {
            let message = [text("raw_output"), text("condition")]
                .into_iter()
                .find(|m| !m.is_empty())
                .unwrap_or_else(|| "The orchestrator run failed".to_string());
            Err(Error::Server {
                code: 0,
                message,
                data: Some(value.clone()),
            })
        }
        _ => Ok(None),
    }
}

/// Read an orchestrator stream to its terminal event and return the run's
/// output. A stream that ends without `Done` or `Error` was cut: an error,
/// not an empty result.
pub(crate) async fn read_final_transition(resp: reqwest::Response) -> Result<String> {
    use futures_util::StreamExt;
    let mut stream = resp.bytes_stream();
    let mut buf = Vec::<u8>::new();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| read_error(&e))?;
        buf.extend_from_slice(&bytes);
        while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&line_bytes);
            if let Some(data) = line.trim().strip_prefix("data:") {
                if let Some(output) = transition_result(data.trim_start())? {
                    return Ok(output);
                }
            }
        }
    }
    Err(Error::server(
        0,
        "The orchestrator stream ended before its result arrived",
    ))
}

/// A failed read of the stream. A timeout is the idle timeout: the stream
/// has none in total, so it means the server went silent.
fn read_error(e: &reqwest::Error) -> Error {
    if e.is_timeout() {
        Error::Timeout(format!(
            "no data on the stream for {}s, not even a keep-alive: {}",
            STREAM_IDLE_TIMEOUT.as_secs(),
            e
        ))
    } else {
        Error::connection(e.to_string())
    }
}

/// An in-band stream error: `data: {"error": {"message": ..., "type": ...}}`,
/// how OpenAI-compatible servers report a failure after the stream started.
/// Reading it as an ordinary chunk would end the stream as an empty success.
/// `code` is 0: the HTTP status was already 200 when the failure arrived.
fn stream_error(value: &serde_json::Value) -> Option<Error> {
    let error = value.get("error").filter(|e| is_truthy(e))?;
    let message = error
        .get("message")
        .and_then(|m| m.as_str())
        .filter(|m| !m.is_empty())
        .unwrap_or("An error occurred during streaming")
        .to_string();
    Some(Error::Server {
        code: 0,
        message,
        data: Some(error.clone()),
    })
}

/// Python truthiness, as openai-python's `data.get("error")` applies it: null,
/// false, 0, "" and an empty array or object mean "no error".
fn is_truthy(v: &serde_json::Value) -> bool {
    use serde_json::Value;
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Process buffered bytes, decoding complete lines and extracting SSE deltas.
/// Returns `true` when [DONE] is received.
async fn process_byte_buffer(buf: &mut Vec<u8>, tx: &mpsc::Sender<Result<String>>) -> Result<bool> {
    while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
        let line_bytes = buf[..pos].to_vec();
        buf.drain(..=pos);
        let line = match String::from_utf8(line_bytes) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("Non-UTF8 SSE line skipped: {}", e);
                continue;
            }
        };
        let trimmed = line.trim();
        if let Some(data) = trimmed.strip_prefix("data: ") {
            if data == "[DONE]" {
                return Ok(true);
            }
            let value = match serde_json::from_str::<serde_json::Value>(data) {
                Ok(v) => v,
                Err(_) => {
                    tracing::warn!("Malformed SSE chunk skipped: {}", data);
                    continue;
                }
            };
            if let Some(err) = stream_error(&value) {
                // Best-effort send; receiver may already be dropped
                let _ = tx.send(Err(err)).await;
                return Ok(true);
            }
            match serde_json::from_value::<ChatChunk>(value) {
                Ok(chunk) => {
                    if let Some(choice) = chunk.choices.first() {
                        if let Some(content) = &choice.delta.content {
                            if tx.send(Ok(content.clone())).await.is_err() {
                                return Ok(true);
                            }
                        }
                    }
                }
                Err(_) => {
                    tracing::warn!("Malformed SSE chunk skipped: {}", data);
                }
            }
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn parse(sse: &str) -> Vec<Result<String>> {
        let (tx, mut rx) = mpsc::channel(32);
        let mut buf = sse.as_bytes().to_vec();
        process_byte_buffer(&mut buf, &tx)
            .await
            .expect("parser runs");
        drop(tx);
        let mut out = Vec::new();
        while let Some(item) = rx.recv().await {
            out.push(item);
        }
        out
    }

    #[tokio::test]
    async fn test_sse_in_band_error_is_an_error_not_an_empty_success() {
        let out = parse(concat!(
            "data: {\"id\":\"c1\",\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n",
            "data: {\"error\":{\"message\":\"Internal processing error (trace: t1)\",\"type\":\"server_error\"}}\n\n",
            "data: {\"id\":\"c1\",\"choices\":[{\"delta\":{\"content\":\"ignored\"}}]}\n\n",
        ))
        .await;
        assert_eq!(out.len(), 1, "stops at the error: {out:?}");
        match &out[0] {
            Err(Error::Server { message, data, .. }) => {
                assert_eq!(message, "Internal processing error (trace: t1)");
                assert_eq!(
                    data.as_ref().map(|d| d["type"].clone()),
                    Some("server_error".into())
                );
            }
            other => panic!("expected Error::Server, got {other:?}"),
        }
    }

    #[test]
    fn test_sse_falsy_error_field_is_not_an_error() {
        for v in [
            serde_json::json!({"error": null}),
            serde_json::json!({"error": false}),
            serde_json::json!({"error": {}}),
            serde_json::json!({"error": ""}),
            serde_json::json!({"error": 0}),
        ] {
            assert!(stream_error(&v).is_none(), "{v}");
        }
    }

    #[test]
    fn test_sse_transition_done_carries_the_output_and_error_fails() {
        let done =
            r#"{"state_name":"Done","condition":"ok","raw_output":"the answer","success":true}"#;
        assert_eq!(
            transition_result(done).expect("done"),
            Some("the answer".to_string())
        );
        let progress = r#"{"state_name":"CacheCheck","condition":"checking","raw_output":"x"}"#;
        assert_eq!(transition_result(progress).expect("progress"), None);
        assert_eq!(transition_result("not json").expect("skipped"), None);
        let failed =
            r#"{"state_name":"Error","condition":"failed","raw_output":"all providers failed"}"#;
        match transition_result(failed) {
            Err(Error::Server { message, .. }) => assert_eq!(message, "all providers failed"),
            other => panic!("expected Error::Server, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_sse_content_chunks_still_stream() {
        let out = parse(concat!(
            "data: {\"id\":\"c1\",\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n",
            "data: {\"id\":\"c1\",\"choices\":[{\"delta\":{\"content\":\" world\"}}]}\n\n",
            "data: [DONE]\n\n",
        ))
        .await;
        let text: Vec<String> = out.into_iter().map(|r| r.expect("content")).collect();
        assert_eq!(text, vec!["Hello".to_string(), " world".to_string()]);
    }
}
