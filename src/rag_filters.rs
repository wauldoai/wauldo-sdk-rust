//! Document tags (`tags` of the uploads) and the `filters` of `POST /v1/query`.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::error::{Error, Result};

/// Most tags on one document, or in one filter.
pub const MAX_TAGS: usize = 20;
/// Longest tag, in characters.
pub const MAX_TAG_CHARS: usize = 64;

/// Which documents a question searches (`filters` of `POST /v1/query`):
/// those carrying at least one of `tags`, first indexed in
/// `[indexed_from, indexed_before)`. Each date is RFC 3339
/// (`2025-06-01T00:00:00Z`) or a day (`2025-06-01`, midnight UTC).
/// Combined with `document_ids`, a document must pass both.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagQueryFilters {
    /// Any of these tags (the server folds case and spaces).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    /// First indexed at or after this instant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indexed_from: Option<String>,
    /// First indexed before this instant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indexed_before: Option<String>,
}

/// The tag spelling the server compares: spaces collapsed, lower case.
pub(crate) fn folded(tag: &str) -> String {
    tag.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The length the server counts, once it has composed the tag (NFC): a
/// combining accent (U+0300 to U+036F) after a letter is not counted, so a
/// decomposed "é" is one character, as on the server. Without a Unicode
/// table here, rarer combinations may count shorter than the server does:
/// the server then refuses them, never the reverse.
pub(crate) fn length(tag: &str) -> usize {
    folded(tag)
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .count()
}

/// The limits the server applies to tags, checked before sending.
pub(crate) fn check_tags(tags: &[String], field: &str) -> Result<()> {
    for (i, tag) in tags.iter().enumerate() {
        let problem = if tag.trim().is_empty() {
            Some("is empty".to_string())
        } else if length(tag) > MAX_TAG_CHARS {
            Some(format!("exceeds {MAX_TAG_CHARS} characters"))
        } else if tag.contains(',') {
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
    let distinct: HashSet<String> = tags.iter().map(|t| folded(t)).collect();
    if distinct.len() > MAX_TAGS {
        return Err(Error::validation_field(
            format!("{field} holds at most {MAX_TAGS} tags"),
            field,
        ));
    }
    Ok(())
}

/// An empty filter, or empty parts of one, are refused rather than read as
/// "every document".
pub(crate) fn check_filters(filters: Option<&RagQueryFilters>) -> Result<()> {
    let Some(filters) = filters else {
        return Ok(());
    };
    if let Some(tags) = &filters.tags {
        if tags.is_empty() {
            return Err(Error::validation_field(
                "filters.tags is empty: leave it out",
                "filters",
            ));
        }
        check_tags(tags, "filters.tags")?;
    }
    for (name, value) in [
        ("indexed_from", &filters.indexed_from),
        ("indexed_before", &filters.indexed_before),
    ] {
        if value.as_deref().is_some_and(|v| v.trim().is_empty()) {
            return Err(Error::validation_field(
                format!("filters.{name} is empty: leave it out"),
                "filters",
            ));
        }
    }
    if filters == &RagQueryFilters::default() {
        return Err(Error::validation_field(
            "filters is empty: leave it out to ask every document",
            "filters",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(list: &[&str]) -> Vec<String> {
        list.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn rag_filters_tags_limits_are_checked() {
        assert!(check_tags(&tags(&["RH", "contrat 2025"]), "tags").is_ok());
        assert!(check_tags(&tags(&[" "]), "tags").is_err());
        assert!(check_tags(&tags(&["a,b"]), "tags").is_err());
        assert!(check_tags(&["é".repeat(MAX_TAG_CHARS + 1)], "tags").is_err());
        // 40 decomposed accented letters: 80 code points, 40 for the server.
        assert!(check_tags(&["e\u{301}".repeat(40)], "tags").is_ok());
        let many: Vec<String> = (0..=MAX_TAGS).map(|i| format!("t{i}")).collect();
        assert!(check_tags(&many, "tags").is_err());
        // One tag spelled 21 ways is one tag.
        let same: Vec<String> = (0..=MAX_TAGS)
            .map(|i| format!("{}RH", " ".repeat(i)))
            .collect();
        assert!(check_tags(&same, "tags").is_ok());
    }

    #[test]
    fn rag_filters_empty_parts_are_refused() {
        assert!(check_filters(None).is_ok());
        assert!(check_filters(Some(&RagQueryFilters::default())).is_err());
        let empty_tags = RagQueryFilters {
            tags: Some(Vec::new()),
            ..Default::default()
        };
        assert!(check_filters(Some(&empty_tags)).is_err());
        let blank_date = RagQueryFilters {
            indexed_from: Some(" ".into()),
            ..Default::default()
        };
        assert!(check_filters(Some(&blank_date)).is_err());
        let ok = RagQueryFilters {
            tags: Some(tags(&["rh"])),
            indexed_before: Some("2025-06-01".into()),
            ..Default::default()
        };
        assert!(check_filters(Some(&ok)).is_ok());
        assert_eq!(
            serde_json::to_value(&ok).expect("serializes"),
            serde_json::json!({"tags": ["rh"], "indexed_before": "2025-06-01"})
        );
    }
}
