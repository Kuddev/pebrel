#!/usr/bin/env python3
"""Private test portal; every event and response is synthetic and logged."""
from pathlib import Path
import json
import os
import signal
import sys
import time

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus)
root = "/org/freedesktop/portal/desktop"
trace = Path(sys.argv[1])
sessions = {}
objects = []


def log(event, **fields):
    with trace.open("a", encoding="utf-8") as output:
        output.write(json.dumps({"event": event, **fields}) + "\n")


class Request(dbus.service.Object):
    @dbus.service.signal("org.freedesktop.portal.Request", signature="ua{sv}")
    def Response(self, code, results):
        pass


class Session(dbus.service.Object):
    def __init__(self, path):
        super().__init__(bus, path)
        self.path = path
        sessions[path] = self
        self.action = None

    @dbus.service.method("org.freedesktop.portal.Session", in_signature="", out_signature="")
    def Close(self):
        log("close", session=self.path, action=self.action)
        sessions.pop(self.path, None)
        self.remove_from_connection()


def request(sender, options, code=None, results=None):
    owner = sender.lstrip(":").replace(".", "_")
    path = f"{root}/request/{owner}/{options['handle_token']}"
    obj = Request(bus, path)
    objects.append(obj)
    if code is not None:
        GLib.timeout_add(30, lambda: (obj.Response(code, results), False)[1])
    return dbus.ObjectPath(path)


class Desktop(dbus.service.Object):
    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, interface, property_name):
        assert interface == "org.freedesktop.portal.GlobalShortcuts" and property_name == "version"
        return dbus.UInt32(2)

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {"version": dbus.UInt32(2)}

    @dbus.service.method("org.freedesktop.portal.GlobalShortcuts", in_signature="a{sv}", out_signature="o", sender_keyword="sender")
    def CreateSession(self, options, sender):
        owner = sender.lstrip(":").replace(".", "_")
        path = f"{root}/session/{owner}/{options['session_handle_token']}"
        objects.append(Session(path))
        log("create", session=path)
        return request(sender, options, 0, {"session_handle": dbus.ObjectPath(path)})

    @dbus.service.method("org.freedesktop.portal.GlobalShortcuts", in_signature="oa(sa{sv})sa{sv}", out_signature="o", sender_keyword="sender")
    def BindShortcuts(self, session, shortcuts, parent, options, sender):
        action, info = shortcuts[0]
        trigger = str(info["preferred_trigger"])
        sessions[str(session)].action = str(action)
        log("bind", session=str(session), action=str(action), trigger=trigger)
        if str(action) == "window-toggle" and trigger.endswith("+Z"):
            return request(sender, options)
        if str(action) == "window-toggle" and trigger.endswith("+X"):
            return request(sender, options, 1, {})
        assigned = "wrong-action" if str(action) == "window-toggle" and trigger.endswith("+Q") else str(action)
        bindings = dbus.Array([(assigned, dbus.Dictionary({"description": str(action), "trigger_description": f"Desktop {trigger}"}, signature="sv"))], signature="(sa{sv})")
        return request(sender, options, 0, {"shortcuts": bindings})

    @dbus.service.signal("org.freedesktop.portal.GlobalShortcuts", signature="osta{sv}")
    def Activated(self, session, action, timestamp, options):
        pass

    @dbus.service.signal("org.freedesktop.portal.GlobalShortcuts", signature="osta{sv}")
    def Deactivated(self, session, action, timestamp, options):
        pass

    @dbus.service.method("org.pebrel.PortalProbe", in_signature="", out_signature="u")
    def CountSessions(self):
        return len(sessions)

    @dbus.service.method("org.pebrel.PortalProbe", in_signature="ss", out_signature="")
    def Pulse(self, action, token):
        target = next(value for value in sessions.values() if value.action == str(action))
        stamp = int(time.time() * 1000)
        self.Activated(target.path, action, stamp, {"activation_token": str(token)})
        self.Deactivated(target.path, action, stamp + 1, {})
        log("pulse", action=str(action), session=target.path, token=str(token))

    @dbus.service.method("org.pebrel.PortalProbe", in_signature="suu", out_signature="u")
    def Burst(self, action, count, pid):
        target = next(value for value in sessions.values() if value.action == str(action))
        os.kill(int(pid), signal.SIGSTOP)
        try:
            # Queue complete pairs while every consumer thread is stopped.
            self.Activated(root + "/session/unrelated", action, 0, {})
            self.Activated(target.path, "unrelated", 0, {})
            for index in range(int(count)):
                options = {"activation_token": f"{action}-{index}"}
                self.Activated(target.path, action, index * 2, options)
                self.Activated(target.path, action, index * 2, options)
                self.Deactivated(root + "/session/unrelated", action, index * 2, {})
                self.Deactivated(target.path, action, index * 2 + 1, {})
            log("burst", action=str(action), expected=int(count))
            bus.flush()
        finally:
            os.kill(int(pid), signal.SIGCONT)
        return count


objects.append(Desktop(bus, root))
log("ready")
GLib.MainLoop().run()
