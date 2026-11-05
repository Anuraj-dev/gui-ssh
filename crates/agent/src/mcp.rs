//! MCP tools named after Anthropic's computer-use actions. Coordinates are pixels in the most
//! recent screenshot; gui-ssh maps them to the live screen.

use std::future::Future;

use base64::Engine;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::schemars::{self, JsonSchema};
use rmcp::{ErrorData, ServerHandler, tool, tool_handler, tool_router};
use serde::Deserialize;

use crate::actions::{Desktop, ScrollDirection, Shot};
use crate::settle::{Look, act_and_look, describe};
use crate::wait::WaitSpec;
use gui_ssh_input::Button;

const INSTRUCTIONS: &str = "Drives a live Linux desktop that a human may be watching. Call screenshot first; \
all coordinates are [x, y] pixels in the latest screenshot. Every input action (clicks, drag, type, key, scroll, \
mouse_move) returns a fresh screenshot of the same size once the screen has reacted and settled (waiting at most \
~1.5 s, or ~0.15 s if nothing changes), so you do not need a separate screenshot call. Pass screenshot=false to \
skip it when chaining actions (for example type, then key Return). Call wait if a slow app needs longer. If an \
action fails with 'human has control', the human took over in the Viewer: stop sending input, keep taking \
screenshots, and continue only once input is accepted again. The Target's text clipboard: \
clipboard_write sets it (then press ctrl+v); clipboard_read returns text you copied yourself (press ctrl+c, \
then call clipboard_read). For apps that expose \
accessibility (most Qt/GTK apps; Chrome does not), ui_tree, ui_find and ui_act see and press controls by \
role and name without guessing pixels; fall back to screenshots and clicks when they find nothing.";

#[derive(Deserialize, JsonSchema)]
pub struct At {
    /// [x, y] in screenshot pixels.
    coordinate: [i64; 2],

    /// Default true: return a screenshot once the screen settles. False: return text only.
    screenshot: Option<bool>,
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

    /// Default true: return a screenshot once the screen settles. False: return text only.
    screenshot: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Text {
    /// Text to type literally; newlines press Return.
    text: String,

    /// Default true: return a screenshot once the screen settles. False: return text only.
    screenshot: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ClipboardText {
    /// Plain text, at most 1 MiB.
    text: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct Keys {
    /// xdotool-style key or combo, e.g. "Return", "ctrl+s", "ctrl+shift+t", "alt+F4". Separate several
    /// with spaces to press them in sequence.
    text: String,

    /// Default true: return a screenshot once the screen settles. False: return text only.
    screenshot: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Scroll {
    /// [x, y] in screenshot pixels to scroll over.
    coordinate: [i64; 2],
    scroll_direction: ScrollDirection,
    /// Number of wheel notches (1-50).
    scroll_amount: u32,

    /// Default true: return a screenshot once the screen settles. False: return text only.
    screenshot: Option<bool>,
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

#[derive(Deserialize, JsonSchema)]
pub struct UiTree {
    /// App or window to outline (matches app name, window title or class, case-insensitive). Default: the active window.
    app: Option<String>,
    /// Also list labels and other text (default false: controls only).
    include_text: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
pub struct UiFind {
    /// Role to match, e.g. "button", "text", "menu item", "check box" (substring, case-insensitive).
    role: Option<String>,
    /// Accessible name to match, e.g. "Save" (substring, case-insensitive; best matches first).
    name: Option<String>,
    /// App or window to search. Default: the active window.
    app: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct UiAct {
    /// Element id from the latest ui_tree / ui_find of that window (e.g. "e12"). A new ui_tree / ui_find invalidates older ids.
    id: String,
    /// Action name as listed in brackets, e.g. "Toggle". Default: the first action that is not SetFocus;
    /// elements with none are clicked at their centre.
    action: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct UiText {
    /// Element id from the latest ui_tree / ui_find.
    id: String,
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

    #[tool(
        description = "Outline the controls of the active window (or `app`) from the accessibility tree: one line per element \
`id role \"name\" {states} [actions] x,y WxH`, boxes in screenshot pixels (no-box if unknown). Compact and capped; \
ids are valid until the next ui_tree/ui_find of that window. Apps without accessibility (e.g. Chrome) yield little."
    )]
    async fn ui_tree(&self, Parameters(p): Parameters<UiTree>) -> ToolResult {
        text_result(self.desktop.ui_tree(p.app, p.include_text.unwrap_or(false)).await)
    }

    #[tool(
        description = "Find controls by role and/or name in the active window (or `app`). Same line format as ui_tree, best \
matches first, at most 25. Use the id with ui_act."
    )]
    async fn ui_find(&self, Parameters(p): Parameters<UiFind>) -> ToolResult {
        text_result(self.desktop.ui_find(p.role, p.name, p.app).await)
    }

    #[tool(
        description = "Press/toggle/activate an element by id from ui_tree/ui_find, through its accessibility action (no pointer \
needed, works even if the window is behind). Elements with no action are left-clicked at their centre. \
Take a screenshot or wait afterwards to see the result."
    )]
    async fn ui_act(&self, Parameters(p): Parameters<UiAct>) -> ToolResult {
        text_result(self.desktop.ui_act(p.id, p.action).await)
    }

    #[tool(description = "Read the text of an element (editor, terminal, label, text field) by id from ui_tree/ui_find; capped.")]
    async fn ui_text(&self, Parameters(p): Parameters<UiText>) -> ToolResult {
        text_result(self.desktop.ui_text(p.id).await)
    }

    #[tool(description = "Move the mouse pointer. Returns a screenshot (screenshot=false to skip); the screen usually does not react, so this takes ~0.15 s.")]
    async fn mouse_move(&self, Parameters(p): Parameters<At>) -> ToolResult {
        self.act(p.screenshot, "moved", self.desktop.mouse_move(p.coordinate)).await
    }

    #[tool(description = "Left-click at a point. Returns a screenshot once the screen settles; you need no separate screenshot call (screenshot=false to skip).")]
    async fn left_click(&self, Parameters(p): Parameters<At>) -> ToolResult {
        self.act(p.screenshot, "left-clicked", self.desktop.click(Button::Left, p.coordinate, 1)).await
    }

    #[tool(description = "Right-click at a point. Returns a screenshot once the screen settles (screenshot=false to skip).")]
    async fn right_click(&self, Parameters(p): Parameters<At>) -> ToolResult {
        self.act(p.screenshot, "right-clicked", self.desktop.click(Button::Right, p.coordinate, 1)).await
    }

    #[tool(description = "Double-click at a point. Returns a screenshot once the screen settles (screenshot=false to skip).")]
    async fn double_click(&self, Parameters(p): Parameters<At>) -> ToolResult {
        self.act(p.screenshot, "double-clicked", self.desktop.click(Button::Left, p.coordinate, 2)).await
    }

    #[tool(description = "Press the left button at start_coordinate, drag to coordinate, release. Returns a screenshot once the screen settles (screenshot=false to skip).")]
    async fn left_click_drag(&self, Parameters(p): Parameters<Drag>) -> ToolResult {
        self.act(p.screenshot, "dragged", self.desktop.drag(p.start_coordinate, p.coordinate)).await
    }

    #[tool(name = "type", description = "Type text into the focused window using the Target's keyboard layout. Returns a screenshot once the screen settles; pass screenshot=false when another action follows, e.g. a key press.")]
    async fn type_text(&self, Parameters(p): Parameters<Text>) -> ToolResult {
        self.act(p.screenshot, "typed", self.desktop.type_text(&p.text)).await
    }

    #[tool(description = "Press a key or key combo. Returns a screenshot once the screen settles (screenshot=false to skip).")]
    async fn key(&self, Parameters(p): Parameters<Keys>) -> ToolResult {
        self.act(p.screenshot, "pressed", self.desktop.key(&p.text)).await
    }

    #[tool(
        description = "Set the Target's clipboard to text, replacing whatever the human copied (it is not restored). \
Follow with key ctrl+v (ctrl+shift+v in a terminal) to paste it. Plain text only, 1 MiB max. Refused while the human has control."
    )]
    async fn clipboard_write(&self, Parameters(p): Parameters<ClipboardText>) -> ToolResult {
        let bytes = p.text.len();
        // Nothing visible changes, so no screenshot.
        self.act(Some(false), &format!("clipboard set ({bytes} bytes)"), self.desktop.clipboard_write(&p.text)).await
    }

