//! The conversation a follow-up RAG question belongs to (`messages` of
//! `POST /v1/query`).

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Most messages one question may carry.
pub const MAX_MESSAGES: usize = 20;
/// Longest message, in characters.
pub const MAX_MESSAGE_CHARS: usize = 4_000;

/// One earlier message of the conversation a question follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagMessage {
    pub role: RagRole,
    pub content: String,
}

impl RagMessage {
    /// A message the user wrote.
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: RagRole::User,
            content: content.into(),
        }
    }

    /// A message the assistant answered.
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: RagRole::Assistant,
            content: content.into(),
        }
    }
}

/// Who wrote a [`RagMessage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RagRole {
    User,
    Assistant,
}

/// The limits the server applies, checked before sending.
pub(crate) fn check_messages(messages: Option<&[RagMessage]>) -> Result<()> {
    let Some(messages) = messages else {
        return Ok(());
    };
    if messages.len() > MAX_MESSAGES {
        return Err(Error::validation_field(
            format!("messages holds at most {MAX_MESSAGES} messages"),
            "messages",
        ));
    }
    match messages
        .iter()
        .position(|m| m.content.chars().count() > MAX_MESSAGE_CHARS)
    {
        Some(i) => Err(Error::validation_field(
            format!("messages[{i}] exceeds {MAX_MESSAGE_CHARS} characters"),
            "messages",
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rag_messages_limits_are_checked() {
        let one = RagMessage::user("hi");
        assert!(check_messages(None).is_ok());
        assert!(check_messages(Some(&vec![one.clone(); MAX_MESSAGES])).is_ok());
        assert!(check_messages(Some(&vec![one; MAX_MESSAGES + 1])).is_err());
        let long = RagMessage::assistant("é".repeat(MAX_MESSAGE_CHARS + 1));
        assert!(check_messages(Some(&[long])).is_err());
    }

    #[test]
    fn rag_messages_roles_are_lowercase_on_the_wire() {
        let json = serde_json::to_value(RagMessage::assistant("9 €")).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"role": "assistant", "content": "9 €"})
        );
    }
}
