//! Acting on an element through AT-SPI: `DoAction` (no pointer, focus or raise needed) and
//! reading text. Every call first re-resolves the element, because ids outlive widgets.

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use atspi::Interface;
use zbus::Connection;

use crate::ids::Entry;
use crate::model::is_focus_action;
use crate::proxy;

/// An action that opens a modal dialog may not reply until it closes; the click has still
/// happened, so a missing reply is reported, not failed.
const ACTION_REPLY: Duration = Duration::from_secs(3);
/// Upper bound on text returned, whatever the Agent asks for.
pub const MAX_TEXT_CHARS: usize = 8000;

/// Why an element has nothing to run, so a caller can fall back to a click.
#[derive(Debug)]
pub struct NoAction;

impl std::fmt::Display for NoAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the element has no actions")
    }
}

impl std::error::Error for NoAction {}

pub enum Performed {
    /// The element ran this action.
    Done(String),
    /// The action was sent but the app did not reply in time (likely a dialog is now open).
    Sent(String),
}

/// Re-reads the element's role and name; a mismatch means the widget was replaced.
async fn verify(conn: &Connection, entry: &Entry) -> Result<()> {
    let acc = proxy::accessible(conn, &entry.obj).await?;
    let (role, name) = tokio::join!(acc.get_role(), acc.name());
    let gone = || anyhow!("element no longer exists; run ui_tree or ui_find again");
    let role = role.map_err(|_| gone())?;
    if role != entry.role || name.map_err(|_| gone())? != entry.name {
        bail!("element changed since the snapshot (role or name differs); run ui_tree or ui_find again");
    }
    Ok(())
}

/// Picks the action to run: the named one, else the first that is not merely "focus".
pub fn choose_action(names: &[String], wanted: Option<&str>) -> Result<usize> {
    if let Some(want) = wanted.map(str::trim).filter(|w| !w.is_empty()) {
        let want = want.to_lowercase();
        return names
            .iter()
            .position(|n| n.to_lowercase() == want)
            .or_else(|| names.iter().position(|n| n.to_lowercase().starts_with(&want)))
            .ok_or_else(|| anyhow!("no action \"{want}\"; this element offers: {}", names.join(", ")));
    }
    names.iter().position(|n| !is_focus_action(n)).ok_or_else(|| NoAction.into())
}

pub async fn do_action(conn: &Connection, entry: &Entry, wanted: Option<&str>) -> Result<Performed> {
    verify(conn, entry).await?;
    let has_actions = proxy::accessible(conn, &entry.obj).await?.get_interfaces().await?.contains(Interface::Action);
    if !has_actions {
        return Err(NoAction.into());
    }
    let action = proxy::action(conn, &entry.obj).await?;
    let names: Vec<String> = proxy::action_names(&action).await;
    let index = choose_action(&names, wanted)?;
    let name = names[index].clone();
    match tokio::time::timeout(ACTION_REPLY, action.do_action(i32::try_from(index)?)).await {
        Ok(Ok(true)) => Ok(Performed::Done(name)),
        Ok(Ok(false)) => bail!("the app declined action \"{name}\""),
        Ok(Err(e)) => Err(e).with_context(|| format!("action \"{name}\" failed")),
        Err(_) => Ok(Performed::Sent(name)),
    }
}

/// The element's text content (field value, label, terminal buffer), cut at `max_chars`.
pub async fn read_text(conn: &Connection, entry: &Entry, max_chars: usize) -> Result<(String, bool)> {
    verify(conn, entry).await?;
    let acc = proxy::accessible(conn, &entry.obj).await?;
    if !acc.get_interfaces().await?.contains(Interface::Text) {
        bail!("this element has no text content");
    }
    let text = proxy::text(conn, &entry.obj).await?;
    let total = text.character_count().await?;
    let want = i32::try_from(max_chars.min(MAX_TEXT_CHARS))?;
    let value = text.get_text(0, total.min(want)).await?;
    Ok((value, total > want))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn default_action_skips_set_focus() {
        assert_eq!(choose_action(&names(&["SetFocus", "Press"]), None).unwrap(), 1);
        assert_eq!(choose_action(&names(&["Press", "SetFocus"]), None).unwrap(), 0);
        assert!(choose_action(&names(&["SetFocus"]), None).unwrap_err().is::<NoAction>());
        assert!(choose_action(&[], None).unwrap_err().is::<NoAction>());
    }

    #[test]
    fn named_action_matches_case_insensitively_then_by_prefix() {
        let a = names(&["Press", "Toggle", "SetFocus"]);
        assert_eq!(choose_action(&a, Some("toggle")).unwrap(), 1);
        assert_eq!(choose_action(&a, Some("tog")).unwrap(), 1);
        assert_eq!(choose_action(&a, Some("setfocus")).unwrap(), 2, "asked for by name, so allowed");
        let err = choose_action(&a, Some("open")).unwrap_err().to_string();
        assert!(err.contains("Press, Toggle, SetFocus"), "{err}");
        assert_eq!(choose_action(&a, Some("  ")).unwrap(), 0, "blank means default");
    }
}
