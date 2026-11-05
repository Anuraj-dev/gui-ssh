# usage: cost.py <app-name>  -- full-tree walk cost (per-node D-Bus round trips) + role histogram + visible/actionable counts
import sys, time, collections
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
want = sys.argv[1]
desk = Atspi.get_desktop(0)
app = next(desk.get_child_at_index(i) for i in range(desk.get_child_count()) if desk.get_child_at_index(i).get_name() == want)
roles = collections.Counter(); n = [0, 0, 0, 0]; maxd = [0]
t = time.time()
def walk(a, d):
    n[0] += 1; maxd[0] = max(maxd[0], d)
    roles[a.get_role_name()] += 1
    ss = a.get_state_set()
    showing = ss.contains(Atspi.StateType.SHOWING)
    n[1] += showing
    ai = a.get_action_iface()
    if ai is not None and showing and Atspi.Action.get_n_actions(ai) > 0: n[2] += 1
    for i in range(a.get_child_count()):
        c = a.get_child_at_index(i)
        if c: walk(c, d + 1)
walk(app, 0)
print("nodes", n[0], "showing", n[1], "showing+has-action", n[2], "max depth", maxd[0], "walk secs", round(time.time() - t, 2))
print(roles.most_common(12))
