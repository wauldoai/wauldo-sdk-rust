//! Access groups of the documents (`access_groups` of the uploads,
//! [`HttpClient::set_document_access`]) and the `access` of `POST /v1/query`.
//!
//! Your application decides who may read what: it gives each document the
//! groups allowed to read it, and each question the groups of the person
//! asking. A document without groups is read by every question; a question
//! without `access` reads every document (your own view, as the key holder).

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::error::{Error, Result};
use crate::http_client::HttpClient;

/// Most groups allowed to read one document.
pub const MAX_DOCUMENT_GROUPS: usize = 20;
/// Most groups of the person asking a question.
pub const MAX_READER_GROUPS: usize = 100;
/// Longest group, in characters.
pub const MAX_GROUP_CHARS: usize = 128;

/// `access` of `POST /v1/query`: the groups of the person asking (set it
/// with [`crate::RagQueryOptions::access`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RagQueryAccess {
    pub groups: Vec<String>,
}

/// Response of [`HttpClient::set_document_access`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentAccessResponse {
    pub document_id: String,
    /// The groups now allowed to read it, sorted and normalised; empty:
    /// every question reads it.
    #[serde(default)]
    pub access_groups: Vec<String>,
    #[serde(default)]
    pub trace_id: Option<String>,
}

#[derive(Serialize)]
struct DocumentAccessBody<'a> {
    groups: &'a [String],
}

/// The limits the server applies to groups, checked before sending (it also
/// folds case and spaces: `RH` and ` rh ` are one group).
pub(crate) fn check_groups(groups: &[String], field: &str, limit: usize) -> Result<()> {
    for (i, group) in groups.iter().enumerate() {
        let problem = if group.trim().is_empty() {
            Some("is empty".to_string())
        } else if crate::rag_filters::length(group) > MAX_GROUP_CHARS {
            Some(format!("exceeds {MAX_GROUP_CHARS} characters"))
        } else if group.contains(',') {
            Some("holds a comma".to_string())
        } else {
            None
        };
        if let Some(problem) = problem {
            return Err(Error::validation_field(
                format!("{field}[{i}] {problem}"),
                field,
            ));
        }
    }
    let distinct: HashSet<String> = groups
        .iter()
        .map(|g| crate::rag_filters::folded(g))
        .collect();
    if distinct.len() > limit {
        return Err(Error::validation_field(
            format!("{field} holds at most {limit} groups"),
            field,
        ));
    }
    Ok(())
}

/// The groups allowed to read a document (at most [`MAX_DOCUMENT_GROUPS`]).
pub(crate) fn check_access_groups(groups: &[String]) -> Result<()> {
    check_groups(groups, "access_groups", MAX_DOCUMENT_GROUPS)
}

/// The `access` of a question (at most [`MAX_READER_GROUPS`]). An empty list
/// is a person in no group, who reads only the documents without groups.
pub(crate) fn check_access(groups: Option<&[String]>) -> Result<()> {
    groups.map_or(Ok(()), |g| check_groups(g, "access", MAX_READER_GROUPS))
}

/// The groups the mock answers, as the server stores them.
pub(crate) fn normalised(groups: &[String]) -> Vec<String> {
    let mut out: Vec<String> = groups
        .iter()
        .map(|g| crate::rag_filters::folded(g))
        .collect();
    out.sort();
    out.dedup();
    out
}

