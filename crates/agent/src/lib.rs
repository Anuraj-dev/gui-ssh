//! The Agent surface: computer-use actions on the Target's desktop, served over MCP.

mod actions;
mod change;
mod events;
mod mcp;
mod settle;
mod wait;

pub use actions::{Desktop, ScrollDirection, Shot};
pub use events::{ActionKind, Activity, AgentEvent, Outcome};
pub use mcp::AgentSurface;
