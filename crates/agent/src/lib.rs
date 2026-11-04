//! The Agent surface: computer-use actions on the Target's desktop, served over MCP.

mod actions;
mod mcp;

pub use actions::{Desktop, ScrollDirection, Shot};
pub use mcp::AgentSurface;
