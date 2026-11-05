# 19 - Clipboard sync (Viewer <-> Target, Agent <-> Target)

Question: how should gui-ssh share the clipboard (text first, images later) between the Viewer (Chrome on the operator machine) and the Target, and between the MCP Agent and the Target?
Target: Fedora 43, KWin 6.6.5, xdg-desktop-portal 1.20.4, xdg-desktop-portal-kde 6.6.5. Probed read-only on 2026-11-05; no portal session opened, clipboard never read or written.
Tags: [P] probed on Target, [S] source/docs read, [U] unverified, [I] inference.

## Recommendation (short)

Use the portal `org.freedesktop.portal.Clipboard` on the one RemoteDesktop session gui-ssh already opens. One daemon module owns the clipboard; the Viewer and the Agent are two clients of it. Do not use wl-clipboard (cannot work on this Target). No new consent dialog is expected.

- Viewer -> Target: let Chrome's `paste` event (no permission prompt) deliver the text; daemon does SetSelection, then injects Ctrl+V.
- Target -> Viewer: on a Ctrl+C sent from the Viewer, push the new selection to the Viewer, which calls `navigator.clipboard.writeText` inside the key's user-activation window; a "Pull clipboard" button is the fallback. No continuous background mirroring.
- Agent: `clipboard_write` (set selection), `clipboard_read` (fresh-copy rule, below). Read is refused for stale content and for password-manager content.

## Facts

### 1. xdg-desktop-portal Clipboard

- Frontend exports the interface on the Target [P]:
  ```
  $ busctl --user introspect org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Clipboard
  .RequestClipboard      method  oa{sv}   .SelectionRead  method os  h   .SelectionWrite method ou h
  .SelectionWriteDone    method  oub      .SetSelection   method oa{sv}
  .version property u 1   .SelectionOwnerChanged signal oa{sv}   .SelectionTransfer signal osu
  ```
- The KDE backend implements it [P]: `org.freedesktop.impl.portal.desktop.kde` exports `org.freedesktop.impl.portal.Clipboard` with the same methods, and `/usr/share/xdg-desktop-portal/portals/kde.portal` lists `org.freedesktop.impl.portal.Clipboard` in `Interfaces=`. Binary strings include `Tried enabling clipboard on non remote desktop session`, `Not a clipboard enabled session`, `Session closed while owning the clipboard, unsetting clipboard`, `Not restoring session as clipboard enabled doesn't match`.
- Semantics [S] https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Clipboard.html :
  - `RequestClipboard` "must be made before the session starts"; the result is `clipboard_enabled` in the `Start` response.
  - `SetSelection(session, {mime_types})` makes the session the owner; empty list clears. `SelectionTransfer(session, mime, serial)` signal when another client pastes: answer with `SelectionWrite(session, serial)` -> fd, write the bytes, close, `SelectionWriteDone(session, serial, success)`.
  - `SelectionRead(session, mime)` -> fd to read. `SelectionOwnerChanged` signal `{mime_types, session_is_owner}`.
  - All of these only work if clipboard access was granted when the session started. Serial lifetime is unspecified.
- Backend implementation [S] https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/raw/master/src/clipboard.cpp (read via a summarising fetch tool; quoted lines are from its output):
  - Uses `ext_data_control_v1` directly (a `DataControlDevice` on the seat), no KSystemClipboard. Mime types are arbitrary strings, no text-only limit, so images work.
  - `RequestClipboard` sets `remoteDesktopSession->setClipboardEnabled(true)` and connects `offerChanged` -> `SelectionOwnerChanged` for that session, emitted on every selection change, including clears and the session's own `SetSelection` (`session_is_owner=true`). No filtering of mime types, so `x-kde-passwordManagerHint` appears in `mime_types` like any other.
  - No consent prompt in the clipboard code. Primary selection is ignored (handler drops the offer).
  - `SelectionRead` checks session is clipboard-enabled and that the mime is in the current offer. Per the summary, the "requesting not offered format" error reply is created but not sent, so a read of an un-offered mime can leave the D-Bus call hanging [I, needs confirming]. Mitigation: only call SelectionRead with a mime from the last `SelectionOwnerChanged`, with a timeout.
  - Session close while owning the selection unsets it: text the Agent wrote disappears when gui-ssh exits.
