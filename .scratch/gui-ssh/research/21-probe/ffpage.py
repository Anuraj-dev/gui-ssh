# Firefox page content: showing links/headings/buttons with extents; overlay on screenshot (red = bufferGeometry origin + extents)
import sys, json, subprocess, os
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
from PIL import Image, ImageDraw
SCALE = 1.25
here = os.path.dirname(os.path.abspath(__file__))
win = next(w for w in json.loads(subprocess.check_output(["python3", here + "/kwquery.py"], stderr=subprocess.DEVNULL)) if w["cls"] == "org.mozilla.firefox")
bx, by = win["buffer"][0], win["buffer"][1]
im = Image.open(sys.argv[1]).convert("RGB"); d = ImageDraw.Draw(im)
desk = Atspi.get_desktop(0)
app = next(desk.get_child_at_index(i) for i in range(desk.get_child_count()) if desk.get_child_at_index(i).get_name() == "Firefox")
rows = []
def walk(a, depth, inpage):
    role = a.get_role_name()
    ss = a.get_state_set()
    if role == "document web": inpage = True
    if role in ("link", "heading", "button", "entry", "check box", "push button") and inpage and ss.contains(Atspi.StateType.SHOWING):
        e = Atspi.Component.get_extents(a, Atspi.CoordType.SCREEN)
        if e.width > 0 and e.height > 0:
            rows.append((role, (a.get_name() or "")[:30], (e.x, e.y, e.width, e.height)))
            x, y = bx + e.x, by + e.y
            d.rectangle([x*SCALE, y*SCALE, (x+e.width)*SCALE, (y+e.height)*SCALE], outline=(255, 0, 0), width=2)
    # prune: do not descend into non-showing subtrees (cheap visible-only walk)
    for i in range(a.get_child_count()):
        c = a.get_child_at_index(i)
        if c and (c.get_state_set().contains(Atspi.StateType.SHOWING) or role in ("application", "frame", "document web", "section", "internal frame", "filler", "panel", "tool bar", "page tab list", "page tab")):
            walk(c, depth + 1, inpage)
walk(app, 0, False)
im.save(sys.argv[2])
print("kwin buffer origin", (bx, by), "rows", len(rows))
for r in rows[:int(sys.argv[3])]: print(r)
