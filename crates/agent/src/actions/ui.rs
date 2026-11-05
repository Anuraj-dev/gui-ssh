//! Accessibility actions: see and press UI elements by role and name. A thin layer over
//! `gui-ssh-a11y` that adds what only the Agent surface knows: the takeover gate, the screenshot
//! mapper, the click fallback, and the Viewer events.

use std::sync::Arc;

use anyhow::{Result, bail};
use gui_ssh_a11y::{A11y, Acted, MAX_TEXT_CHARS, NoAction, Performed, Query, Select, WindowSel};
use gui_ssh_input::Button;

use super::Desktop;
use crate::events::Action;

/// Most elements a `ui_tree` lists / a `ui_find` returns.
const TREE_MAX: usize = 150;
const FIND_MAX: usize = 25;

impl Desktop {
    /// Turns accessibility on and connects, logging what it did. Run once at startup so the
    /// first `ui_*` call is fast; failure is only a warning because the Agent can still use pixels.
    pub async fn enable_accessibility(&self) {
        if let Err(e) = self.a11y().await {
            tracing::warn!("accessibility tools unavailable: {e:#}");
        }
    }

    /// The accessibility session, connected on first use (a failed attempt is retried next time).
    async fn a11y(&self) -> Result<Arc<A11y>> {
        let a11y = self.ui.get_or_try_init(|| async { A11y::connect().await.map(Arc::new) }).await?;
        Ok(Arc::clone(a11y))
    }

    /// Outline of the active window, or of the named app's window.
    pub async fn ui_tree(&self, app: Option<String>, include_text: bool) -> Result<String> {
        self.ui_query(app, Select::Outline { include_text }, TREE_MAX).await
    }

    /// Elements whose role and/or name contain the given text.
    pub async fn ui_find(&self, role: Option<String>, name: Option<String>, app: Option<String>) -> Result<String> {
        let clean = |s: Option<String>| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        let (role, name) = (clean(role), clean(name));
        if role.is_none() && name.is_none() {
            bail!("give a role and/or a name to look for (or use ui_tree to list the window)");
        }
        self.ui_query(app, Select::Find { role, name }, FIND_MAX).await
    }

    async fn ui_query(&self, app: Option<String>, select: Select, max: usize) -> Result<String> {
        let a11y = self.a11y().await?;
        let window = match app.map(|a| a.trim().to_owned()).filter(|a| !a.is_empty()) {
            Some(name) => WindowSel::Named(name),
            None => WindowSel::Active,
        };
        let report = a11y.query(Query { window, select, max }, self.mapper().await.ok()).await?;
        Ok(report.text)
    }

    /// Runs the element's action (DoAction): by name, else its default. Elements with nothing
    /// to run are clicked at their centre instead, through the ordinary click so it shows in the
    /// Viewer like any other.
    pub async fn ui_act(&self, id: String, action: Option<String>) -> Result<String> {
        let a11y = self.a11y().await?;
        let (role, name) = a11y.describe(&id).await?;
        let result = self.ui_do(&a11y, &id, action.as_deref()).await;
        match result {
            Err(e) if action.is_none() && e.is::<NoAction>() => self.ui_click(&a11y, &id, role, &name).await,
            result => {
                let (at, label) = match &result {
                    Ok(acted) => (acted.bbox.map(|b| b.center()), format!("{} \"{}\"", performed_name(&acted.performed), acted.name)),
                    Err(_) => (None, format!("ui_act {role} \"{name}\"")),
                };
                self.report(Action::Ui { at, label: &label }, &result).await;
                Ok(describe_acted(&id, &result?))
            }
        }
    }

    /// DoAction needs no pointer, but it is still input to the Target, so the human's takeover applies.
    async fn ui_do(&self, a11y: &A11y, id: &str, action: Option<&str>) -> Result<Acted> {
        let _busy = self.busy.lock().await;
        self.gate()?;
        a11y.act(id, action).await
    }

    async fn ui_click(&self, a11y: &A11y, id: &str, role: &str, name: &str) -> Result<String> {
        let rect = a11y.locate(id, self.mapper().await?).await?;
        let at = rect.center();
        self.click(Button::Left, at, 1).await?;
        Ok(format!("{id} {role} \"{name}\" has no accessible action; left-clicked its centre [{}, {}]", at[0], at[1]))
    }

    /// Text content of an element (an editor, a terminal, a label), capped.
    pub async fn ui_text(&self, id: String) -> Result<String> {
        let (text, cut) = self.a11y().await?.text(&id, MAX_TEXT_CHARS).await?;
        Ok(if cut { format!("{text}\n[cut at {MAX_TEXT_CHARS} characters]") } else { text })
    }
}

fn performed_name(p: &Performed) -> &str {
    match p {
        Performed::Done(name) | Performed::Sent(name) => name,
    }
}

fn describe_acted(id: &str, acted: &Acted) -> String {
    let what = format!("{id} {} \"{}\"", acted.role, acted.name);
    match &acted.performed {
        Performed::Done(action) => format!("{action} done on {what}"),
        Performed::Sent(action) => {
            format!("sent {action} to {what}; the app did not reply in time (a dialog may be open): take a screenshot")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acted(performed: Performed) -> Acted {
        Acted { performed, role: "button", name: "Seven".into(), bbox: None }
    }

    #[test]
    fn replies_name_the_element_and_flag_unanswered_actions() {
        assert_eq!(describe_acted("e17", &acted(Performed::Done("Press".into()))), "Press done on e17 button \"Seven\"");
        let sent = describe_acted("e17", &acted(Performed::Sent("Press".into())));
        assert!(sent.starts_with("sent Press to e17 button \"Seven\"") && sent.contains("screenshot"));
    }
}