- Consent / PermissionStore [S] https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/raw/master/src/remotedesktop.cpp : `Start` skips the dialog if `restored || isAppMegaAuthorized(app_id)`. Mega-authorization is the `kde-authorized`/`remote-desktop` entry containing "yes". The dialog constructor takes no clipboard argument. Clipboard enters only the restore-token match (`session->clipboardEnabled() != restoreData[clipboardEnabled]`) and is stored in restore data only when persist mode is not `NoPersist`. v0 uses `PersistMode::DoNot` and the grant is present [P]:
  ```
  $ busctl --user call org.freedesktop.impl.portal.PermissionStore ... List s kde-authorized
  as 1 "remote-desktop"
  $ ... Lookup ss kde-authorized remote-desktop
  a{sas}v 1 "dev.anuraj.GuiSsh" 1 "yes" y 0
  ```
  So requesting the clipboard should not bring the dialog back [I: read from source, not exercised]. If restore tokens are ever adopted, the token must be created with clipboard on and then always requested with clipboard on, or it is ignored.
- ashpd 0.13.13 (in `~/.cargo/registry`) [S]: `desktop/clipboard.rs` provides `Clipboard::{new, request, set_selection, selection_write, selection_write_done, selection_read, receive_selection_owner_changed, receive_selection_transfer}`, `RequestClipboardOptions`, `SetSelectionOptions::set_mime_types`, `SelectionOwnerChanged::{mime_types, session_is_owner}`. `RemoteDesktop` implements `IsClipboardSession` under cargo feature `clipboard`; `SelectedDevices::is_clipboard_enabled()` reads the Start result. Workspace `Cargo.toml` currently enables `["tokio","remote_desktop","screencast"]`: add `"clipboard"`.
- Not yet exercised: no live `RequestClipboard` was made (rules forbid opening a session). First implementation step must confirm Start returns `clipboard_enabled=true` without a dialog.

### 2. Wayland data-control fallback

- Target compositor globals [P] (`wayland-info`, run from an ssh shell, i.e. unprivileged):
  ```
  interface: 'wl_data_device_manager', version: 3
  interface: 'ext_data_control_manager_v1', version: 1
  interface: 'zwp_primary_selection_device_manager_v1', version: 1
  ```
  No `zwlr_data_control_manager_v1`.
