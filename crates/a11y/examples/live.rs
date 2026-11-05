//! Live check against a real Wayland session: `cargo run -p gui-ssh-a11y --example live -- ARGS`.
//!
//! Flags first, then commands run in order in one process (ids live in the process):
//!   --frame WxH     captured frame size   (default 1920x1080)
//!   --screen WxH    logical screen size   (default 1536x864)
//!   --readonly      refuse to turn accessibility on
//! Commands:
//!   tree [APP]            controls of the active window or APP
//!   text-tree [APP]       same, plus labels
//!   find APP ROLE NAME    "-" skips a field
//!   press APP NAME        find the best NAME match, run its default action
//!   read APP ROLE NAME    print the best match's text
//!   sleep MS

use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use gui_ssh_a11y::{A11y, Query, Select, WindowSel};
use gui_ssh_geometry::{MAX_SHOT, Mapper, ScreenRect, Size};

fn size(s: &str) -> Result<(u32, u32)> {
    let (w, h) = s.split_once('x').ok_or_else(|| anyhow::anyhow!("expected WxH, got {s}"))?;
    Ok((w.parse()?, h.parse()?))
}

fn window(app: &str) -> WindowSel {
    if app == "-" { WindowSel::Active } else { WindowSel::Named(app.to_owned()) }
}

fn field(s: &str) -> Option<String> {
    (s != "-").then(|| s.to_owned())
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into())).init();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let (mut frame, mut screen, mut readonly) = ((1920, 1080), (1536, 864), false);
    while let Some(flag) = args.first().filter(|a| a.starts_with("--")).cloned() {
        args.remove(0);
        match flag.as_str() {
            "--frame" => frame = size(&args.remove(0))?,
            "--screen" => screen = size(&args.remove(0))?,
            "--readonly" => readonly = true,
            _ => bail!("unknown flag {flag}"),
        }
    }
    let rect = ScreenRect { x: 0.0, y: 0.0, width: f64::from(screen.0), height: f64::from(screen.1) };
    let mapper = Mapper::new(Size::new(frame.0, frame.1), rect, MAX_SHOT);
    let a11y = if readonly { A11y::connect_if_enabled().await? } else { A11y::connect().await? };

    let mut it = args.into_iter();
    while let Some(cmd) = it.next() {
        let mut next = || it.next().unwrap_or_else(|| "-".to_owned());
        let started = Instant::now();
        match cmd.as_str() {
            "tree" | "text-tree" => {
                let q = Query { window: window(&next()), select: Select::Outline { include_text: cmd == "text-tree" }, max: 150 };
                let r = a11y.query(q, Some(mapper)).await?;
                println!("{}-- {} nodes in {} ms", r.text, r.nodes_walked, r.elapsed_ms);
            }
            "find" => {
                let (app, role, name) = (next(), next(), next());
                let q = Query { window: window(&app), select: Select::Find { role: field(&role), name: field(&name) }, max: 10 };
                let r = a11y.query(q, Some(mapper)).await?;
                println!("{}-- {} nodes in {} ms", r.text, r.nodes_walked, r.elapsed_ms);
            }
            "press" | "read" => {
                let (app, role, name) = if cmd == "press" { (next(), "-".to_owned(), next()) } else { (next(), next(), next()) };
                let q = Query { window: window(&app), select: Select::Find { role: field(&role), name: field(&name) }, max: 1 };
                let r = a11y.query(q, Some(mapper)).await?;
                let Some(e) = r.elements.first() else { bail!("no match for {name}\n{}", r.text) };
                if cmd == "press" {
                    let acted = a11y.act(&e.id, None).await?;
                    println!(
                        "pressed {} \"{}\" bbox={:?}: {}",
                        e.id,
                        e.name,
                        acted.bbox,
                        matches!(acted.performed, gui_ssh_a11y::Performed::Done(_))
                    );
                } else {
                    let (text, cut) = a11y.text(&e.id, 400).await?;
                    println!("text of {} \"{}\"{}: {text:?}", e.id, e.name, if cut { " (cut)" } else { "" });
                }
            }
            "sleep" => tokio::time::sleep(Duration::from_millis(next().parse()?)).await,
            other => bail!("unknown command {other}"),
        }
        println!("   [{cmd} took {} ms]", started.elapsed().as_millis());
    }
    Ok(())
}