impl HttpClient {
    /// Replace the groups allowed to read a document (live or in the trash)
    /// -- PUT /v1/documents/{document_id}/access.
    ///
    /// `groups`: at most [`MAX_DOCUMENT_GROUPS`] of [`MAX_GROUP_CHARS`]
    /// characters, without a comma; empty opens the document to every
    /// question. An empty `document_id` or groups over these limits are an
    /// `Error::Validation` before any request.
    pub async fn set_document_access(
        &self,
        document_id: &str,
        groups: &[String],
    ) -> Result<DocumentAccessResponse> {
        if document_id.trim().is_empty() {
            return Err(Error::validation_field(
                "document_id cannot be empty",
                "document_id",
            ));
        }
        check_access_groups(groups)?;
        let path = format!(
            "/v1/documents/{}/access",
            crate::history::urlencode(document_id)
        );
        self.send_json(
            reqwest::Method::PUT,
            &path,
            &DocumentAccessBody { groups },
            None,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HttpConfig, RagQueryOptions, RagUploadOptions, UploadFileOptions};
    use wiremock::matchers::{body_json, body_partial_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn answer() -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(serde_json::json!({"answer": "a", "sources": []}))
    }

    #[test]
    fn rag_access_limits_count_groups_as_the_server_folds_them() {
        assert!(check_access_groups(&list(&["RH", "direction"])).is_ok());
        assert!(check_access_groups(&list(&[" "])).is_err());
        assert!(check_access_groups(&list(&["a,b"])).is_err());
        assert!(check_access_groups(&["x".repeat(MAX_GROUP_CHARS + 1)]).is_err());
        // 128 decomposed accented letters: 256 code points, 128 for the server.
        assert!(check_access_groups(&["e\u{301}".repeat(MAX_GROUP_CHARS)]).is_ok());
        let many: Vec<String> = (0..=MAX_DOCUMENT_GROUPS).map(|i| format!("g{i}")).collect();
        assert!(check_access_groups(&many).is_err());
        assert!(check_access(Some(&many)).is_ok());
        let readers: Vec<String> = (0..=MAX_READER_GROUPS).map(|i| format!("g{i}")).collect();
        assert!(check_access(Some(&readers)).is_err());
        // One group spelled 21 ways is one group.
        let same: Vec<String> = (0..=MAX_DOCUMENT_GROUPS)
            .map(|i| format!("{}RH", " ".repeat(i)))
            .collect();
        assert!(check_access_groups(&same).is_ok());
        assert!(check_access(None).is_ok());
    }

    #[tokio::test]
    async fn rag_access_query_sends_the_reader_groups_even_empty() {
        let server = MockServer::start().await;
        for groups in [serde_json::json!(["rh"]), serde_json::json!([])] {
            Mock::given(method("POST"))
                .and(path("/v1/query"))
                .and(body_partial_json(
                    serde_json::json!({"access": {"groups": groups}}),
                ))
                .respond_with(answer())
                .expect(1)
                .mount(&server)
                .await;
        }
        let client = HttpClient::new(HttpConfig::new(server.uri())).unwrap();
        for access in [list(&["rh"]), Vec::new()] {
            let options = RagQueryOptions {
                access: Some(access),
                ..Default::default()
            };
            client
                .rag_query_with_options("q", options)
                .await
                .expect("query");
        }
    }

    #[tokio::test]
    async fn rag_access_uploads_send_the_groups_with_the_tags() {
        let server = MockServer::start().await;
        let reply = serde_json::json!({"document_id": "d", "chunks_count": 1});
        Mock::given(method("POST"))
            .and(path("/v1/upload"))
            .and(body_json(serde_json::json!({
                "content": "x", "metadata": {"access_groups": ["RH"]},
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply))
            .expect(1)
            .mount(&server)
            .await;
        let client = HttpClient::new(HttpConfig::new(server.uri())).unwrap();
        let options = RagUploadOptions {
            access_groups: Some(list(&["RH"])),
            tags: Some(Vec::new()),
            ..Default::default()
        };
        client
            .rag_upload_with_options("x", None, options)
            .await
            .expect("upload");
        let bad = UploadFileOptions {
            access_groups: Some(list(&["a,b"])),
            ..Default::default()
        };
        let err = client
            .upload_file_bytes(b"hello".to_vec(), "n.txt", None, Some(bad))
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Validation { .. }), "{err:?}");
    }

    #[tokio::test]
    async fn rag_access_set_document_access_puts_to_the_escaped_id() {
        let server = MockServer::start().await;
        Mock::given(method("PUT"))
            .and(path("/v1/documents/a%2Fb/access"))
            .and(body_json(serde_json::json!({"groups": ["RH"]})))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "document_id": "a/b", "access_groups": ["rh"], "trace_id": "t",
            })))
            .expect(1)
            .mount(&server)
            .await;
        let client = HttpClient::new(HttpConfig::new(server.uri())).unwrap();
        let resp = client
            .set_document_access("a/b", &list(&["RH"]))
            .await
            .expect("access");
        assert_eq!(resp.access_groups, list(&["rh"]));
        for (id, groups) in [(" ", list(&["rh"])), ("d", list(&["a,b"]))] {
            let err = client.set_document_access(id, &groups).await.unwrap_err();
            assert!(matches!(err, Error::Validation { .. }), "{err:?}");
        }
    }

    #[tokio::test]
    async fn rag_access_mock_folds_and_sorts_like_the_server() {
        let mock = crate::MockHttpClient::new();
        let resp = mock
            .set_document_access("d", &list(&["RH", " direction ", "rh"]))
            .await
            .expect("mock");
        assert_eq!(resp.access_groups, list(&["direction", "rh"]));
    }
}
