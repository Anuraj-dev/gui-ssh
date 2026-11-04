//! `gui-ssh act`: run Agent actions from the command line, through the same action layer as MCP.
//! Each argument is one JSON action, e.g. `{"action":"left_click","coordinate":[640,400]}`.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use gui_ssh_agent::{Desktop, ScrollDirection, Shot};
use gui_ssh_input::Button;
use serde::Deserialize;

use crate::session::Session;

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Act {
    Screenshot { out: PathBuf },
    Zoom { region: [i64; 4], out: PathBuf },
    MouseMove { coordinate: [i64; 2] },
    LeftClick { coordinate: [i64; 2] },
    RightClick { coordinate: [i64; 2] },
    DoubleClick { coordinate: [i64; 2] },
    LeftClickDrag { start_coordinate: [i64; 2], coordinate: [i64; 2] },
    Type { text: String },
    Key { text: String },
    Scroll { coordinate: [i64; 2], scroll_direction: ScrollDirection, scroll_amount: u32 },
    Wait { ms: u64 },
}

pub async fn run(actions: &[String]) -> Result<()> {
    let acts = actions
        .iter()
        .map(|a| serde_json::from_str::<Act>(a).with_context(|| format!("bad action {a}")))
        .collect::<Result<Vec<_>>>()?;
    let session = Session::open().await?;
    let desktop = session.desktop();
    let mut result = Ok(());
    for act in acts {
        println!("{act:?}");
        if let Err(e) = perform(&desktop, act).await {
            result = Err(e);
            break;
        }
    }
    session.close().await?;
    result
}

async fn perform(desktop: &Desktop, act: Act) -> Result<()> {
    match act {
        Act::Screenshot { out } => save(desktop.screenshot().await?, &out),
        Act::Zoom { region, out } => save(desktop.zoom(region).await?, &out),
        Act::MouseMove { coordinate } => desktop.mouse_move(coordinate).await,
        Act::LeftClick { coordinate } => desktop.click(Button::Left, coordinate, 1).await,
        Act::RightClick { coordinate } => desktop.click(Button::Right, coordinate, 1).await,
        Act::DoubleClick { coordinate } => desktop.click(Button::Left, coordinate, 2).await,
        Act::LeftClickDrag { start_coordinate, coordinate } => desktop.drag(start_coordinate, coordinate).await,
        Act::Type { text } => desktop.type_text(&text).await,
        Act::Key { text } => desktop.key(&text).await,
        Act::Scroll { coordinate, scroll_direction, scroll_amount } => {
            desktop.scroll(coordinate, scroll_direction, scroll_amount).await
        }
        Act::Wait { ms } => {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            Ok(())
        }
    }
}

fn save(shot: Shot, out: &PathBuf) -> Result<()> {
    std::fs::write(out, &shot.jpeg).with_context(|| format!("write {}", out.display()))?;
    println!("  -> {} {}x{}", out.display(), shot.size.width, shot.size.height);
    Ok(())
}
