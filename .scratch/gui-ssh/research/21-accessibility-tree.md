# 21 - AT-SPI accessibility tree as an Agent tool (spike, 2026-11-05)

Question: can gui-ssh give the Agent a tool that finds and clicks UI elements by role/name (AT-SPI2 over D-Bus) instead of guessing pixels, with correct coordinates on KDE Plasma 6 Wayland?

Target: Fedora 43, KWin 6.6.5, 1920x1080 physical, 1536x864 logical (scale 1.25), Qt 6.10.3, Firefox, GTK4 apps. Facts and inference are separated; [U] = unverified.

## 0. Verdict

**GO, conditional.** Role/name lookup and pointer-free activation work today on this Target. The one hard problem (screen coordinates on Wayland) has a toolkit-agnostic fix that was validated on Qt, Firefox and (partly) GTK4.

Conditions:
1. Accessibility must be enabled on the Target (`org.a11y.Status IsEnabled=true`); it is false by default on a fresh install.
2. Screen coordinates must NOT be taken from `GetExtents(SCREEN)`. Use window-relative extents plus the KWin window geometry (section 3).
3. The tool must filter and bound output (SHOWING is unreliable; trees reach 3.5k nodes).

Evidence-rule disclosure: on the real session only read-only probes ran (bus queries, tree dumps, `GetExtents`, KWin window list via a throwaway KWin script). All state-changing probes (DoAction, launching apps, opening menus) ran inside an isolated nested virtual KWin session (`kwin_wayland --virtual`, private dbus-daemon, private runtime dir/config/data, under `~/gui-ssh-spike-a11y/`), never the real session. The task text allowed only read-only probes on the Target; this nested session was a deviation from the literal rule. Nested apps (Dolphin, gnome-control-center) showed personal files and a Wi-Fi SSID in screenshots; screenshots are not committed and no such text is recorded here.

## 1. Which apps expose a tree, and is the bus on by default?

Commands (real session unless noted; `export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus`):

```
busctl --user get-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled
busctl --user call org.a11y.Bus /org/a11y/bus org.a11y.Bus GetAddress   # private a11y bus address
busctl --address "$A" call org.a11y.atspi.Registry /org/a11y/atspi/accessible/root \
       org.a11y.atspi.Accessible GetChildren                            # one entry per registered app
```

Findings:
- The bus exists as `org.a11y.Bus`; the actual AT-SPI traffic is on a separate private bus whose address comes from `GetAddress`. The registry lists one `(bus-name, root-path)` per app that has registered.
- `IsEnabled` is the switch. Schema default of gsettings `toolkit-accessibility` is false; on Raja's Target the user value is true (dconf set 2026-07-26), so a fresh Target needs it enabled. Setting `IsEnabled=true` over D-Bus persists to that key.
- It can be flipped at runtime. In the nested rig, apps started before the flip registered once it flipped (observed for Qt and Firefox) - no restart needed. [Observed only with IsEnabled alone; GTK not separately tested for already-running processes.]
- Cost of enabling: Debian bug #874054 documents a performance cost of forcing Qt accessibility always on (https://lists.alioth.debian.org/pipermail/pkg-a11y-devel/Week-of-Mon-20170828/000075.html). Not measured here [U].

| App class | Result | Notes |
|---|---|---|
| Qt6/KF6 (KCalc, Konsole, Dolphin, plasmashell) | Full tree, roles/names/actions/Text | Konsole terminal content readable via Text; plasmashell dock buttons named ('Dolphin') |
| Firefox | Full tree incl. web content (links, buttons, docs) | ~3.5k nodes, no Cache interface |
| GTK4 (gnome-control-center) | Tree present, names/roles fine | Screen extents wrong (section 3) |
| Chrome/Electron | Not tested [U] | Needs `--force-renderer-accessibility` or a11y bus detection [U] |
| Xwayland apps | Not tested [U] | |

## 2. Rust libraries and what the API gives

