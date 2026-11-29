"""An isolated Settings portal exposing opposite standard and legacy values."""
import fnmatch
import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

SETTINGS = "org.freedesktop.portal.Settings"
APPEARANCE = "org.freedesktop.appearance"
GNOME = "org.gnome.desktop.interface"


class Unknown(dbus.DBusException):
    _dbus_error_name = "org.freedesktop.portal.Error.NotFound"


class Portal(dbus.service.Object):
    def __init__(self, bus_name):
        super().__init__(bus_name, "/org/freedesktop/portal/desktop")
        self.reduced = 1

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, interface, key):
        if interface == SETTINGS and key == "version":
            return dbus.UInt32(2)
        raise Unknown(key)

    @dbus.service.method(SETTINGS, in_signature="ss", out_signature="v")
    def Read(self, namespace, key):
        if (namespace, key) == (APPEARANCE, "reduced-motion"):
            return dbus.UInt32(self.reduced)
        if (namespace, key) == (GNOME, "enable-animations"):
            return dbus.Boolean(self.reduced == 1)
        if (namespace, key) in ((APPEARANCE, "color-scheme"), (APPEARANCE, "contrast")):
            return dbus.UInt32(0)
        raise Unknown(key)

    @dbus.service.method(SETTINGS, in_signature="as", out_signature="a{sa{sv}}")
    def ReadAll(self, namespaces):
        values = {APPEARANCE: {"reduced-motion": self.Read(APPEARANCE, "reduced-motion")},
                  GNOME: {"enable-animations": self.Read(GNOME, "enable-animations")}}
        return {n: v for n, v in values.items() if not namespaces
                or any(fnmatch.fnmatchcase(n, k) for k in namespaces)}

    @dbus.service.signal(SETTINGS, signature="ssv")
    def SettingChanged(self, namespace, key, value):
        pass

    @dbus.service.method("org.pebrel.TestMotion", in_signature="u", out_signature="")
    def Set(self, value):
        self.reduced = int(value)
        for ns,key in [(APPEARANCE,"reduced-motion"),(GNOME,"enable-animations")]:
            self.SettingChanged(ns,key,self.Read(ns,key))


if __name__ == "__main__":
    DBusGMainLoop(set_as_default=True)
    bus_name = dbus.service.BusName("org.freedesktop.portal.Desktop", dbus.SessionBus(),
                                    do_not_queue=True)
    portal = Portal(bus_name)
    GLib.MainLoop().run()
