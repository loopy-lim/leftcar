#!/usr/bin/env python3
import json
import sys
import time

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ITEM = "org.kde.StatusNotifierItem"
MENU = "com.canonical.dbusmenu"
request_path, response_path = sys.argv[1], sys.argv[2]
DBusGMainLoop(set_as_default=True)
loop = GLib.MainLoop()
bus = dbus.SessionBus()


class Watcher(dbus.service.Object):
    def __init__(self):
        super().__init__(bus, "/StatusNotifierWatcher")
        self.items: list[str] = []
        self.done = False

    @dbus.service.method("org.kde.StatusNotifierWatcher", in_signature="s", out_signature="")
    def RegisterStatusNotifierItem(self, service):
        self.items.append(str(service))

    @dbus.service.method("org.kde.StatusNotifierWatcher", in_signature="s", out_signature="")
    def RegisterStatusNotifierHost(self, _service):
        pass

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        return self.GetAll(interface)[name]

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        assert interface == "org.kde.StatusNotifierWatcher"
        return {
            "IsStatusNotifierHostRegistered": dbus.Boolean(True),
            "RegisteredStatusNotifierItems": dbus.Array(self.items, signature="s"),
            "ProtocolVersion": dbus.Int32(0),
        }


def item_object(watcher):
    if not watcher.items:
        raise RuntimeError("no tray item registered")
    return bus.get_object(watcher.items[-1], "/StatusNotifierItem")


def menu_object(watcher):
    item = item_object(watcher)
    props = dbus.Interface(item, dbus.PROPERTIES_IFACE).GetAll(ITEM)
    return bus.get_object(watcher.items[-1], str(props["Menu"]))


def menu_entries(menu):
    layout = dbus.Interface(menu, MENU).GetLayout(0, -1, ["label"])
    revision, root = layout
    entries = []
    stack = [root]
    while stack:
        node_id, props, children = stack.pop()
        label = props.get("label")
        if isinstance(label, dbus.String):
            entries.append((int(node_id), str(label)))
        stack.extend(children)
    return int(revision), entries


def handle(watcher, request):
    cmd = request["cmd"]
    if cmd == "wait_item":
        return {"service": watcher.items[-1] if watcher.items else None}
    item = item_object(watcher)
    if cmd == "inspect":
        props = dbus.Interface(item, dbus.PROPERTIES_IFACE).GetAll(ITEM)
        pixmap = bytes(props["IconPixmap"][0][2])
        tooltip = props["ToolTip"]
        return {
            "title": str(props["Title"]),
            "status": str(props["Status"]),
            "tooltipTitle": str(tooltip[2]),
            "tooltipDescription": str(tooltip[3]),
            "dotPixel": list(pixmap[(48 * 64 + 48) * 4 : (48 * 64 + 48) * 4 + 4]),
            "menuPath": str(props["Menu"]),
            "menu": menu_entries(menu_object(watcher))[1],
        }
    if cmd == "activate":
        dbus.Interface(item, ITEM).Activate(0, 0)
        return {"ok": True}
    if cmd == "click":
        menu = menu_object(watcher)
        entries = menu_entries(menu)[1]
        for entry_id, label in entries:
            if label == request["label"]:
                dbus.Interface(menu, MENU).Event(entry_id, "clicked", 0, 0)
                return {"ok": True}
        return {"ok": False, "menu": entries}
    raise RuntimeError(f"unknown command {cmd}")


watcher = Watcher()
watcher_name = dbus.service.BusName("org.kde.StatusNotifierWatcher", bus)
sequence = 0
try:
    with open(request_path, "r", encoding="utf-8") as handle_file:
        for line in handle_file:
            pass
        offset = handle_file.tell()
except FileNotFoundError:
    offset = 0


def poll():
    global sequence, offset
    try:
        with open(request_path, "r", encoding="utf-8") as handle_file:
            handle_file.seek(offset)
            for line in handle_file:
                offset += len(line.encode("utf-8"))
                request = json.loads(line)
                sequence = request["seq"]
                try:
                    reply = {"seq": sequence, **handle(watcher, request)}
                except Exception as error:
                    reply = {"seq": sequence, "error": str(error)}
                with open(response_path, "a", encoding="utf-8") as responses:
                    responses.write(json.dumps(reply, ensure_ascii=False) + "\n")
    except FileNotFoundError:
        pass
    return not watcher.done


GLib.timeout_add(50, poll)
loop.run()
