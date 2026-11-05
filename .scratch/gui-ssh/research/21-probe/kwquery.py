# Query KWin window geometries (frame/client/buffer) via a throwaway KWin script that calls back over D-Bus.
import json
from gi.repository import Gio, GLib
JS = """
var out=[];
workspace.windowList().forEach(function(w){ if(!(w.normalWindow||w.popupWindow||w.dialog||w.dropdownMenu||w.popupMenu||w.comboBox)) return;
 var f=w.frameGeometry,c=w.clientGeometry,b=w.bufferGeometry;
 out.push({id:w.internalId.toString(),cap:w.caption,pid:w.pid,cls:w.resourceClass,active:w.active,popup:w.popupWindow,dd:w.dropdownMenu,pm:w.popupMenu,tr:w.transientFor?w.transientFor.caption:null,
  frame:[f.x,f.y,f.width,f.height],client:[c.x,c.y,c.width,c.height],buffer:[b.x,b.y,b.width,b.height]});});
callDBus("org.spike.kw","/","org.spike.KW","result",JSON.stringify(out));
"""
XML = '<node><interface name="org.spike.KW"><method name="result"><arg type="s" direction="in"/></method></interface></node>'
loop = GLib.MainLoop(); res = []
def call(conn, sender, path, iface, method, params, inv):
    res.append(params.unpack()[0]); inv.return_value(None); loop.quit()
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
node = Gio.DBusNodeInfo.new_for_xml(XML)
bus.register_object("/", node.interfaces[0], call, None, None)
Gio.bus_own_name_on_connection(bus, "org.spike.kw", Gio.BusNameOwnerFlags.NONE, None, None)
JSF = "/tmp/kwq.js"
open(JSF, "w").write(JS)
def kw(path, iface, m, args): return bus.call_sync("org.kde.KWin", path, iface, m, args, None, 0, -1, None)
def run():
    kw("/Scripting", "org.kde.kwin.Scripting", "unloadScript", GLib.Variant("(s)", ("kwq",)))
    sid = kw("/Scripting", "org.kde.kwin.Scripting", "loadScript", GLib.Variant("(ss)", (JSF, "kwq"))).unpack()[0]
    kw("/Scripting/Script%d" % sid, "org.kde.kwin.Script", "run", None)
    return False
GLib.timeout_add(300, run); GLib.timeout_add(5000, loop.quit); loop.run()
print(res[0] if res else "null")
kw("/Scripting", "org.kde.kwin.Scripting", "unloadScript", GLib.Variant("(s)", ("kwq",)))
