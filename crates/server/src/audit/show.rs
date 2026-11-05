//! `gui-ssh log`: print the recent Agent actions from the audit file, optionally following it.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Args as ClapArgs;

use super::line::Record;
use super::sink::{self, old_path};

const FOLLOW_POLL: Duration = Duration::from_millis(500);

#[derive(ClapArgs)]
pub struct Args {
    /// How many of the most recent actions to print.
    #[arg(short = 'n', long, default_value_t = 20)]
    lines: usize,
    /// Keep running and print new actions as they happen.
    #[arg(short, long)]
    follow: bool,
}

pub async fn run(args: Args) -> Result<()> {
    let path = sink::default_path()?;
    for line in recent(&path, args.lines)? {
        println!("{}", render(&line));
    }
    if args.follow {
        follow(&path).await?;
    }
    Ok(())
}

/// The last `n` lines, reaching into the rotated file when the current one is short.
fn recent(path: &Path, n: usize) -> Result<Vec<String>> {
    let mut lines = read_lines(path)?;
    if lines.len() < n {
        let mut older = read_lines(&old_path(path))?;
        older.append(&mut lines);
        lines = older;
    }
    Ok(lines.split_off(lines.len().saturating_sub(n)))
}

/// A missing file is an empty log: nothing has been recorded yet.
fn read_lines(path: &Path) -> Result<Vec<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text.lines().map(str::to_owned).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

/// Prints lines as they are appended. A rotation is followed: the old file is drained to its end
/// before the fresh one is read from the start.
async fn follow(path: &Path) -> Result<()> {
    let mut current = open_at_end(path)?;
    let mut partial = String::new();
    loop {
        if let Some((file, _)) = current.as_mut() {
            drain(file, &mut partial);
        }
        let on_disk = fs::metadata(path).ok().map(|m| m.ino());
        match (&current, on_disk) {
            (Some((_, ino)), Some(disk)) if *ino != disk => {
                current = open_at_start(path)?;
                partial.clear();
            }
            (None, Some(_)) => current = open_at_start(path)?,
            _ => {}
        }
        tokio::time::sleep(FOLLOW_POLL).await;
    }
}

fn open_at_end(path: &Path) -> Result<Option<(File, u64)>> {
    let Some((mut file, ino)) = open(path)? else { return Ok(None) };
    file.seek(SeekFrom::End(0))?;
    Ok(Some((file, ino)))
}

fn open_at_start(path: &Path) -> Result<Option<(File, u64)>> {
    open(path)
}

fn open(path: &Path) -> Result<Option<(File, u64)>> {
    match File::open(path) {
        Ok(file) => {
            let ino = file.metadata()?.ino();
            Ok(Some((file, ino)))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("open {}", path.display())),
    }
}

/// Prints every complete line `file` has beyond its position; a half-written one waits in `partial`.
fn drain(file: &mut File, partial: &mut String) {
    let mut chunk = String::new();
    if file.read_to_string(&mut chunk).is_err() {
        return;
    }
    partial.push_str(&chunk);
    while let Some(end) = partial.find('\n') {
        println!("{}", render(&partial[..end]));
        partial.drain(..=end);
    }
}

/// One line for people: `time  kind  outcome  (x, y)  label`. Lines this version cannot parse
/// are shown as they are.
pub fn render(line: &str) -> String {
    let Ok(r) = serde_json::from_str::<Record>(line) else { return line.to_owned() };
    if let Some(skipped) = r.skipped {
        return format!("{}  -- {skipped} action(s) were not recorded (the log writer fell behind)", r.ts);
    }
    let points = r.points.unwrap_or_default();
    let at = points.iter().map(|[x, y]| format!("({x:.2}, {y:.2})")).collect::<Vec<_>>().join(" -> ");
    let outcome = r.outcome.unwrap_or_default();
    let label = r.label.unwrap_or_default();
    let mut out = format!("{}  {:<12} {:<8}", r.ts, r.kind, outcome);
    if !at.is_empty() {
        out.push_str(&format!(" {at}"));
    }
    if !label.is_empty() {
        out.push_str(&format!("  {label}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_prints_time_kind_outcome_points_and_label() {
        let line = r#"{"ts":"2023-11-14T22:13:20.123Z","kind":"drag","outcome":"done","points":[[0.1,0.2],[0.5,0.25]],"label":"drag"}"#;
        assert_eq!(render(line), "2023-11-14T22:13:20.123Z  drag         done     (0.10, 0.20) -> (0.50, 0.25)  drag");
    }

    #[test]
    fn keys_without_points_and_lagged_markers_read_plainly() {
        let key = r#"{"ts":"T","kind":"key","outcome":"refused","points":[],"label":"ctrl+s"}"#;
        assert_eq!(render(key), "T  key          refused   ctrl+s");
        let lagged = r#"{"ts":"T","kind":"lagged","skipped":36}"#;
        assert!(render(lagged).contains("36 action(s) were not recorded"));
    }

    #[test]
    fn unparseable_lines_pass_through() {
        assert_eq!(render("garbage"), "garbage");
    }

    #[test]
    fn recent_reaches_into_the_rotated_file_and_keeps_the_newest() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("actions.jsonl");
        fs::write(old_path(&path), "1\n2\n3\n").unwrap();
        fs::write(&path, "4\n5\n").unwrap();
        assert_eq!(recent(&path, 4).unwrap(), ["2", "3", "4", "5"]);
        assert_eq!(recent(&path, 1).unwrap(), ["5"]);
        assert_eq!(recent(&path, 99).unwrap(), ["1", "2", "3", "4", "5"]);
    }

    #[test]
    fn a_missing_log_is_empty() {
        let root = tempfile::tempdir().unwrap();
        assert!(recent(&root.path().join("actions.jsonl"), 5).unwrap().is_empty());
    }

    #[test]
    fn drain_holds_back_a_half_written_line() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("f");
        fs::write(&path, "{\"ts\":\"T\",\"kind\":\"key\"}\n{\"ts\":").unwrap();
        let mut file = File::open(&path).unwrap();
        let mut partial = String::new();
        drain(&mut file, &mut partial);
        assert_eq!(partial, "{\"ts\":");
    }
}
