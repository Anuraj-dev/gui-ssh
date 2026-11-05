# NESTED-SESSION ONLY: open KCalc "File" menu via Action.DoAction("ShowMenu"); compare popup item extents with KWin's popup window.
import gi, time, json, subprocess, os
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
here = os.path.dirname(os.path.abspath(__file__))
desk = Atspi.get_desktop(0)
app = next(desk.get_child_at_index(i) for i in range(desk.get_child_count()) if desk.get_child_at_index(i).get_name() == "kcalc")
def find(a, role, name):
    if a.get_role_name() == role and a.get_name().startswith(name) and a.get_state_set().contains(Atspi.StateType.SHOWING) or (a.get_role_name() == role and a.get_name().startswith(name) and role == "menu item" and name != "File"): return a
    for i in range(a.get_child_count()):
        c = a.get_child_at_index(i)
        r = c and find(c, role, name)
        if r: return r
def ext(a, t): e = Atspi.Component.get_extents(a, t); return (e.x, e.y, e.width, e.height)
file_item = find(app, "menu item", "File")
print("File item WINDOW", ext(file_item, Atspi.CoordType.WINDOW))
print("DoAction ->", Atspi.Action.do_action(file_item.get_action_iface(), 0)); time.sleep(1)
item = find(app, "menu item", "New")
print("popup item:", item.get_name(), "SCREEN", ext(item, Atspi.CoordType.SCREEN), "WINDOW", ext(item, Atspi.CoordType.WINDOW), "showing", item.get_state_set().contains(Atspi.StateType.SHOWING))
for w in json.loads(subprocess.check_output(["python3", here + "/kwquery.py"], stderr=subprocess.DEVNULL)):
    if w["cls"] == "org.kde.kcalc": print("kwin", "popup" if w["popup"] else "toplevel", "client", w["client"])