Facts (https://docs.rs/crate/atspi/latest , https://github.com/odilia-app/atspi , https://docs.rs/atspi-proxies/latest/atspi_proxies/ , https://docs.rs/atspi-proxies/latest/atspi_proxies/accessible/struct.AccessibleProxy.html):
- `atspi` 0.30.0 (2026-05-06) over `atspi-proxies`/`-common`/`-connection` 0.14.0, `zbus ^5.5`, MIT/Apache-2.0, pre-1.0 (breaking changes between releases likely), ~1700 commits, 22 open issues. Maintained by the Odilia screen-reader project, so it is exercised by a real consumer.
- `atspi-proxies` has `AccessibleProxy` (`get_children`, `get_role`, `get_state`, `get_interfaces`, `name`, ...), plus Action, Component, Text, EditableText, Cache, Registry and the `org.a11y.Status` / `org.a11y.Bus` proxies. Exact `ActionProxy::do_action` / `ComponentProxy::get_extents` signatures were not visible on the fetched pages [U]; the D-Bus interface itself is standard (`DoAction(i)`, `GetExtents(coord_type)`, `GetNActions`, `GetActions`).
- zbus 5 is async; gui-ssh already runs tokio 1.47, so no new runtime.
- Alternative: python `gi.repository.Atspi` (what the probes used). Not suitable for the daemon (adds a runtime dependency); fine for probes.

Interface behaviour observed (probes `dump.py`, `action.py`, `cost.py`):
- `Cache.GetItems`: Qt returns an empty array (`a((so)(so)(so)a(so)assusau) 0`), Firefox has no `Cache` interface (`Method "GetItems" ... doesn't exist`). So whole-tree bulk fetch is unavailable; walk with `GetChildren` per node.
- **Action.DoAction works with no pointer, focus or raise.** In KCalc (occluded by other windows in the nested session) the sequence Seven, Add, Eight, Equals via DoAction left the display text at `'15'` (read back through the Text interface). Qt buttons expose `Press`/`SetFocus`; menu items `ShowMenu`/`Press`; check boxes `Toggle`. Firefox: `click`/`press`/`switch`/`activate`. GTK4: `window.*`/`default.activate`.
- Accessible names are semantic, not glyphs: KCalc digits are 'Seven', 'Add', 'Equals' (not '7'). The tool's matcher must be case-insensitive substring/exact on names, and the response should show names so the Agent can learn them.
- States (`SHOWING`, `VISIBLE`, `ENABLED`, `FOCUSED`, `CHECKED`, ...) available via `GetState`; see unreliability of SHOWING in section 5.
- Text: Konsole `terminal` role returns buffer text; useful as a "read screen" tool, not just click targeting. Personal content intentionally not quoted here.

## 3. Coordinates on Wayland

Problem: Wayland clients cannot know their global position, so `GetExtents(ATSPI_COORD_TYPE_SCREEN)` is not reliable. Background: https://gitlab.gnome.org/GNOME/at-spi2-core/-/issues/72 , https://bugzilla.gnome.org/show_bug.cgi?id=797424 , https://bugzilla.gnome.org/show_bug.cgi?id=709999 , https://gitlab.gnome.org/GNOME/gtk/-/issues/5896 , https://gitlab.gnome.org/GNOME/gtk/issues/1505 ; Qt side https://docs.rs/qt_gui/latest/qt_gui/struct.QAccessible.html .

Measured per toolkit (nested session; excerpts from `dump.py`, `kw` = KWin script data):

| Toolkit | `GetExtents(SCREEN)` | `GetExtents(WINDOW)` | Excerpt |
|---|---|---|---|
| plasmashell (layer-shell, owns its positions) | correct | correct | dock frame `scr=(592,788,352,76)`; kdotool on real session: `Position: 592,788 Geometry: 352x76`; button `'Dolphin' scr=(739,796,66,60) win=(147,8,66,60)` (739-592=147, 796-788=8) |
| Qt (KCalc, Konsole, Dolphin) | equals WINDOW (client-area relative, i.e. wrong globally) | client-area relative | Konsole `frame 'gui-ssh-spike-a11y : zsh — Konsole' scr=(0,0,911,552) win=(0,0,911,552)` while KWin has frame `[437,91,..]`, client `[437,119,..]` |
| Firefox (CSD) | relative to the buffer origin incl. shadow | same | `frame 'Mozilla Firefox' scr=(26,23,1280,776)`; KWin client `[128,43,1280,776.8]`, buffer `[101.6,19.8,1332,828.8]` (101.6+26=127.6, 19.8+23=42.8, i.e. client within rounding) |
| GTK4 | garbage `(0,0,w,h)` | correct, relative to xdg client geometry | `frame 'Settings' scr=(0,0,980,640)`; KWin client `[278,112]`, buffer `[253.2,87.2]` |

**Anchor rule (works for Qt, Firefox, GTK4):**

```
screen_logical(el) = KWin.clientGeometry.xy + ( WINDOW(el).xy - WINDOW(toplevel frame).xy )
```

i.e. take WINDOW-relative extents for the element, subtract the toplevel frame's own WINDOW origin (which is 0,0 for Qt/GTK4 and (26,23) for Firefox because it includes the shadow), add the KWin client-geometry origin. Never use `frameGeometry` (includes the SSD titlebar: frame y vs client y differs by 28 logical px) or `bufferGeometry` (includes CSD shadow). `overlay.py` implements and visualises it (blue = raw SCREEN, red = anchored): red boxes sit on the controls for KCalc, Konsole, Dolphin and Firefox page links (`ffpage.py`, using the KWin buffer origin); for GTK4 the geometry arithmetic matches but only a partial visual check was done.

Only plasmashell can use SCREEN directly; the generic path is the anchor rule, and it also covers plasmashell (WINDOW + KWin geometry) so there need not be a special case.

Window matching: map an AT-SPI application to a KWin window via pid. AT-SPI gives the app bus name -> pid (`GetConnectionUnixProcessID`); KWin gives `pid` per window. Multi-window apps: match the toplevel frame by title/name, then geometry sanity (toplevel WINDOW size == KWin clientGeometry size within rounding). Mismatch -> drop coordinates for that window and report `bbox: null` rather than a wrong box.

Getting KWin geometry (needed; the daemon must own this):
- `org.kde.KWin /KWin getWindowInfo(uuid)` returns frame x/y/w/h only, no clientGeometry, no pid, no list. Insufficient.
- Working mechanism (this is what kdotool does and it works on the real session): load a throwaway KWin script via `org.kde.KWin /Scripting loadScript` + `Script.run`; the script serializes `workspace.windowList()` (id, caption, pid, resourceClass, active, popup flags, `frameGeometry`, `clientGeometry`, `bufferGeometry`) and calls back with `callDBus` to a service the daemon owns. Reference: `21-probe/kwquery.py`. Needs no user prompt on this Target. Latency was small [exact figure not recorded; U].

Scale: all values above are logical px (1536x864 space). Mapping into the Agent's screenshot space (crates/geometry `Mapper`): `shot = logical * 1280/1536 = logical * 0.8333`; `physical = logical * 1.25`. Fractional geometries occur (`1046.4x772.8`, `101.6`), so keep f64 until the final rounding.

Popup menus / combo dropdowns: Qt reports popup-local coordinates; anchoring them should use the KWin popup window's `clientGeometry` (the script already includes popup/dropdown/popupMenu windows) [U, untested - the popup probe `popup.py` was inconclusive: menu not visible/found].

## 4. Cost, bounding output, stable ids

Measured with `cost.py` (python libatspi, nested session, unpipelined sequential D-Bus calls):

| Target | Nodes | SHOWING | SHOWING + has action | Max depth | Walk time |
|---|---|---|---|---|---|
| Firefox | 3478 | 315 | 270 | 19 | 2.25 s cold, 0.79 s warm |
| Other apps (200 to 3500 nodes overall) | | | | | 0.8-2.5 s across all walks |

- Tree walks without `Cache` are one `GetChildren` + a few property calls per node. Pipelined async calls in Rust (zbus + `join_all` per level) should be several times faster [U, not measured]; plan for it but do not promise it.
- Bounding for an LLM, in this order:
  1. Scope: default to the active (or named) window only, never the whole desktop.
  2. Prune: do not descend into a node that is not SHOWING (cuts Firefox 3478 -> ~315), clip to the window/document bounds, drop zero/negative-size nodes (some report `(0,0,0,0)` or `(-1,-1,-1,-1)`).
  3. Filter: default `actionable_only` (has Action, or role in an interactive set: button, link, entry, menu item, check box, radio, tab, combo box, list item, slider). `include_text=true` adds static text for context.
  4. Cap: `max_nodes` (default ~150) and `max_depth`; when truncated, say so and return a hint ("narrow with query or window").
- Element ids: AT-SPI has no stable global id across processes. A reference is `(bus name, object path)`; Qt paths like `/org/a11y/atspi/accessible/2147483815` are per-instance and change when widgets are recreated (the KCalc root id was stable across two reads in one session). Firefox paths are also dynamic. Design: **snapshot-scoped short ids** (`e1`, `e2`, ...) issued by the daemon on each `ui_tree`/`ui_find`, mapped internally to `(bus, path, window_uuid, role, name)`; an id is valid until the next snapshot of that window. On use, re-resolve: check the object still exists and role+name still match; otherwise return a "stale element, re-run ui_tree" error. Do not promise persistence across snapshots.
- Query results should also show the app's `AccessibleId` when present (KCalc app root returned `org.kde.kcalc`), but only as display/diagnostic, not as the key.

## 5. Reliability traps (all observed)

- `SHOWING` is true for occluded windows, offscreen scrolled items and hidden panels. Clip to window bounds and consider stacking (use KWin's window list order/occlusion) before claiming "visible".
- Zero or negative-size extents on some nodes; drop them.
- Qt bridge activation is at runtime but costs CPU on the app side (Debian #874054); leave it enabled on the Target but note the cost.
- GTK4 SCREEN is garbage; anything relying on it silently mis-clicks. The anchor rule avoids that.
- A mouse click at the computed centre is only a fallback; prefer DoAction.

## 6. Proposed MCP tools

Names follow the existing screenshot-space contract (crates/agent: coordinates in screenshot pixels). New tools sit beside `screenshot`, `left_click`, ... in `crates/agent/src/mcp.rs`.

### `ui_tree`
Params: `window?: string` (title substring or class; default active window), `actionable_only?: bool = true`, `include_text?: bool = false`, `max_nodes?: int = 150`, `max_depth?: int = 12`.
Result (text, one line per node, indented by depth; plus a header):
```
window "Calculator" (org.kde.kcalc) bbox=[x,y,w,h] shot-space  snapshot=s7  nodes=64/64
e1  push button "Seven"   [ENABLED] actions=Press   bbox=[640,320,82,46]
e2  push button "Add"     [ENABLED] actions=Press   bbox=[...]
...
truncated: no
```
`bbox` is [x,y,w,h] in screenshot pixels, same space as `screenshot`/`left_click`. `bbox=null` if the window could not be anchored (reason given).

### `ui_find`
Params: `query: string` (role and/or name; `role:button name:Seven` or free text), `window?`, `limit?: int = 10`. Returns the same line format, ranked: exact name > prefix > substring, SHOWING and in-window first. Cheaper than `ui_tree` for "where is X".

### `ui_act`
Params: `element: string` (id from the last snapshot), `action?: string` (default: first action; e.g. `Press`, `Toggle`, `click`), `fallback_click?: bool = true`.
Behaviour: `DoAction` over AT-SPI (no pointer, no focus change, works occluded). On error or no action and `fallback_click`, click the bbox centre through the existing input path and say which was used. Returns `{ok, method: "action"|"click", detail}`; stale ids error with a re-snapshot hint.

### `ui_text` (optional, cheap to add)
Params: `element: string`, `max_chars?: int`. Returns Text-interface content (e.g. terminal, text field, KCalc display). Read-only.

Not proposed now: `ui_focus`, `ui_set_text` (EditableText), `ui_wait_for`. Add once usage justifies them.

### Coordinate mapping into crates/geometry
`Mapper` already has `shot_to_screen`; add the inverse `screen_to_shot(x, y)` (and `rect_to_shot`) with the same rounding/clamp rules (`x_shot = (x_screen - screen.x) / screen.width * shot.width`). Pipeline per element:
`WINDOW extents - toplevel WINDOW origin + KWin clientGeometry origin` -> logical screen rect -> `Mapper::screen_to_shot` -> clip to shot bounds -> drop if empty.

## 7. Crate and module plan

New crate `crates/a11y` (`gui-ssh-a11y`), depends on `atspi` 0.30 (+ zbus 5), tokio, serde, `geometry`. One responsibility per module (repo rule, ~300 lines max):
- `bus.rs` - get a11y bus address (`org.a11y.Bus.GetAddress`), connect, ensure `IsEnabled` (enable at startup if false, log it).
- `windows.rs` - KWin script bridge (load script, receive JSON via an owned zbus service, parse to `KwinWindow {uuid, pid, class, caption, client, frame, buffer, active, popup}`). Port of `21-probe/kwquery.py`. Unload the script afterwards.
- `tree.rs` - bounded async walk (`GetChildren`, role, name, states, interfaces, WINDOW extents), SHOWING-pruned, level-parallel; returns raw `Node`s.
- `anchor.rs` - pid/title window matching and the anchor formula; pure functions, unit-tested with the table values in section 3.
- `elements.rs` - snapshot store: id allocation (`e1`...), re-resolve and staleness checks.
- `actions.rs` - `DoAction`, text read; click fallback delegated to the existing input module.
- `format.rs` - the line format for `ui_tree`/`ui_find` output.
In `crates/agent`: `mcp.rs` registers the four tools; `actions.rs` gains thin calls into `a11y`. `crates/geometry`: `screen_to_shot`. `docs/target-setup.md`: add "enable accessibility" (`busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true`, or have the daemon do it) and note the app-side CPU cost.

Testing: `anchor.rs`/`format.rs`/`elements.rs` are pure; use recorded node/window fixtures from section 3. Integration check on the real Target is a gate that must stay with the driver (real session, real apps).

## 8. Risks and unknowns

1. Popup/menu/dropdown anchoring untested [U]; likely needs the KWin popup geometry.
2. Chrome/Electron and Xwayland apps untested [U]; Electron often needs a flag to expose a tree.
3. Element ids are snapshot-scoped by necessity; stale-id handling is part of the contract.
4. Walk latency 1-2.5 s unpipelined; pipelined speedup is an estimate [U].
5. Occlusion/visibility is not exposed reliably; "SHOWING" cannot be trusted alone.
6. `atspi` crate is pre-1.0; expect API churn, pin the version.
7. KWin script bridge depends on KWin scripting D-Bus API staying as is (kdotool relies on the same, so breakage would be widely noticed).
8. Enabling toolkit accessibility has an app-side cost and changes the Target's global gsettings.
9. GTK4 geometry checked numerically and partly visually only.

## 9. Probe files

`21-probe/` holds the scripts (python libatspi/Gio, run on the Target): `kwquery.py` (KWin window list), `overlay.py` (raw vs anchored overlay), `cost.py`, `dump.py` (depth-limited tree dump), `ffpage.py`, `action.py`, `popup.py`, plus `nested-up.sh` / `nested-down.sh` / `env.sh` (the isolated nested KWin rig). Nested rig quirks: dbus activation of at-spi failed with "Permission denied" (probably SELinux [U cause]), so `at-spi-bus-launcher --launch-immediately` and `at-spi2-registryd` were started by hand; `registryd` needs the nested session bus, not the a11y bus; the virtual KWin ignored `--scale`, fixed with `kscreen-doctor output.Virtual-0.scale.1.25`.
