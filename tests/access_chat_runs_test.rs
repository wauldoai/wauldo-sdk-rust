//! Access groups of the person asking on a chat completion and on an agent
//! run: sent as `{"groups": [...]}`, left out when not given, refused
//! before sending when malformed.

use wauldo::{AgentsClient, ChatMessage, ChatRequest, HttpClient, HttpConfig, RunOptions};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn chat_reply() -> serde_json::Value {
    serde_json::json!({
        "id": "c", "object": "chat.completion", "created": 0, "model": "m",
        "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"}}],
        "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}
    })
}

fn request() -> ChatRequest {
    ChatRequest::new("m", vec![ChatMessage::user("q")])
}

#[tokio::test]
async fn test_chat_sends_the_groups_of_the_person_asking() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_json(serde_json::json!({
            "model": "m", "messages": [{"role": "user", "content": "q"}],
            "stream": false, "access": {"groups": ["RH"]}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(chat_reply()))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_json(serde_json::json!({
            "model": "m", "messages": [{"role": "user", "content": "q"}], "stream": false
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(chat_reply()))
        .expect(1)
        .mount(&server)
        .await;
    let client = HttpClient::new(HttpConfig::new(server.uri())).expect("client");
    client
        .chat(request().with_access(vec!["RH".into()]))
        .await
        .expect("with groups");
    client.chat(request()).await.expect("without groups");
}

#[tokio::test]
async fn test_chat_sends_the_length_sampling_and_stop_settings() {
    let server = MockServer::start().await;
    for limit in ["max_tokens", "max_completion_tokens"] {
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(body_json(serde_json::json!({
                "model": "m", "messages": [{"role": "user", "content": "q"}], "stream": false,
                "temperature": 0.75, "top_p": 0.5, "stop": ["END"], limit: 7
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(chat_reply()))
            .expect(1)
            .mount(&server)
            .await;
    }
    let client = HttpClient::new(HttpConfig::new(server.uri())).expect("client");
    let mut asked = request();
    asked.temperature = Some(0.75);
    asked.top_p = Some(0.5);
    asked.stop = Some(vec!["END".into()]);
    let mut newer = asked.clone();
    asked.max_tokens = Some(7);
    newer.max_completion_tokens = Some(7);
    client.chat(asked).await.expect("max_tokens");
    client.chat(newer).await.expect("max_completion_tokens");
}

#[tokio::test]
async fn test_chat_refuses_malformed_groups_before_sending() {
    let server = MockServer::start().await;
    let client = HttpClient::new(HttpConfig::new(server.uri())).expect("client");
    for groups in [vec![String::new()], vec!["a,b".to_string()]] {
        let err = client
            .chat(request().with_access(groups.clone()))
            .await
            .expect_err("refused");
        assert!(err.to_string().contains("access"), "{err}");
        assert!(client
            .chat_stream(request().with_access(groups))
            .await
            .is_err());
    }
    assert!(server
        .received_requests()
        .await
        .unwrap_or_default()
        .is_empty());
}

#[tokio::test]
async fn test_run_sends_the_groups_of_the_person_asking() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/agents/bot/runs"))
        .and(body_json(serde_json::json!({
            "input": "hi", "access": {"groups": ["RH", "Sales"]}
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "task_id": "t1", "agent_id": "bot", "status": "queued", "created_at": 0u64
        })))
        .expect(1)
        .mount(&server)
        .await;
    let client = AgentsClient::new(server.uri());
    let with = |groups: Vec<String>| RunOptions {
        access: Some(groups),
        ..Default::default()
    };
    client
        .run_with_options("bot", "hi", with(vec!["RH".into(), "Sales".into()]))
        .await
        .expect("run");
    let err = client
        .run_with_options("bot", "hi", with(vec![" ".into()]))
        .await
        .expect_err("refused");
    assert!(err.to_string().contains("access"), "{err}");
}
