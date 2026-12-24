//! Fields the server sends that the typed responses must hand to the caller.

use wauldo::http_types::{GuardResponse, OrchestratorResponse, RagUploadResponse};
use wauldo::{DeployedAgent, RagQueryResponse, StateTransition};

#[test]
fn fact_check_keeps_the_warnings() {
    let response: GuardResponse = serde_json::from_str(
        r#"{"verdict":"verified","action":"allow","hallucination_rate":0.0,"mode":"lexical",
        "total_claims":1,"supported_claims":1,"confidence":0.9,
        "support_check_warning":"model not loaded",
        "claims":[{"text":"c","supported":true,"confidence":0.9,"verdict":"verified",
        "action":"allow","conflicting_evidence":"It costs 39.","caveat":"At period end."}]}"#,
    )
    .unwrap();
    assert_eq!(
        response.support_check_warning.as_deref(),
        Some("model not loaded")
    );
    let claim = &response.claims[0];
    assert_eq!(claim.conflicting_evidence.as_deref(), Some("It costs 39."));
    assert_eq!(claim.caveat.as_deref(), Some("At period end."));
}

#[test]
fn query_keeps_the_audit_fields() {
    let response: RagQueryResponse = serde_json::from_str(
        r#"{"answer":"a","sources":[],"trace_id":"t-1","audit":{"confidence":0.2,
        "retrieval_path":"bm25","sources_evaluated":3,"sources_used":1,"best_score":0.4,
        "grounded":false,"confidence_label":"low","model":"m","latency_ms":10,
        "answer_generated":false,
        "routing":{"strategy":"s","grounding_risk":0.1,"llm_calls":1,"fallback_used":false,
        "provider_fallback":{"from":"a","to":"b","circuit_open":true}},
        "entity_coverage":{"expected":2,"covered":1,"recovered":0,"missing":["x"]}}}"#,
    )
    .unwrap();
    assert_eq!(response.trace_id.as_deref(), Some("t-1"));
    let audit = response.audit.unwrap();
    assert_eq!(audit.answer_generated, Some(false));
    assert_eq!(audit.routing.unwrap().provider_fallback.unwrap().from, "a");
    assert_eq!(audit.entity_coverage.unwrap().missing, ["x"]);
}

#[test]
fn fields_an_older_server_omits_are_none() {
    let response: RagQueryResponse = serde_json::from_str(
        r#"{"answer":"a","sources":[],"audit":{"confidence":0.2,"retrieval_path":"bm25",
        "sources_evaluated":3,"sources_used":1,"best_score":0.4,"grounded":false,
        "confidence_label":"low","model":"m","latency_ms":10}}"#,
    )
    .unwrap();
    assert_eq!(response.retrieval_mode, None);
    assert_eq!(response.audit.unwrap().answer_generated, None);
}

#[test]
fn text_upload_keeps_when_and_how_it_was_indexed() {
    let response: RagUploadResponse = serde_json::from_str(
        r#"{"document_id":"d","chunks_count":2,"indexed_at":"2026-12-23T10:00:00Z",
        "content_type":"text","trace_id":"t-1"}"#,
    )
    .unwrap();
    assert_eq!(response.indexed_at.as_deref(), Some("2026-12-23T10:00:00Z"));
    assert_eq!(response.content_type.as_deref(), Some("text"));
    assert_eq!(response.trace_id.as_deref(), Some("t-1"));
    let older: RagUploadResponse =
        serde_json::from_str(r#"{"document_id":"d","chunks_count":2}"#).unwrap();
    assert!(older.indexed_at.is_none() && older.content_type.is_none());
    assert!(older.trace_id.is_none() && older.quality.is_none());
    // What a caller builds for `MockHttpClient::with_rag_upload`.
    let built = RagUploadResponse {
        document_id: "d".into(),
        chunks_count: 2,
        ..Default::default()
    };
    assert!(built.indexed_at.is_none() && built.quality.is_none());
}

#[test]
fn orchestrator_keeps_the_record_of_the_run() {
    let response: OrchestratorResponse = serde_json::from_str(
        r#"{"final_output":"o","journal":{"state_transitions":[]},"result_reuse_hit":true,
        "semantic_cache_hit":false,"model_tier":"standard","prompt_tokens":7}"#,
    )
    .unwrap();
    assert_eq!(
        response.journal,
        Some(serde_json::json!({"state_transitions": []}))
    );
    assert_eq!(response.result_reuse_hit, Some(true));
    assert_eq!(response.semantic_cache_hit, Some(false));
    assert_eq!(response.model_tier.as_deref(), Some("standard"));
    assert_eq!(response.prompt_tokens, Some(7));
    let older: OrchestratorResponse = serde_json::from_str(r#"{"final_output":"o"}"#).unwrap();
    assert!(older.journal.is_none() && older.result_reuse_hit.is_none());
    assert!(older.model_tier.is_none() && older.prompt_tokens.is_none());
}

const AGENT: &str = r#""id":"a","tenant_id":"t","name":"n","wauldo_toml":"[agent]",
    "model_provider":"p","model_name":"m","created_at":1,"updated_at":2"#;

#[test]
fn agent_keeps_its_revisions_and_inline_workflow() {
    let sent = format!(r#"{{{AGENT},"custom_preset_json":"{{}}","head_rev":3,"active_rev":2}}"#);
    let agent: DeployedAgent = serde_json::from_str(&sent).unwrap();
    assert_eq!(agent.custom_preset_json.as_deref(), Some("{}"));
    assert_eq!((agent.head_rev, agent.active_rev), (3, 2));
    let older: DeployedAgent = serde_json::from_str(&format!("{{{AGENT}}}")).unwrap();
    assert_eq!(older.custom_preset_json, None);
    assert_eq!((older.head_rev, older.active_rev), (0, 0));
}

const TRANSITION: &str =
    r#""state_name":"Draft","condition":"ok","raw_output":"x","timestamp":1,"success":true"#;

#[test]
fn transition_keeps_the_model_call_and_the_tool_calls() {
    let call =
        r#"{"tool":"calculator","args":{"expression":"1+1"},"success":true,"duration_ms":3}"#;
    let sent =
        format!(r#"{{{TRANSITION},"model":"m","temperature":0.5,"seed":7,"tool_calls":[{call}]}}"#);
    let event: StateTransition = serde_json::from_str(&sent).unwrap();
    assert_eq!(event.model.as_deref(), Some("m"));
    assert_eq!((event.temperature, event.seed), (Some(0.5), Some(7)));
    assert_eq!(event.tool_calls[0]["tool"], "calculator");
    let older: StateTransition = serde_json::from_str(&format!("{{{TRANSITION}}}")).unwrap();
    assert!(older.model.is_none() && older.temperature.is_none() && older.seed.is_none());
    assert!(older.tool_calls.is_empty());
}
