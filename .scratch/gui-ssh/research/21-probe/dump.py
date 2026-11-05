import gi, sys, time
gi.require_version("Atspi","2.0")
from gi.repository import Atspi
maxd=int(sys.argv[2]) if len(sys.argv)>2 else 4
want=sys.argv[1] if len(sys.argv)>1 else ""
desk=Atspi.get_desktop(0)
def ext(n,ct):
    try:
        e=n.get_component_iface() and Atspi.Component.get_extents(n,ct)
        return (e.x,e.y,e.width,e.height) if e else None
    except Exception as ex: return None
def st(n):
    s=n.get_state_set()
    return "".join(c for c,k in [("V",Atspi.StateType.VISIBLE),("S",Atspi.StateType.SHOWING),("E",Atspi.StateType.ENABLED),("F",Atspi.StateType.FOCUSABLE),("f",Atspi.StateType.FOCUSED)] if s.contains(k))
cnt=0
def walk(n,d):
    global cnt
    cnt+=1
    if d>maxd: return
    try: nm=n.get_name(); r=n.get_role_name()
    except Exception: return
    acts=[]
    try:
        a=n.get_action_iface()
        if a: acts=[Atspi.Action.get_action_name(a,i) for i in range(Atspi.Action.get_n_actions(a))]
    except Exception: pass
    print("  "*d+f"{r} {nm!r} scr={ext(n,Atspi.CoordType.SCREEN)} win={ext(n,Atspi.CoordType.WINDOW)} st={st(n)} act={acts}")
    for i in range(n.get_child_count()):
        try: c=n.get_child_at_index(i)
        except Exception: continue
        if c: walk(c,d+1)
for i in range(desk.get_child_count()):
    app=desk.get_child_at_index(i)
    if app is None: continue
    if want=="" :
        print(i,app.get_name(),app.get_role_name(),app.get_child_count(),"pid",app.get_process_id())
    elif want in (app.get_name() or ""):
        t=time.time(); walk(app,0); print("nodes",cnt,"secs",round(time.time()-t,2))