    #[tool(
        description = "Read the Target's clipboard as text. Only text your own actions put there is returned: copy it first \
(key ctrl+c) and call this right after, before other input. What the human copied earlier is never shown, and a password \
manager's copy is always refused. Plain text only, 1 MiB max. Refused while the human has control."
    )]
    async fn clipboard_read(&self) -> ToolResult {
        text_result(self.desktop.clipboard_read().await)
    }

    #[tool(description = "Scroll the mouse wheel over a point. Returns a screenshot once the screen settles (screenshot=false to skip).")]
    async fn scroll(&self, Parameters(p): Parameters<Scroll>) -> ToolResult {
        self.act(p.screenshot, "scrolled", self.desktop.scroll(p.coordinate, p.scroll_direction, p.scroll_amount)).await
    }
}

impl AgentSurface {
    /// Runs an input action; unless `screenshot` is false, also returns the settled screen. A
    /// refused action returns its error text at once, with no screenshot.
    async fn act(&self, screenshot: Option<bool>, what: &str, action: impl Future<Output = anyhow::Result<()>>) -> ToolResult {
        let look = wants_screenshot(screenshot);
        let desktop = &self.desktop;
        let result = act_and_look(look, || desktop.baseline(), action, |base| desktop.settled(base)).await;
        Ok(match result {
            Err(e) => failed(e),
            Ok(Look::Skipped) => CallToolResult::success(vec![ContentBlock::text(what)]),
            Ok(Look::Shot(settled)) => shot_result(&settled.shot, &describe(what, &settled)),
            Ok(Look::Failed(e)) => {
                tracing::info!("screenshot after {what} failed: {e:#}");
                CallToolResult::success(vec![ContentBlock::text(format!("{what}; screenshot failed: {e:#}"))])
            }
        })
    }
}

/// The `screenshot` argument of input tools: on unless the Agent says otherwise.
fn wants_screenshot(arg: Option<bool>) -> bool {
    arg.unwrap_or(true)
}

#[tool_handler]
impl ServerHandler for AgentSurface {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(INSTRUCTIONS)
    }
}

/// Action failures are tool errors (the Agent reads and reacts), not protocol errors.
fn text_result(result: anyhow::Result<String>) -> ToolResult {
    Ok(match result {
        Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn screenshot_defaults_to_on() {
        let at: At = serde_json::from_value(json!({"coordinate": [1, 2]})).unwrap();
        assert!(wants_screenshot(at.screenshot));
        let off: Text = serde_json::from_value(json!({"text": "hi", "screenshot": false})).unwrap();
        assert!(!wants_screenshot(off.screenshot));
        let keys: Keys = serde_json::from_value(json!({"text": "Return"})).unwrap();
        assert!(wants_screenshot(keys.screenshot));
    }
}
