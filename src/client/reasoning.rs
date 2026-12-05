//! Tree-of-Thought reasoning methods for AgentClient: deprecated, the MCP
//! server has no reasoning tool.

use crate::error::{Error, Result};
use crate::types::*;

use super::AgentClient;

/// Name of the tool these methods used to call; the server never had it.
const REASONING_TOOL: &str = "reason_tree_of_thought";

impl AgentClient {
    /// Tree-of-Thought reasoning: not available.
    ///
    /// The MCP server has no reasoning tool, so this always returns
    /// [`Error::ToolNotFound`] once `problem` is valid, without calling the
    /// server.
    #[deprecated(
        since = "0.19.0",
        note = "the MCP server has no reasoning tool: this always returns \
                Error::ToolNotFound. Removed in the next major version; ask a model \
                through HttpClient::chat() instead."
    )]
    pub async fn reason(&mut self, problem: &str) -> Result<ReasoningResult> {
        #[allow(deprecated)]
        self.reason_with_options(problem, ReasoningOptions::default())
            .await
    }

    /// Tree-of-Thought reasoning with options: not available.
    ///
    /// Validates its arguments, then returns [`Error::ToolNotFound`]: the MCP
    /// server has no reasoning tool.
    #[deprecated(
        since = "0.19.0",
        note = "the MCP server has no reasoning tool: this always returns \
                Error::ToolNotFound. Removed in the next major version; ask a model \
                through HttpClient::chat() instead."
    )]
    pub async fn reason_with_options(
        &mut self,
        problem: &str,
        options: ReasoningOptions,
    ) -> Result<ReasoningResult> {
        if problem.trim().is_empty() {
            return Err(Error::validation_field(
                "Problem cannot be empty",
                "problem",
            ));
        }

        let depth = options.depth.unwrap_or(3);
        let branches = options.branches.unwrap_or(3);

        if !(1..=10).contains(&depth) {
            return Err(Error::validation_field(
                "Depth must be between 1 and 10",
                "depth",
            ));
        }
        if !(1..=10).contains(&branches) {
            return Err(Error::validation_field(
                "Branches must be between 1 and 10",
                "branches",
            ));
        }

        Err(Error::ToolNotFound(REASONING_TOOL.to_string()))
    }
}
