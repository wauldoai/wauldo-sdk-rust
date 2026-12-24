<p align="center"><img src="https://wauldo.com/img/logo-wauldo.png" alt="Wauldo" width="88"></p>

<h1 align="center">Wauldo Rust SDK</h1>

<h3 align="center">Verified AI agents and fact-checking for Rust — answers checked against their sources</h3>

<p align="center">
  <strong>An answer alone does not tell you whether its sources back it.</strong><br>
  <strong>Wauldo checks, then returns a verdict and a support score from 0 to 1.</strong>
</p>

<p align="center">
  Check any text against its source, or run an agent and read its answer together with its verification.
</p>

<p align="center">
  <a href="https://crates.io/crates/wauldo"><img src="https://img.shields.io/crates/v/wauldo?style=for-the-badge&logo=rust&logoColor=white&color=dea584" alt="crates.io"></a>
  <a href="https://docs.rs/wauldo"><img src="https://img.shields.io/docsrs/wauldo?style=for-the-badge&logo=docs.rs&logoColor=white" alt="docs.rs"></a>
  <a href="https://github.com/wauldoai/wauldo-sdk-rust/blob/main/LICENSE"><img src="https://img.shields.io/crates/l/wauldo?style=for-the-badge&color=22c55e" alt="License: MIT"></a>
</p>

<p align="center">
  <a href="https://wauldo.com/docs">Docs</a> ·
  <a href="https://wauldo.com/leaderboard">Benchmarks</a> ·
  <a href="https://wauldo.com/pricing">Pricing</a> ·
  <a href="https://docs.rs/wauldo">API reference</a>
</p>

<p align="center"><sub>Rust 1.88+ · async (tokio) · rustls · MIT</sub></p>

---

## What this is

Wauldo is an API for AI agents with verification built in: each agent's answer is checked against your documents and comes back with a verdict and a support score from 0 to 1. This crate is its official Rust client — agents, fact-checking, answers from your documents and OpenAI-compatible chat.

## Quickstart

```bash
cargo add wauldo
cargo add tokio --features rt-multi-thread,macros
```

