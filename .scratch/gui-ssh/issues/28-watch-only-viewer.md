# Watch-only Viewer

Type: task (AFK)
Status: resolved — merged in PR #19 (2026-11-05); verified on the real Target and Chrome
Blocked by: —

## Question

Someone (a friend, or Raja on a second screen) should be able to watch the Target live and never send input or take control. A second secret (`watch-token`, printed by `gui-ssh token --watch`) opens `/ws` as a view-only session: frames, driver status, and Agent actions flow, but every input or control message is ignored server-side. `/mcp` rejects it. The Viewer shows "Watching (view only)" and hides take-control, Hand back, and keyboard lock. `gui-ssh connect <host> --watch` opens it. Done when a Viewer opened with the watch token cannot take control or move the Target's pointer, and `/mcp` with that token answers 401.

## Answer

Built on `feat/viewer-watch-only-and-audit-log`. `crates/server/src/{token,auth,serve}.rs` load and check both tokens (`Access::{Full,Watch}` rides the request); `viewer/watch.rs` is the watch session's input side (no `Human`, only `ack` acts); `hello{watch_only}` is the new first message; `web/src/session.ts` and `viewer.ts` render the view-only state; `connect --watch` fetches the watch token. Tests: auth (watch accepted on `/ws` only), every state-changing `ClientMsg` ignored, hello serialization/parsing, F1 disabled. Real-Target/Chrome gate is the driver's; see the PR.
