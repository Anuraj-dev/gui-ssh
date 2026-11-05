//! MCP tools named after Anthropic's computer-use actions. Coordinates are pixels in the most
//! recent screenshot; gui-ssh maps them to the live screen.

use base64::Engine;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::schemars::{self, JsonSchema};
use rmcp::{ErrorData, ServerHandler, tool, tool_handler, tool_router};
use serde::Deserialize;

use crate::actions::{Desktop, ScrollDirection, Shot};
use crate::wait::WaitSpec;
use gui_ssh_input::Button;

const INSTRUCTIONS: &str = "Drives a live Linux desktop that a human may be watching. Call screenshot first; \
all coordinates are [x, y] pixels in the latest screenshot. Actions do not return a screenshot: take one to \
see the result, or call wait to block until the screen reacts and get one back. If an action fails with 'human has control', the human took over in the Viewer: stop sending \
input, keep taking screenshots, and continue only once input is accepted again.";

#[derive(Deserialize, JsonSchema)]
pub struct At {
    /// [x, y] in screenshot pixels.
    coordinate: [i64; 2],
}

#[derive(Deserialize, JsonSchema)]
pub struct Region {
    /// [x0, y0, x1, y1] in screenshot pixels: top-left and bottom-right corners.
    region: [i64; 4],
}

#[derive(Deserialize, JsonSchema)]
pub struct Drag {
    /// Where the drag starts, [x, y] in screenshot pixels.
    start_coordinate: [i64; 2],
    /// Where the drag ends, [x, y] in screenshot pixels.
    coordinate: [i64; 2],
}

#[derive(Deserialize, JsonSchema)]
pub struct Text {
    /// Text to type literally; newlines press Return.
    text: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct Keys {
    /// xdotool-style key or combo, e.g. "Return", "ctrl+s", "ctrl+shift+t", "alt+F4". Separate several
    /// with spaces to press them in sequence.
    text: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct Scroll {
    /// [x, y] in screenshot pixels to scroll over.
    coordinate: [i64; 2],
    scroll_direction: ScrollDirection,
    /// Number of wheel notches (1-50).
    scroll_amount: u32,
}

#[derive(Deserialize, JsonSchema)]
pub struct Wait {
    /// Seconds to wait, 0-10 (longer values are capped at 10). Default 2.
    duration: Option<f64>,
    /// Default true: return as soon as the screen (or region) changes and then stops moving.
    /// False: sleep for the full duration.
    until_change: Option<bool>,
    /// [x0, y0, x1, y1] in screenshot pixels: only changes inside this region count.
    region: Option<[i64; 4]>,
}

/// One MCP session's view of the shared [`Desktop`].
#[derive(Clone)]
pub struct AgentSurface {
    desktop: Desktop,
}

impl AgentSurface {
    pub fn new(desktop: Desktop) -> Self {
        Self { desktop }
    }
}

type ToolResult = Result<CallToolResult, ErrorData>;

#[tool_router]
impl AgentSurface {
    #[tool(description = "Capture the whole screen (downscaled to fit 1280x800). Works even while the human has control.")]
    async fn screenshot(&self) -> ToolResult {
        image(self.desktop.screenshot().await, "screenshot")
    }

    #[tool(description = "Capture a region of the latest screenshot at up to full screen resolution, to read small text.")]
    async fn zoom(&self, Parameters(p): Parameters<Region>) -> ToolResult {
        image(self.desktop.zoom(p.region).await, "zoomed region")
    }

    #[tool(
        description = "Wait for the screen to react, then return a full screenshot plus 'changed after N s' or 'no change in N s'. \
By default (until_change=true) returns as soon as the screen, or only `region`, differs meaningfully from \
how it looked when called and has stopped moving for ~150 ms, or after `duration` seconds (default 2, max 10). \
A blinking text cursor or the mouse pointer does not count as a change. With until_change=false it just \
sleeps. Use it after an action instead of sleeping and taking screenshots. Works even while the human has control."
    )]
    async fn wait(&self, Parameters(p): Parameters<Wait>) -> ToolResult {
        let spec = match WaitSpec::new(p.duration, p.until_change, p.region) {
            Ok(spec) => spec,
            Err(e) => return Ok(failed(e)),
        };
        Ok(match self.desktop.wait(spec).await {
            Ok((shot, outcome)) => shot_result(&shot, &outcome.describe()),
            Err(e) => failed(e),
        })
    }

    #[tool(description = "Move the mouse pointer.")]
    async fn mouse_move(&self, Parameters(p): Parameters<At>) -> ToolResult {
        done(self.desktop.mouse_move(p.coordinate).await, "moved")
    }

    #[tool(description = "Left-click at a point.")]
    async fn left_click(&self, Parameters(p): Parameters<At>) -> ToolResult {
        done(self.desktop.click(Button::Left, p.coordinate, 1).await, "left-clicked")
    }

    #[tool(description = "Right-click at a point.")]
    async fn right_click(&self, Parameters(p): Parameters<At>) -> ToolResult {
        done(self.desktop.click(Button::Right, p.coordinate, 1).await, "right-clicked")
    }

    #[tool(description = "Double-click at a point.")]
    async fn double_click(&self, Parameters(p): Parameters<At>) -> ToolResult {
        done(self.desktop.click(Button::Left, p.coordinate, 2).await, "double-clicked")
    }

    #[tool(description = "Press the left button at start_coordinate, drag to coordinate, release.")]
    async fn left_click_drag(&self, Parameters(p): Parameters<Drag>) -> ToolResult {
        done(self.desktop.drag(p.start_coordinate, p.coordinate).await, "dragged")
    }

    #[tool(name = "type", description = "Type text into the focused window using the Target's keyboard layout.")]
    async fn type_text(&self, Parameters(p): Parameters<Text>) -> ToolResult {
        done(self.desktop.type_text(&p.text).await, "typed")
    }

    #[tool(description = "Press a key or key combo.")]
    async fn key(&self, Parameters(p): Parameters<Keys>) -> ToolResult {
        done(self.desktop.key(&p.text).await, "pressed")
    }

    #[tool(description = "Scroll the mouse wheel over a point.")]
    async fn scroll(&self, Parameters(p): Parameters<Scroll>) -> ToolResult {
        done(self.desktop.scroll(p.coordinate, p.scroll_direction, p.scroll_amount).await, "scrolled")
    }
}

#[tool_handler]
impl ServerHandler for AgentSurface {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(INSTRUCTIONS)
    }
}

/// Action failures are tool errors (the Agent reads and reacts), not protocol errors.
fn done(result: anyhow::Result<()>, what: &str) -> ToolResult {
    Ok(match result {
        Ok(()) => CallToolResult::success(vec![ContentBlock::text(what)]),
        Err(e) => failed(e),
    })
}

fn image(result: anyhow::Result<Shot>, what: &str) -> ToolResult {
    Ok(match result {
        Ok(shot) => shot_result(&shot, &format!("{what}: {}x{} pixels", shot.size.width, shot.size.height)),
        Err(e) => failed(e),
    })
}

fn shot_result(shot: &Shot, text: &str) -> CallToolResult {
    CallToolResult::success(vec![
        ContentBlock::image(base64::engine::general_purpose::STANDARD.encode(&shot.jpeg), "image/jpeg"),
        ContentBlock::text(text),
    ])
}

fn failed(e: anyhow::Error) -> CallToolResult {
    tracing::info!("agent action refused or failed: {e:#}");
    CallToolResult::error(vec![ContentBlock::text(format!("{e:#}"))])
}
