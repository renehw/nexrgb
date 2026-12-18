#!/usr/bin/env python3
"""Uma bandeja de mentira para o testar.sh.

  bandeja.py servir          faz o papel do painel do sistema
  bandeja.py clicar          clica no ícone do NexRGB
  bandeja.py menu <texto>    escolhe um item do menu do ícone
"""
import sys
from gi.repository import Gio, GLib

WATCHER, FILE = "org.kde.StatusNotifierWatcher", "/tmp/bandeja.item"
XML = f"""<node><interface name="{WATCHER}">
  <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
  <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
  <property name="ProtocolVersion" type="i" access="read"/>
  <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
</interface></node>"""
PROPS = {"IsStatusNotifierHostRegistered": GLib.Variant("b", True), "ProtocolVersion": GLib.Variant("i", 0),
         "RegisteredStatusNotifierItems": GLib.Variant("as", [])}

bus = Gio.bus_get_sync(Gio.BusType.SESSION)


def serve():
    def register(_bus, sender, _path, _iface, _method, _args, call):
        with open(FILE, "w") as f:
            f.write(sender)
        call.return_value(None)

    iface = Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0]
    bus.register_object("/StatusNotifierWatcher", iface, register, lambda *a: PROPS[a[4]], None)
    Gio.bus_own_name_on_connection(bus, WATCHER, Gio.BusNameOwnerFlags.NONE, None, None)
    GLib.MainLoop().run()


def call(path, iface, method, args):
    with open(FILE) as f:
        return bus.call_sync(f.read(), path, iface, method, args, None, Gio.DBusCallFlags.NONE, 5000, None).unpack()


if sys.argv[1] == "servir":
    serve()
elif sys.argv[1] == "clicar":
    call("/StatusNotifierItem", "org.kde.StatusNotifierItem", "Activate", GLib.Variant("(ii)", (0, 0)))
else:
    get = GLib.Variant("(ss)", ("org.kde.StatusNotifierItem", "Menu"))
    (menu,) = call("/StatusNotifierItem", "org.freedesktop.DBus.Properties", "Get", get)
    _, (_, _, items) = call(menu, "com.canonical.dbusmenu", "GetLayout", GLib.Variant("(iias)", (0, -1, [])))
    item = next(i for i, props, _ in items if props.get("label") == sys.argv[2])
    event = GLib.Variant("(isvu)", (item, "clicked", GLib.Variant("s", ""), 0))
    call(menu, "com.canonical.dbusmenu", "Event", event)