- wl-clipboard 2.2.1 is installed [P] (`rpm -q`), but its binary only references `zwlr_data_control_*` strings and "requires a compositor that supports the wlroots data-control protocol" [P: strings]. ext-data-control support was added after 2.2.1 (openSUSE changelog shows a post-2.2.1 git snapshot adding it, Arch has 2.3.0) [S] https://src.opensuse.org/pool/wl-clipboard/src/branch/factory/wl-clipboard.changes ; Fedora 43 ships 2.2.1, so `wl-copy`/`wl-paste` work only via the plain `wl_data_device` path, which needs a focused surface: unreliable for a background daemon [I]. Effectively unusable on this Target without installing a newer build.
- A Rust client of `ext_data_control_v1` would work as far as the global being advertised to a normal client; whether KWin lets an arbitrary non-KDE process bind it and receive selection events while unfocused is unverified [U]. The protocol text calls it for "privileged" clients (https://isaacfreund.com/docs/wayland/ext-data-control-v1). Plasma's own portal backend and Klipper use it, so the compositor side exists. Not recommended: duplicates what the portal already does, adds a second path for the same ownership semantics.
- Klipper D-Bus is present [P]: `org.kde.klipper /klipper` has `getClipboardContents() -> s`, `setClipboardContents(s)`, `getClipboardHistoryItem`, `clipboardHistoryUpdated` signal. Text only, no mime, and exposes history (more secrets). Only a text-only emergency fallback.

### 3. Viewer / Chrome

- The Viewer is served at `http://localhost:<port>` through `ssh -L`, daemon bound to 127.0.0.1 (`crates/server/src/serve.rs`, `guard.rs`) [S: repo]. `navigator.clipboard` requires a secure context, and localhost counts [S] https://developer.mozilla.org/en-US/docs/Web/API/Clipboard_API .
- MDN [S]: Chromium `write` needs the `clipboard-write` permission or transient activation; `read` needs the document focused, and if spec conditions aren't met Chromium asks for the `clipboard-read` permission. `read()/write()` must support `text/plain`, `text/html`, `image/png`; other formats optional. `clipboardchange` event fires only with sticky activation or after `clipboard-read` was granted. Permission is per origin; origin includes the port, so a different `ssh -L` local port is a different origin and re-prompts [I].
- The `paste` event (user presses Ctrl+V in a focused page) exposes `clipboardData` (text and files such as image/png) with no permission prompt [I: standard Chrome behaviour, not in the pages fetched]. The Viewer must therefore not `preventDefault` the Ctrl+V keydown; let the paste event fire on a hidden focused element, then forward the chord. Worth a one-line browser test.
- Polling `navigator.clipboard.read*` is the annoying option: permission prompt, focus requirement, and it reads the operator's clipboard continuously. Avoid.
- Transient activation window after a keydown is about 5 s in Chrome [U: not in fetched pages]; the Target->Viewer push after Ctrl+C normally lands within ~100 ms.

## Options

| Option | Viewer<->Target | Agent<->Target | Images | Consent | Verdict |
|---|---|---|---|---|---|
| A. Portal Clipboard on existing session | yes via daemon | yes | yes (mime strings) | none expected with kde-authorized | Recommended |
| B. wl-copy/wl-paste (Fedora 2.2.1) | no (wlr only; KWin offers ext only) | no | - | - | Dead on this Target |
| C. Own ext_data_control_v1 client (Rust) | yes | yes | yes | n/a; bind privilege [U] | Second choice if A fails |
| D. Klipper D-Bus | text | text | no | none | Emergency fallback |
| E. No clipboard; use `type` | paste-as-typing | `type` tool today | no | none | Existing stopgap, slow for long text, mangles on some apps |

## Design

Daemon: new module/crate `crates/clipboard` (one responsibility: portal clipboard session half). It takes the existing portal `Session`, and exposes a small typed interface:

```rust
trait TargetClipboard {            // daemon-internal; Viewer and Agent both use it
    async fn set_text(&self, text: String) -> Result<()>;           // SetSelection + serve SelectionTransfer
    async fn read_text(&self, max: usize) -> Result<String>;        // SelectionRead text/plain;charset=utf-8 | text/plain
    fn changes(&self) -> watch::Receiver<Offer>;                    // SelectionOwnerChanged: mime_types, owner_is_us, seq, at
}
```

- Portal ordering: `create_session` -> `Clipboard::request(&session, default)` -> `select_devices` -> `select_sources` -> `start`; check `started.is_clipboard_enabled()`. If false, run without clipboard and make tools return a clear error (no hard fail).
- Subscribe to `SelectionOwnerChanged` and `SelectionTransfer` streams before Start's follow-up calls. Keep only the payload we own in memory; drop on next SetSelection or after TTL (e.g. 10 min). Answer each `SelectionTransfer` in a spawned task; `SelectionWriteDone(false)` on error.
- Read: pick mime `text/plain;charset=utf-8`, else `text/plain`, only if present in the last offer; timeout 3 s; cap 1 MiB (images later: `image/png` cap ~16 MiB).

Viewer protocol (additions to the existing `/ws` messages):

- Viewer -> daemon: `{t:"clip_set", text}` sent from the `paste` handler; daemon replies `{t:"clip_ok"}` after SetSelection, then the Viewer sends the Ctrl+V key (ordering matters: key after ack). Only accepted from the Viewer holding control.
- Daemon -> Viewer: `{t:"clip", text, seq}` sent when the Viewer that holds control sent Ctrl+C (or Ctrl+X) and a non-self `SelectionOwnerChanged` arrives within ~1.5 s. Viewer calls `navigator.clipboard.writeText`; on rejection shows a "Copy from Target" button holding the text.
- A "Pull clipboard" toolbar button sends `{t:"clip_pull"}` and gets the current selection (user gesture on the click makes writeText succeed). Images later reuse the same messages with `mime` and base64 or a binary frame.
- Daemon never pushes without a Viewer-initiated copy chord or a pull, so passwords copied on the Target by other means are not mirrored to Chrome.

MCP tools (`crates/agent`):

- `clipboard_write(text)`: refused while a human holds control (same rule as input). Returns bytes set. Pair with `key ctrl+v`.
- `clipboard_read()` -> text. Policy below. Later: `mime` param, image returned as MCP image content.
- Both go through the same `TargetClipboard`; tools are also unavailable (clear error) if the Start result had clipboard disabled.

## Security policy for Agent reads

Threat: Raja copies a password (password manager) or token, then the Agent calls `clipboard_read` and the secret lands in a model context/log. Writing is lower risk (the Agent can already type), but it does overwrite Raja's clipboard.

1. Fresh-copy rule (default): `clipboard_read` succeeds only if the selection changed (non-self `SelectionOwnerChanged`) after the Agent's most recent input action, i.e. the Agent itself caused the copy. Otherwise return "clipboard unchanged since your last action; not readable". Stale content (what Raja had copied before) is never exposed.
2. Refuse when the offer's `mime_types` contains `x-kde-passwordManagerHint` (KDE/Klipper/password-manager convention; Klipper honours it) [U: convention not re-verified here; the portal does not filter it]. The mime list is available without reading any data.
3. Size cap (1 MiB text), no history, no primary selection.
4. Audit: log every read/write (timestamp, bytes, owner mime types, never content at info level) and show a Viewer toast "Agent read clipboard (N bytes)".
5. Escape hatch: `--agent-clipboard-read=always|fresh|off` (default `fresh`). Viewer shows an indicator when not `off`.
6. Viewer->Target direction is Raja's own paste and needs no policy. Target->Viewer is only on Raja's copy chord or explicit pull.

Side effect to document: Agent `clipboard_write` replaces Raja's clipboard; restore is not attempted (a restore needs a read, which breaks rule 1). Agent copy/paste workflows that touch the clipboard will clobber it.

## Open risks / things to verify first

1. Live check that `RequestClipboard` + `Start` with the pre-grant gives `clipboard_enabled=true` and no dialog (source says yes; not exercised).
2. Does `SelectionOwnerChanged` fire for a copy while gui-ssh's window/session is background? The backend binds the data-control device on the seat, so it should, but it was not run [U].
3. KDE `SelectionRead` may hang on an un-offered mime (error not sent per source summary); always gate by the last offer and use timeouts.
4. Clipboard written by the Agent disappears when the daemon exits (session close unsets it). Fine for an agent flow, surprising for a human.
5. Chrome paste-event path must be tested: Ctrl+V keydown must not be `preventDefault`ed; verify hidden-focus element works with the existing key capture. Per-origin (port) behaviour for the fallback read/write permission prompts.
6. Primary selection (middle-click) not supported by the portal; out of scope.
7. Lossy/unsafe content: HTML or rich formats not handled in v1 (text only); do not `innerHTML` anything read from the clipboard.
8. A reconnecting Viewer must not replay stale `clip` messages (use `seq`).

## Sources

- https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Clipboard.html
- https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/raw/master/src/clipboard.cpp
- https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/raw/master/src/remotedesktop.cpp
- https://developer.mozilla.org/en-US/docs/Web/API/Clipboard_API
- https://src.opensuse.org/pool/wl-clipboard/src/branch/factory/wl-clipboard.changes
- https://isaacfreund.com/docs/wayland/ext-data-control-v1
- ashpd 0.13.13 source: `~/.cargo/registry/src/*/ashpd-0.13.13/src/desktop/{clipboard,remote_desktop}.rs`
- Repo: `crates/portal/src/lib.rs`, `crates/server/src/{serve,guard}.rs`, `docs/target-setup.md`