Create a direct API key in [Wauldo Studio](https://wauldo.com/studio/keys). Keep it on a trusted server and pass it to `HttpConfig`; requests use `Authorization: Bearer`.

```rust
use wauldo::{HttpClient, HttpConfig};

#[tokio::main]
async fn main() -> wauldo::Result<()> {
    let client = HttpClient::new(
        HttpConfig::new("https://api.wauldo.com").with_api_key("YOUR_API_KEY"),
    )?;
    let result = client
        .fact_check(
            "Returns are accepted within 60 days.",
            "Returns are accepted within 14 days of purchase.",
            None,
            None,
            None,
        )
        .await?;
    println!("{} {}", result.verdict, result.action);
    if let Some(claim) = result.claims.first() {
        println!("{:?} - {:?}", claim.reason, claim.evidence);
    }
    Ok(())
}
```

Example output:

```text
rejected block
Some("numerical_mismatch") - Some("Returns are accepted within 14 days of purchase.")
```

The source says 14 days and the claim says 60: the claim is rejected, the recommended action is to block it, and the reason comes with the passage that contradicts it.

**Then run an agent** (paid plans, see [pricing](https://wauldo.com/pricing)). A run is checked against the documents you uploaded, so the sample uploads the policy first.

```rust
use wauldo::{AgentsClient, CreateAgentRequest, HttpClient, HttpConfig, RunOptions, DEFAULT_WAIT_TIMEOUT};

async fn first_agent() -> wauldo::Result<()> {
    HttpClient::new(HttpConfig::new("https://api.wauldo.com").with_api_key("YOUR_API_KEY"))?
        .rag_upload("Returns are accepted within 14 days of purchase.", Some("returns-policy.txt".into()))
        .await?;

    let agents = AgentsClient::new("https://api.wauldo.com").with_api_key("YOUR_API_KEY");
    let agent = agents
        .create(CreateAgentRequest {
            name: "support-bot".into(),
            wauldo_toml: "[agent]\nname = \"support-bot\"\n[model]\nprovider = \"openrouter\"\nname = \"auto\"".into(),
            ..Default::default()
        })
        .await?;
    let task = agents
        .run_and_wait(&agent.id, "Can I return a shirt 30 days after purchase?", RunOptions::default(), DEFAULT_WAIT_TIMEOUT)
        .await?;
    println!("{}", task.result.as_deref().unwrap_or(""));
    if let Some(v) = &task.verification {
        println!("{:?} {}", v.verdict, v.support_score());
    }
    Ok(())
}
```

`task.result` is the answer, `verdict` says how far the sources back it (`Safe`, `Partial`, `Conflict`, `Unverified`, …) and `support_score()` goes from 0 to 1 and rises with the share of its claims that the sources support: 0 when they support none, up to 1 when they support all. With no document uploaded there is nothing to check against: the verdict is `Unverified` and the score is 0. An agent name is unique, so `create` works once per name: [Agents](#agents) below finds the agent again.

## Features

- **Verified agent runs** — create an agent, run it, and get the answer with a verdict, a support score and the claims that were checked.
- **Fact-check of any text** — send a text and its source; get a verdict, a recommended action, and the reason for each rejected claim.
- **Answers from your documents** — upload text or files, ask a question, and read the answer with the passages it rests on, or a refusal when they do not hold the answer.
- **Streaming, webhooks and human approval** — follow a run state by state, receive it on a webhook, or pause it until someone approves.
- **OpenAI-compatible chat** — completions, streaming and a conversation helper on the same client.

## Authentication

One direct API key works with every client, on `https://api.wauldo.com`: pass it to `with_api_key`, sent as `Authorization: Bearer`.

```rust
use wauldo::{AgentsClient, HttpClient, HttpConfig};

fn clients() -> wauldo::Result<()> {
    let _client = HttpClient::new(HttpConfig::new("https://api.wauldo.com").with_api_key("YOUR_API_KEY"))?;
    let _agents = AgentsClient::new("https://api.wauldo.com").with_api_key("YOUR_API_KEY");
    Ok(())
}
```

Every client takes its base URL explicitly (`HttpConfig::localhost()` is the local server at `http://localhost:3000`). Plans and limits are on the [pricing page](https://wauldo.com/pricing).

`AgentsClient`, `MemoryClient`, `WorkflowsClient` and `HistoryClient` also take `with_tenant` for legacy `tig_live_` credentials. For a managed `wld_live_` key, the SDK omits that override and the server derives the account from the key. `POST /v1/embeddings` is not available to managed client keys; the Rust client returns `Error::Server` with code 403 before sending that request.

With a direct key, `client.get_usage().await` (`GET /v1/usage`) reports the account's requests this month (`used`, `limit`, `remaining`) and, on the free plans, today (`daily_used`, `daily_limit`, `daily_remaining`). `limit` is `None` on an unmetered plan.

If the account belongs to an organization, `client.get_org_usage(None).await` (`GET /v1/org/usage`) reports this month's requests of each member account (`total_used`, `accounts[].used`). The API operator's admin credential names the organization instead: `client.get_org_usage(Some("org-id")).await` (without it, HTTP 400). A key of an account outside the organization, or naming another organization, gets HTTP 403.

## Usage

### Agents

```rust
use wauldo::{AgentsClient, CreateAgentRequest, RunOptions, DEFAULT_WAIT_TIMEOUT};

async fn agents_demo(agents: &AgentsClient) -> wauldo::Result<()> {
    // An agent name is unique: create the agent once, then find it again by name.
    let existing = agents.list(100, 0).await?.agents.into_iter().find(|a| a.name == "support-bot");
    let agent = match existing {
        Some(agent) => agent,
        None => {
            agents
                .create(CreateAgentRequest {
                    name: "support-bot".into(),
                    wauldo_toml: "[agent]\nname = \"support-bot\"\n[model]\nprovider = \"openrouter\"\nname = \"auto\"".into(),
                    description: "Answers questions about the return policy".into(),
                    preset: Some("general_task".into()),
                    ..Default::default()
                })
                .await?
        }
    };

    let task = agents
        .run_and_wait(&agent.id, "Can I return a shirt 30 days after purchase?", RunOptions::default(), DEFAULT_WAIT_TIMEOUT)
        .await?;
    println!("{:?} {}", task.status, task.result.as_deref().unwrap_or(""));
    if let Some(v) = &task.verification {
        println!("{:?} {} {}", v.verdict, v.support_score(), v.message.as_deref().unwrap_or(""));
        for claim in &v.claims {
            println!("{} {}", claim.supported, claim.text);
        }
    }
    Ok(())
}
```

`run_and_wait` is one call: the server holds the response while the run completes, so a quick run comes back verified in a single round-trip. The verdicts are the variants of `Verdict`: `Safe`, `Partial`, `Uncertain`, `Conflict`, `Block`, `Unverified` and `InsufficientClaims` (`Unknown` for a verdict added after this version); `message` gives the context when the verdict is not `Safe`. `preset` names the built-in workflow the agent follows (`general_task` is the default), and `custom_preset` takes an inline workflow instead. `create` returns `AgentsError::Status` when the name is already taken.

To follow a run while it executes, start it with `run` and stream its states:

```rust
use futures::StreamExt;
use wauldo::AgentsClient;

async fn follow(agents: &AgentsClient, agent_id: &str) -> wauldo::Result<()> {
    let run = agents.run(agent_id, "Can I return a shirt 30 days after purchase?", None).await?;
    let stream = agents.stream_task(&run.task_id).await?;
    futures::pin_mut!(stream);
    while let Some(event) = stream.next().await {
        let event = event?;
        println!("{} {} ms", event.state_name, event.duration_ms);
        if let Some(end) = event.terminal_payload() {
            // the last event carries the result and the verification
            println!("{}", end.result.unwrap_or_default());
        }
    }
    Ok(())
}
```

An event named `STREAM_LAGGED` is a notice, not a state: the stream fell behind, the run goes on, and the terminal event still comes. The samples use the `futures` crate for `StreamExt` (`cargo add futures`).

<details>
<summary>Webhooks, sharing and timeouts</summary>

```rust
use std::time::Duration;
use wauldo::{AgentsClient, AgentsError, RunOptions, DEFAULT_WAIT_TIMEOUT};

async fn batch(agents: &AgentsClient, agent_id: &str) -> wauldo::Result<()> {
    // No polling: the server POSTs the task to your URL when the run ends.
    let run = agents
        .run_with_options(agent_id, "Can I return a shirt 30 days after purchase?", RunOptions {
            webhook_url: Some("https://example.com/hooks/wauldo".into()),
            auto_share: Some(true), // also publish the run: a public link comes back with it
            ..Default::default()
        })
        .await?;
    println!("{:?}", run.share_url);

    // Waiting has a limit; the task keeps running past it.
    match agents.wait_for_task(&run.task_id, Duration::from_secs(60), Duration::from_secs(2)).await {
        Ok(task) => println!("{:?}", task.status),
        Err(AgentsError::Timeout { task_id, last_status, .. }) => {
            println!("{task_id} is still {last_status:?}");
            agents.wait_for_task(&task_id, DEFAULT_WAIT_TIMEOUT, Duration::from_secs(2)).await?; // keep waiting
        }
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
```

The webhook URL must be a public `http(s)` address. A shared link expires 30 days after it is published; `unshare_task` withdraws it earlier. For a long run, pass a longer timeout than `DEFAULT_WAIT_TIMEOUT` (360 s), stream it, or use a webhook.

</details>

<details>
<summary>Human approval</summary>

```rust
use std::time::Duration;
use wauldo::{AgentsClient, DEFAULT_WAIT_TIMEOUT};

async fn approve(agents: &AgentsClient, agent_id: &str) -> wauldo::Result<()> {
    let run = agents.run(agent_id, "Can I return a shirt 30 days after purchase?", None).await?;
    agents.pause_task(&run.task_id, Some("check the answer before it is sent")).await?;
    agents.approve_task(&run.task_id, None).await?; // it runs again; reject_task cancels it
    let task = agents.wait_for_task(&run.task_id, DEFAULT_WAIT_TIMEOUT, Duration::from_secs(2)).await?;
    for decision in &task.decisions {
        println!("{} {:?}", decision.action, decision.reason);
    }
    Ok(())
}
```

`wait_for_task` and `run_and_wait` return as soon as a task is paused (`TaskStatus::PausedForApproval`). A task left paused 7 days without a decision is cancelled.

</details>

<details>
<summary>Failed tasks and error codes</summary>

```rust
use wauldo::{AgentsClient, Task, TaskErrorInfo};

async fn handle_failure(agents: &AgentsClient, task: &Task) -> wauldo::Result<()> {
    // A failed task is not an error: its error is "code: message", parsed for you.
    if let Some(info) = task.error_info() {
        match info.code() {
            Some(TaskErrorInfo::INVALID_PRESET | TaskErrorInfo::INVALID_AGENT_CONFIG) => {
                eprintln!("Fix the agent: {}", info.message)
            }
            _ => {
                // any other code, known or new: transient
                agents.resume_task(&task.task_id).await?; // run it again, as a new task
            }
        }
    }
    Ok(())
}
```

| `info.code()` | Meaning | What to do |
|---|---|---|
| `invalid_preset` | The agent names a workflow preset that does not exist | Fix the agent |
| `invalid_agent_config` | The agent's inline workflow could not be loaded | Fix the agent |
| `input_too_large` | The request is too large for the model | Shorten the prompt or use fewer or smaller documents |
| `input_refused` | The model provider's content filter refused the request | Rephrase it: the same request is refused again. It still counts against your quota |
| `rate_limited` | The model service is saturated | Retry in a few minutes |
| `timeout` | The run did not finish within its time limit | Retry, or simplify the request. If a model call got no answer, the request does not count against your quota; if the run as a whole ran out of time, it does |
| `model_unavailable` | The model service is temporarily unavailable | Retry later |
| `sources_unavailable` | Your documents could not be read, so no answer was given | Retry later: the request does not count against your quota |
| `run_failed` | The run failed for another reason | Retry in a few minutes; if it keeps failing, contact support with the run's id: the task id, the workflow execution id, or the X-Trace-Id of the request that ran it |

New codes may be added: handle an unknown one like `run_failed`. An error that does not start with a code (a task cancelled after 7 days without an approval decision) has `code()` set to `None` and the whole error in `message`.

</details>

### Fact-check any text

```rust
use wauldo::HttpClient;

async fn check(client: &HttpClient) -> wauldo::Result<()> {
    let result = client
        .fact_check(
            "Returns are accepted within 60 days.",
            "Returns are accepted within 14 days of purchase.",
            None, // mode: "lexical" (default), "hybrid" or "semantic"
            None, // query
            None, // relevance mode
        )
        .await?;
    println!("{} {}", result.verdict, result.action); // rejected block
    println!("{}/{} claims supported", result.supported_claims, result.total_claims);
    for claim in &result.claims {
        println!("{} {:?} - {}", claim.verdict, claim.reason, claim.text);
    }
    Ok(())
}
```

`verdict` is `verified`, `weak` or `rejected`; `action` is `allow`, `review` or `block`. The default mode, `lexical`, is the fastest: it accepts a claim on its wording, and a meaning check can still reject it, never accept it; `hybrid` and `semantic` also accept on meaning. A claim counts as supported (`supported`, `supported_claims`) when it is `verified`, or `weak` once every claim went through that meaning check; never when two sources disagree on it (`conflicting_sources`), nor while `support_check_warning` says the check was incomplete. `guard` is an alias of `fact_check`.

Pass the user's question as `query` to also learn whether the text answers it. A text can be fully verified and still off-topic: `relevance` never changes the factual verdict. Read it through its `verdict`, not through the raw `score`.

```rust
use wauldo::HttpClient;

async fn relevance(client: &HttpClient) -> wauldo::Result<()> {
    let result = client
        .fact_check(
            "Returns are accepted within 14 days of purchase.",
            "Returns are accepted within 14 days of purchase.",
            None,
            Some("Can I return a shirt 30 days after purchase?"),
            None,
        )
        .await?;
    println!("{}", result.verdict); // verified
    match &result.relevance {
        Some(relevance) => println!("{}", relevance.verdict), // relevant | partial | off_topic
        None => println!("{:?}", result.relevance_warning),   // why it could not be computed
    }
    Ok(())
}
```

### Answers from your documents

```rust
use wauldo::HttpClient;

async fn documents(client: &HttpClient) -> wauldo::Result<()> {
    let doc = client
        .rag_upload("Returns are accepted within 14 days of purchase.", Some("returns-policy.txt".into()))
        .await?;
    println!("{} {}", doc.document_id, doc.chunks_count);

    let result = client.rag_query("What is the refund policy?", None).await?;
    println!("{}", result.answer);
    println!("{:?} {:?}", result.grounded(), result.confidence());
    for source in &result.sources {
        println!("{:.2} {}", source.score, source.content);
    }
    Ok(())
}
```

When the passages do not hold the answer, `answer` says that the documents lack the evidence instead of guessing. `grounded()` says whether the answer rests on the retrieved passages, and `confidence()` is the estimate, from 0 to 1, that those passages answer the question; both are `Option` (`None` when the server sent no audit), and `result.audit` holds the rest of the audit trail. In it, `sources_conflicts` lists passages that give two figures for the same thing, on a sentence the answer repeats from one of them or in which it gives both: two sentences to read, not a ruling (`None`: none was found, not that your documents agree), and `degraded` is `Some(true)` when the estimate was read by a simpler reader than usual (`reading_method` and `degradation_reason` say which and why). A file (PDF, DOCX, image or text, 10 MB at most) goes through `client.upload_file("returns-policy.pdf", Some("Returns policy".into()), None)`: the server extracts its text. The server replaces the personal data it detects (emails, phone numbers, card numbers, IBANs, social security numbers) with placeholders before indexing; set `pii_policy: Some(PiiPolicy::Keep)` in `UploadFileOptions` (or in `RagUploadOptions`, with `rag_upload_with_options`) to store the text as sent. To ask only some documents, set `document_ids: Some(vec![doc.document_id])` in `RagQueryOptions` and call `rag_query_with_options`; `audit.document_ids` echoes them. For a follow-up question, set `messages: Some(vec![RagMessage::user("How much is Starter?"), RagMessage::assistant("Starter costs 9 euros.")])` in `RagQueryOptions`; the server rewrites the question to stand alone, then searches and answers that rewrite, and `audit.standalone_query` shows the rewrite. To search a part of your documents by subject or date, tag them at upload (`tags: Some(vec!["hr".into()])` in `RagUploadOptions` or `UploadFileOptions`) and set `filters: Some(RagQueryFilters { tags: Some(vec!["hr".into()]), indexed_from: Some("2025-01-01".into()), ..Default::default() })` in `RagQueryOptions`: only the documents carrying one of the tags, first indexed on or after that day, are searched (`indexed_before` ends the range, excluded); `audit.documents_matched` counts the documents selected. To cite a pasted text under the place it comes from, set `source_url: Some("https://example.com/refunds".into())` in `RagUploadOptions`.

To let each of your users read only some documents, give each document the groups allowed to read it (`access_groups: Some(vec!["hr".into()])` in `RagUploadOptions` or `UploadFileOptions`; `client.set_document_access(&doc_id, &["hr".into()])` changes them later, an empty slice opens the document to everyone) and set `access: Some(vec!["hr".into()])` in `RagQueryOptions`: the question reads only the documents without groups and those allowing one of these. Your application says who belongs to which group; `access: None` reads every document, and `Some(vec![])` is a person in no group. Chat and agent runs take the same groups: `ChatRequest::quick(model, text).with_access(vec!["hr".into()])` and `RunOptions { access: Some(vec!["hr".into()]), ..Default::default() }` read, and check their answer against, only the documents open to that person.

### Chat and streaming

```rust
use wauldo::{ChatMessage, ChatRequest, HttpClient};

async fn chat(client: &HttpClient) -> wauldo::Result<()> {
    let request = ChatRequest::new("auto", vec![ChatMessage::user("Write a one-line greeting for a support chat.")]);
    println!("{}", client.chat(request.clone()).await?.content());

    let mut rx = client.chat_stream(request).await?;
    while let Some(chunk) = rx.recv().await {
        print!("{}", chunk?);
    }

    let mut conversation = client.conversation().with_system("Answer in one short sentence.").with_model("auto");
    println!("{}", conversation.say("Write a one-line greeting for a support chat.").await?);
    println!("{}", conversation.say("Make it more formal.").await?); // the history is sent with each turn
    Ok(())
}
```

`client.chat(request)` returns the whole `ChatResponse` and `client.list_models()` the available models. A `ChatResponse` has no verification field: to check a reply, pass its text to `fact_check` with the source it should rest on.

### More clients

`WorkflowsClient` and `MockHttpClient` are imported from `wauldo`, `MemoryClient` from `wauldo::memory` and `HistoryClient` from `wauldo::history`. `MemoryClient`, `WorkflowsClient` and `HistoryClient` are built like `AgentsClient` (`new(base_url).with_api_key(...)`, `with_tenant`), and `MockHttpClient::new()` takes no URL; the [docs](https://wauldo.com/docs) describe the memory and workflow endpoints.

| Client | What it covers |
|---|---|
| `MemoryClient` | Key-value memory by namespace: `set`, `get`, `list`, `search`, `delete` |
| `WorkflowsClient` | State-machine workflows: `create`, `start_run`, `wait_for_run` |
| `HistoryClient` | The log of finished tasks: `list`, `export` (CSV, JSONL or JSON), `delete_task` |
| `MockHttpClient` | A stand-in for `HttpClient` in tests: fixed chat, embedding and document responses, no server |

### Language-specific notes

- The clients are async and run on tokio; HTTPS goes through rustls (no OpenSSL). `HttpClient` and `AgentsClient` are cheap to clone and keep their connections open between calls.
- Responses are typed structs (`GuardResponse`, `RagQueryResponse`, `Task`, `TaskVerification`, …) with the API's field names; enums such as `Verdict` and `TaskStatus` keep an `Unknown` fallback for values added later.
- The full API reference is on [docs.rs](https://docs.rs/wauldo).
- `AgentsClient` (plural) runs deployed agents over the API. `AgentClient` is different: it talks to a local MCP server.

## Error handling

| Type | Returned when | Also carries |
|---|---|---|
| `wauldo::Error` | Any `HttpClient` call fails; the error of `wauldo::Result` | variants below |
| `Error::Server` | An HTTP error status other than 429 | `code` (the status), `message` |
| `Error::RateLimit` | The final HTTP 429 after retries | `RateLimitInfo { retry_after, limit, remaining, reset_at }` |
| `Error::Connection` | The server could not be reached | the message |
| `Error::Timeout` | A request timed out | the message |
| `Error::Validation` | An argument was refused before anything was sent | `field` |
| `AgentsError` | `AgentsClient`, `MemoryClient`, `WorkflowsClient` or `HistoryClient` failed | `Status { status, body }`, `RateLimit { body, info }`, `Timeout { task_id, last_status, .. }`, `Http`, … |

`AgentsError` converts into `wauldo::Error` (`Status` becomes `Error::Server`, `RateLimit` becomes `Error::RateLimit` with `RateLimitInfo`), so `?` works in a function that returns `wauldo::Result`. Match on `AgentsError` when you need the server's body or the task of a timed-out wait:

```rust
use wauldo::{AgentsClient, AgentsError, RunOptions, DEFAULT_WAIT_TIMEOUT};

async fn run_once(agents: &AgentsClient) -> Result<(), AgentsError> {
    match agents
        .run_and_wait("YOUR_AGENT_ID", "Can I return a shirt 30 days after purchase?", RunOptions::default(), DEFAULT_WAIT_TIMEOUT)
        .await
    {
        Ok(task) => println!("{:?}", task.status),
        Err(AgentsError::RateLimit { body, info }) => eprintln!("retry after {:?}: {body}", info.retry_after),
        Err(AgentsError::Status { status, body }) => eprintln!("{status} {body}"), // other HTTP errors
        Err(AgentsError::Timeout { task_id, .. }) => println!("{task_id} is still running: keep waiting"),
        Err(e) => return Err(e),
    }
    Ok(())
}
```

A failed task is not an error: read `task.error_info()` (see "Failed tasks and error codes" under [Agents](#agents)).

**Retries.** `AgentsClient` retries up to 3 times (`with_max_retries`): a 429 or 503 on any call, and a 500, 502, 504 or connection failure on a `GET` only, so a `POST` is never replayed after a 500, 502 or 504 and an agent never runs twice. `Retry-After` is honoured, timeouts are not retried, and `with_max_retries(0)` turns retries off. `HttpClient` retries up to 3 times (`HttpConfig::max_retries`) on a 429, 500, 502, 503, 504, connection failure or timeout, whatever the method, and honours `Retry-After`; `chat_stream` is not retried. `MemoryClient`, `WorkflowsClient` and `HistoryClient` do not retry.

**Timeouts.** A request has 120 seconds on `HttpClient` (`HttpConfig::with_timeout`, in seconds), `AgentsClient` and `WorkflowsClient`, and 60 seconds on `MemoryClient` and `HistoryClient`; only `HttpClient` lets you change it. For one call, `chat_with_timeout`, `rag_upload_with_timeout` and the `timeout_ms` of `RagUploadOptions` and `UploadFileOptions` take a timeout in milliseconds. `chat_stream` has no total timeout: it ends with `Error::Timeout` after 45 seconds without data. `run_and_wait` and `wait_for_task` take their wait as a `Duration` (`DEFAULT_WAIT_TIMEOUT` is 360 seconds), then return `AgentsError::Timeout` while the task keeps running.

## Requirements and versioning

[![Release workflow](https://img.shields.io/github/actions/workflow/status/wauldoai/wauldo-sdk-rust/publish.yml?style=flat-square&label=release&logo=github)](https://github.com/wauldoai/wauldo-sdk-rust/actions/workflows/publish.yml)

- Rust 1.88 or later (`rust-version`), with tokio as the async runtime. The latest versions of some dependencies need 1.88, and a new project resolves those.
- The crate is in its 0.x series: a minor version can carry a breaking change, and each one is marked in the [changelog](https://github.com/wauldoai/wauldo-sdk-rust/blob/main/CHANGELOG.md).

## Contributing

Found a bug? Have a feature request? [Open an issue](https://github.com/wauldoai/wauldo-sdk-rust/issues).

---

## Related

- **[wauldo.com](https://wauldo.com)** — the platform
- **[wauldo.com/leaderboard](https://wauldo.com/leaderboard)** — public benchmark, each run listed with its date
- **[wauldo-sdk-python](https://github.com/wauldoai/wauldo-sdk-python)** · **[wauldo-sdk-js](https://github.com/wauldoai/wauldo-sdk-js)** — the same API in Python and TypeScript
- **[wauldo-leaderboard](https://github.com/wauldoai/wauldo-leaderboard)** — the benchmark runner, MIT

---

## License

MIT — see [LICENSE](https://github.com/wauldoai/wauldo-sdk-rust/blob/main/LICENSE).

<p align="center"><sub>Built by the Wauldo team. If it is useful to you, a star helps others find it.</sub></p>
