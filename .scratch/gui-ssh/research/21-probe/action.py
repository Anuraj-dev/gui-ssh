# NESTED-SESSION ONLY: activate KCalc digit buttons via Action.DoAction (no pointer), read result via Text on the display.
import gi, time
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
desk = Atspi.get_desktop(0)
app = next(desk.get_child_at_index(i) for i in range(desk.get_child_count()) if desk.get_child_at_index(i).get_name() == "kcalc")
found = {}
def walk(a):
    r = a.get_role_name(); nm = a.get_name()
    if r == "button" and nm in ("Seven", "Eight", "Add", "Equals", "Equal"): found[nm] = a
    if r == "text" and a.get_state_set().contains(Atspi.StateType.SHOWING): found["display"] = a
    for i in range(a.get_child_count()):
        c = a.get_child_at_index(i)
        if c: walk(c)
walk(app)
ti = found["display"]; print("display text before:", repr(Atspi.Text.get_text(ti, 0, 40)), "buttons:", [k for k in found if k != "display"])
for k in ("Seven", "Add", "Eight", "Equals" if "Equals" in found else "Equal"):
    b = found[k]; ai = b.get_action_iface()
    ok = Atspi.Action.do_action(ai, 0)   # action 0 on a QPushButton = "Press"
    print("DoAction", k, "->", ok); time.sleep(0.3)
print("display text after:", repr(Atspi.Text.get_text(ti, 0, 40)))
