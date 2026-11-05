# usage: overlay.py shot.png out.png  -- draws, for every SHOWING AT-SPI node of every app that has a KWin window:
#   blue  = raw Atspi SCREEN extents (logical px * scale -> physical)
#   red   = anchor method: KWin clientGeometry.xy + (extents.xy - top-level frame extents.xy) (logical px * scale -> physical)
# Only prints/draws a sample (buttons, menu items, page tabs, text fields) to keep output small.
import sys, json, subprocess, os
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
from PIL import Image, ImageDraw
SCALE = 1.25
wins = json.loads(subprocess.check_output(["python3", os.path.dirname(os.path.abspath(__file__)) + "/kwquery.py"], stderr=subprocess.DEVNULL))
by_pid = {w["pid"]: w for w in wins}
im = Image.open(sys.argv[1]).convert("RGB"); d = ImageDraw.Draw(im)
KEEP = {"push button", "button", "menu item", "page tab", "check box", "radio button", "text", "entry", "combo box", "toggle button", "list item", "tree item", "table cell"}
def has(n, st): return n.get_state_set().contains(st)
desk = Atspi.get_desktop(0)
rows = []
def walk(n, win, depth, budget):
    if budget[0] <= 0 or depth > 12: return
    budget[0] -= 1
    try:
        role = n.get_role_name()
        if role in KEEP and has(n, Atspi.StateType.SHOWING):
            s = Atspi.Component.get_extents(n, Atspi.CoordType.SCREEN)
            w_ = Atspi.Component.get_extents(n, Atspi.CoordType.WINDOW)
            pred = (win["client"][0] + w_.x - win["fx"], win["client"][1] + w_.y - win["fy"], w_.width, w_.height)
            rows.append((win["cls"], role, n.get_name()[:24], (s.x, s.y, s.width, s.height), (w_.x, w_.y), pred))
            if s.width > 0:
                d.rectangle([s.x*SCALE, s.y*SCALE, (s.x+s.width)*SCALE, (s.y+s.height)*SCALE], outline=(0, 90, 255), width=2)
                d.rectangle([pred[0]*SCALE, pred[1]*SCALE, (pred[0]+pred[2])*SCALE, (pred[1]+pred[3])*SCALE], outline=(255, 0, 0), width=2)
        for i in range(n.get_child_count()):
            c = n.get_child_at_index(i)
            if c: walk(c, win, depth + 1, budget)
    except Exception as e:
        pass
for i in range(desk.get_child_count()):
    app = desk.get_child_at_index(i)
    if app and app.get_process_id() in by_pid:
        if len(sys.argv) > 4 and sys.argv[4] not in by_pid[app.get_process_id()]["cls"]: continue
        fr = next((app.get_child_at_index(j) for j in range(app.get_child_count()) if app.get_child_at_index(j).get_role_name() == "frame"), None)
        fe = Atspi.Component.get_extents(fr, Atspi.CoordType.WINDOW)
        by_pid[app.get_process_id()].update(fx=fe.x, fy=fe.y)
        walk(app, by_pid[app.get_process_id()], 0, [3000])
im.save(sys.argv[2])
for r in rows[:int(sys.argv[3]) if len(sys.argv) > 3 else 40]: print(r)
print("total showing actionable-ish nodes:", len(rows))
