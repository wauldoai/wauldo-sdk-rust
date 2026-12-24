//! A redirect is an error: its target never receives a request, so neither
//! the API key nor the tenant header.

use std::fmt::Debug;

use wauldo::history::{HistoryClient, ListOptions};
use wauldo::memory::MemoryClient;
use wauldo::{AgentsClient, ChatMessage, ChatRequest, HttpClient, HttpConfig, WorkflowsClient};
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A server that redirects every request to another of its own paths.
async fn redirector() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(302).insert_header("Location", "/elsewhere"))
        .mount(&server)
        .await;
    server
}

async fn assert_not_followed<T, E: Debug>(server: &MockServer, result: Result<T, E>) {
    let err = format!("{:?}", result.err().expect("a redirect is an error"));
    assert!(err.contains("302"), "{err}");
    let received = server.received_requests().await.expect("recorded");
    assert_eq!(received.len(), 1, "the redirect was followed");
}

#[tokio::test]
async fn test_http_client_redirect_not_followed() {
    let server = redirector().await;
    let client = HttpClient::new(HttpConfig::new(server.uri())).expect("client");
    assert_not_followed(&server, client.list_models().await).await;

    let server = redirector().await;
    let client = HttpClient::new(HttpConfig::new(server.uri())).expect("client");
    let request = ChatRequest::new("m", vec![ChatMessage::user("hi")]);
    assert_not_followed(&server, client.chat_stream(request).await).await;
}

#[tokio::test]
async fn test_agents_client_redirect_not_followed() {
    let server = redirector().await;
    let client = AgentsClient::new(server.uri());
    assert_not_followed(&server, client.get_task("t").await).await;

    let server = redirector().await;
    let client = AgentsClient::new(server.uri());
    assert_not_followed(&server, client.stream_task("t").await).await;
}

#[tokio::test]
async fn test_other_clients_redirect_not_followed() {
    let server = redirector().await;
    let client = MemoryClient::new(server.uri());
    assert_not_followed(&server, client.get("n", "k").await).await;

    let server = redirector().await;
    let client = WorkflowsClient::new(server.uri());
    assert_not_followed(&server, client.list().await).await;

    let server = redirector().await;
    let client = HistoryClient::new(server.uri());
    assert_not_followed(&server, client.list(ListOptions::default()).await).await;
}
