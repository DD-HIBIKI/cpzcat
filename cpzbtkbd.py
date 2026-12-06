#!/usr/bin/env python3
"""cpzbtkbd - Cardputer Zero as a Bluetooth (BLE HID / HOGP) keyboard.

Reads the terminal (whatever the launcher's VT gives us: letters, Fn symbols,
escape sequences) and forwards it to a paired phone as standard HID keystrokes.

Protocol: HID over GATT (service 0x1812).  Tested against iOS / Android / Linux.
Multiple hosts may pair; input is delivered to every host that is subscribed.

Quit with Ctrl+\\  (0x1c) or Ctrl+Q (0x11).
"""

import argparse
import fcntl
import os
import queue
import select
import signal
import socket
import sys
import termios
import threading
import time
import tty

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

LOG_PATH = "/tmp/cpzbtkbd.log"


def log(msg):
    try:
        line = time.strftime("%H:%M:%S ") + str(msg) + "\n"
        with open(LOG_PATH, "a") as f:
            f.write(line)
    except Exception:
        pass


# --------------------------------------------------------------- screen hook
# Every keystroke is also announced to the on-device pet (cpzcat) over a unix
# datagram socket. Best effort: if the pet is not running, the send is dropped.

KEY_SOCK = "/tmp/cpzcat.keys"
_key_sock = [None]


def _key_socket():
    if _key_sock[0] is None:
        try:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
            s.setblocking(False)
            _key_sock[0] = s
        except OSError:
            _key_sock[0] = False
    return _key_sock[0] or None


def notify_ui(count=1):
    s = _key_socket()
    if not s:
        return
    try:
        s.sendto(b"k" * count, KEY_SOCK)
    except OSError:
        pass

BLUEZ = "org.bluez"
ADAPTER = "/org/bluez/hci0"
HID_UUID = "00001812-0000-1000-8000-00805f9b34fb"

APP_PATH = "/org/cpz/btkbd"
SVC_PATH = APP_PATH + "/service0"
ADV_PATH = APP_PATH + "/advertisement"
AGENT_PATH = APP_PATH + "/agent"

# ---------------------------------------------------------------- HID report

MOD_LCTRL, MOD_LSHIFT, MOD_LALT, MOD_LMETA = 0x01, 0x02, 0x04, 0x08

REPORT_MAP = bytes([
    0x05, 0x01,        # Usage Page (Generic Desktop)
    0x09, 0x06,        # Usage (Keyboard)
    0xA1, 0x01,        # Collection (Application)
    0x85, 0x01,        #   Report ID (1)
    0x05, 0x07,        #   Usage Page (Key Codes)
    0x19, 0xE0,        #   Usage Minimum (224)
    0x29, 0xE7,        #   Usage Maximum (231)
    0x15, 0x00,        #   Logical Minimum (0)
    0x25, 0x01,        #   Logical Maximum (1)
    0x75, 0x01,        #   Report Size (1)
    0x95, 0x08,        #   Report Count (8)
    0x81, 0x02,        #   Input (Data,Var,Abs)  ; modifier byte
    0x95, 0x01,        #   Report Count (1)
    0x75, 0x08,        #   Report Size (8)
    0x81, 0x01,        #   Input (Const)         ; reserved
    0x95, 0x05,        #   Report Count (5)
    0x75, 0x01,        #   Report Size (1)
    0x05, 0x08,        #   Usage Page (LEDs)
    0x19, 0x01,        #   Usage Minimum (1)
    0x29, 0x05,        #   Usage Maximum (5)
    0x91, 0x02,        #   Output (Data,Var,Abs) ; LEDs
    0x95, 0x01,        #   Report Count (1)
    0x75, 0x03,        #   Report Size (3)
    0x91, 0x01,        #   Output (Const)        ; padding
    0x95, 0x06,        #   Report Count (6)
    0x75, 0x08,        #   Report Size (8)
    0x15, 0x00,        #   Logical Minimum (0)
    0x25, 0x65,        #   Logical Maximum (101)
    0x05, 0x07,        #   Usage Page (Key Codes)
    0x19, 0x00,        #   Usage Minimum (0)
    0x29, 0x65,        #   Usage Maximum (101)
    0x81, 0x00,        #   Input (Data,Array)
    0xC0,              # End Collection
])

# key usage ids
K_ENTER, K_ESC, K_BACKSPACE, K_TAB, K_SPACE = 0x28, 0x29, 0x2A, 0x2B, 0x2C
K_CAPS = 0x39
K_UP, K_DOWN, K_LEFT, K_RIGHT = 0x52, 0x51, 0x50, 0x4F
K_INSERT, K_HOME, K_PGUP, K_DELETE, K_END, K_PGDN = 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E

_CHARS = {}
for _i, _c in enumerate("abcdefghijklmnopqrstuvwxyz"):
    _CHARS[_c] = (0, 0x04 + _i)
for _i, _c in enumerate("1234567890"):
    _CHARS[_c] = (0, 0x1E + _i)
for _c, _k in {"-": 0x2D, "=": 0x2E, "[": 0x2F, "]": 0x30, "\\": 0x31,
               ";": 0x33, "'": 0x34, "`": 0x35, ",": 0x36, ".": 0x37, "/": 0x38,
               " ": K_SPACE, "\n": K_ENTER, "\r": K_ENTER, "\t": K_TAB,
               "\x7f": K_BACKSPACE, "\x08": K_BACKSPACE}.items():
    _CHARS[_c] = (0, _k)
for _c, _k in {"!": 0x1E, "@": 0x1F, "#": 0x20, "$": 0x21, "%": 0x22, "^": 0x23,
               "&": 0x24, "*": 0x25, "(": 0x26, ")": 0x27, "_": 0x2D, "+": 0x2E,
               "{": 0x2F, "}": 0x30, "|": 0x31, ":": 0x33, '"': 0x34, "~": 0x35,
               "<": 0x36, ">": 0x37, "?": 0x38}.items():
    _CHARS[_c] = (MOD_LSHIFT, _k)
for _i, _c in enumerate("ABCDEFGHIJKLMNOPQRSTUVWXYZ"):
    _CHARS[_c] = (MOD_LSHIFT, 0x04 + _i)

_SEQS = {
    "\x1b[A": (0, K_UP), "\x1b[B": (0, K_DOWN),
    "\x1b[C": (0, K_RIGHT), "\x1b[D": (0, K_LEFT),
    "\x1b[H": (0, K_HOME), "\x1b[F": (0, K_END),
    "\x1bOH": (0, K_HOME), "\x1bOF": (0, K_END),
    "\x1b[1~": (0, K_HOME), "\x1b[4~": (0, K_END),
    "\x1b[2~": (0, K_INSERT), "\x1b[3~": (0, K_DELETE),
    "\x1b[5~": (0, K_PGUP), "\x1b[6~": (0, K_PGDN),
    "\x1b[Z": (MOD_LSHIFT, K_TAB),
    "\x1bOP": (0, 0x3A), "\x1bOQ": (0, 0x3B),
    "\x1bOR": (0, 0x3C), "\x1bOS": (0, 0x3D),
    "\x1b[15~": (0, 0x3E), "\x1b[17~": (0, 0x3F), "\x1b[18~": (0, 0x40),
    "\x1b[19~": (0, 0x41), "\x1b[20~": (0, 0x42), "\x1b[21~": (0, 0x43),
    "\x1b[23~": (0, 0x44), "\x1b[24~": (0, 0x45),
}


def char_to_key(ch):
    """Return (modifier, usage) or None."""
    if ch in _CHARS:
        return _CHARS[ch]
    o = ord(ch)
    if 0x01 <= o <= 0x1A:            # Ctrl+letter
        return (MOD_LCTRL, 0x04 + o - 1)
    return None


# ------------------------------------------------------------ dbus plumbing

class GattObject(dbus.service.Object):
    """One object path that serves both Properties and its own interface."""

    def __init__(self, bus, path, iface, props):
        dbus.service.Object.__init__(self, bus, path)
        self.iface = iface
        self._props = props

    # dbus-python has no built-in PropertiesChanged helper: declare the
    # standard signal explicitly, otherwise every notification raises
    # AttributeError and BlueZ reports the StartNotify/Value update as failed.
    @dbus.service.signal("org.freedesktop.DBus.Properties",
                         signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, invalidated):
        pass

    @dbus.service.method("org.freedesktop.DBus.Properties",
                         in_signature="ss", out_signature="v")
    def Get(self, iface, name):
        if name in self._props:
            return self._props[name]
        raise dbus.exceptions.DBusException(
            "org.freedesktop.DBus.Error.InvalidArgs", "no property " + name)

    @dbus.service.method("org.freedesktop.DBus.Properties",
                         in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return self._props if iface in (self.iface,) else {}

    @dbus.service.method("org.freedesktop.DBus.Properties",
                         in_signature="ssv", out_signature="")
    def Set(self, iface, name, value):
        self._props[name] = value


class Descriptor(GattObject):
    IFACE = "org.bluez.GattDescriptor1"

    def __init__(self, bus, index, uuid, char_path, value, parent):
        self.parent = parent
        path = "%s/desc%d" % (char_path, index)
        super().__init__(bus, path, self.IFACE, {
            "UUID": dbus.String(uuid),
            "Characteristic": dbus.ObjectPath(char_path),
            "Value": _bytes(value),
            "Flags": dbus.Array(["read"], signature="s"),
        })
        self.path = path

    @dbus.service.method(IFACE, in_signature="a{sv}", out_signature="ay")
    def ReadValue(self, options):
        return self._props["Value"]

    @dbus.service.method(IFACE, in_signature="aya{sv}", out_signature="")
    def WriteValue(self, value, options):
        self.parent.on_descriptor_write(self, bytes(value))


def _bytes(v):
    return dbus.Array([dbus.Byte(b) for b in bytes(v)], signature="y")


class Characteristic(GattObject):
    IFACE = "org.bluez.GattCharacteristic1"

    def __init__(self, bus, index, uuid, flags, service_path, value=b"",
                 descriptors=(), on_write=None, on_notify=None, parent=None):
        self.index = index
        self.path = "%s/char%d" % (service_path, index)
        self.parent = parent
        self._on_write = on_write
        self._on_notify = on_notify
        self._flags = list(flags)
        super().__init__(bus, self.path, self.IFACE, {
            "UUID": dbus.String(uuid),
            "Service": dbus.ObjectPath(service_path),
            "Value": _bytes(value),
            "Flags": dbus.Array(self._flags, signature="s"),
            "Notifying": dbus.Boolean(False),
            "Descriptors": dbus.Array([], signature="o"),
        })
        self.desc_objs = []
        for i, (duuid, dval) in enumerate(descriptors):
            d = Descriptor(bus, i, duuid, self.path, dval, self)
            self.desc_objs.append(d)
        self._props["Descriptors"] = dbus.Array(
            [dbus.ObjectPath(d.path) for d in self.desc_objs], signature="o")

    # --- GATT methods -----------------------------------------------------
    @dbus.service.method(IFACE, in_signature="a{sv}", out_signature="ay")
    def ReadValue(self, options):
        return self._props["Value"]

    @dbus.service.method(IFACE, in_signature="aya{sv}", out_signature="")
    def WriteValue(self, value, options):
        if self._on_write:
            self._on_write(bytes(value))

    @dbus.service.method(IFACE, in_signature="", out_signature="")
    def StartNotify(self):
        if not self._props["Notifying"]:
            self._props["Notifying"] = dbus.Boolean(True)
            self.PropertiesChanged(self.IFACE,
                                   {"Notifying": dbus.Boolean(True)}, [])
            if self._on_notify:
                self._on_notify(True)

    @dbus.service.method(IFACE, in_signature="", out_signature="")
    def StopNotify(self):
        if self._props["Notifying"]:
            self._props["Notifying"] = dbus.Boolean(False)
            self.PropertiesChanged(self.IFACE,
                                   {"Notifying": dbus.Boolean(False)}, [])
            if self._on_notify:
                self._on_notify(False)

    # --- helpers ----------------------------------------------------------
    def send(self, data):
        data = bytes(data)
        self._props["Value"] = _bytes(data)
        try:
            self.PropertiesChanged(self.IFACE, {"Value": _bytes(data)}, [])
        except Exception:
            pass


class Service(GattObject):
    IFACE = "org.bluez.GattService1"

    def __init__(self, bus, path, uuid, primary=True):
        super().__init__(bus, path, self.IFACE, {
            "UUID": dbus.String(uuid),
            "Primary": dbus.Boolean(primary),
            "Characteristics": dbus.Array([], signature="o"),
        })
        self.path = path
        self.chars = []

    def add(self, char):
        self.chars.append(char)
        self._props["Characteristics"] = dbus.Array(
            [dbus.ObjectPath(c.path) for c in self.chars], signature="o")


class Application(dbus.service.Object):
    IFACE = "org.freedesktop.DBus.ObjectManager"

    def __init__(self, bus):
        dbus.service.Object.__init__(self, bus, APP_PATH)
        self.services = []
        self._extra = []            # descriptors
        self._by_path = {}

    def add_service(self, svc):
        self.services.append(svc)
        self._by_path[svc.path] = (svc.IFACE, svc)

    def add_char(self, ch):
        self._by_path[ch.path] = (ch.IFACE, ch)

    def add_desc(self, d):
        self._by_path[d.path] = (d.IFACE, d)

    @dbus.service.method(IFACE, in_signature="", out_signature="a{oa{sa{sv}}}")
    def GetManagedObjects(self):
        out = {}
        for path, (iface, obj) in self._by_path.items():
            out[dbus.ObjectPath(path)] = {iface: obj._props}
        return out


class Advertisement(dbus.service.Object):
    IFACE = "org.bluez.LEAdvertisement1"

    def __init__(self, bus, name):
        dbus.service.Object.__init__(self, bus, ADV_PATH)
        self._props = {
            "Type": dbus.String("peripheral"),
            "ServiceUUIDs": dbus.Array([HID_UUID], signature="s"),
            "LocalName": dbus.String(name),
            "Appearance": dbus.UInt16(0x03C1),      # keyboard
            "Includes": dbus.Array(["tx-power"], signature="s"),
        }

    @dbus.service.method(IFACE, in_signature="", out_signature="")
    def Release(self):
        pass

    @dbus.service.method("org.freedesktop.DBus.Properties",
                         in_signature="ss", out_signature="v")
    def Get(self, iface, name):
        return self._props[name]

    @dbus.service.method("org.freedesktop.DBus.Properties",
                         in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return self._props


_PASSKEY = {"code": None}


_RERENDER = [lambda: None]


def show_passkey(code):
    """Pairing code from the phone, shown on screen for reference."""
    _PASSKEY["code"] = code
    if not _QUIET[0]:
        ui("\x1b[2J\x1b[H \x1b[1;37m PAIRING\x1b[0m\r\n\r\n"
           " code: \x1b[1;37m%06d\x1b[0m\r\n\r\n"
           " confirm it on the phone\r\n" % code)
        GLib.timeout_add(9000, lambda: (_RERENDER[0](), False)[1])


_QUIET = [False]


class Agent(dbus.service.Object):
    IFACE = "org.bluez.Agent1"

    def __init__(self, bus):
        dbus.service.Object.__init__(self, bus, AGENT_PATH)

    @dbus.service.method(IFACE, in_signature="", out_signature="")
    def Release(self):
        pass

    @dbus.service.method(IFACE, in_signature="o", out_signature="s")
    def RequestPinCode(self, device):
        return "0000"

    @dbus.service.method(IFACE, in_signature="os", out_signature="")
    def DisplayPinCode(self, device, pincode):
        pass

    @dbus.service.method(IFACE, in_signature="o", out_signature="u")
    def RequestPasskey(self, device):
        return dbus.UInt32(0)

    @dbus.service.method(IFACE, in_signature="ouq", out_signature="")
    def DisplayPasskey(self, device, passkey, entered):
        log("display passkey %06d for %s" % (int(passkey), device))
        show_passkey(int(passkey))

    @dbus.service.method(IFACE, in_signature="ou", out_signature="")
    def RequestConfirmation(self, device, passkey):
        log("confirm passkey %06d for %s -> accepted" % (int(passkey), device))
        show_passkey(int(passkey))

    @dbus.service.method(IFACE, in_signature="o", out_signature="")
    def RequestAuthorization(self, device):
        pass

    @dbus.service.method(IFACE, in_signature="os", out_signature="")
    def AuthorizeService(self, device, uuid):
        pass

    @dbus.service.method(IFACE, in_signature="", out_signature="")
    def Cancel(self):
        pass


# ------------------------------------------------------------------ screen

def ui(text, clear=False):
    if clear:
        sys.stdout.write("\x1b[2J\x1b[H")
    else:
        sys.stdout.write("\x1b[H")
    sys.stdout.write(text)
    sys.stdout.write("\x1b[J")
    sys.stdout.flush()


# ------------------------------------------------------------------- app

class BtKeyboard(object):
    def __init__(self, name="CPZ Keyboard", quiet=False):
        self.name = name
        self.quiet = quiet
        self.sent = 0
        self.last = []
        self.connected = []
        self.lock = threading.Lock()
        self.q = queue.Queue()
        self.leds = 0
        self.boot_mode = False
        self._notify = False

        self.bus = dbus.SystemBus()
        self.app = Application(self.bus)

        svc = Service(self.bus, SVC_PATH, HID_UUID)
        self.app.add_service(svc)
        self._add_char(svc, "00002a4a-0000-1000-8000-00805f9b34fb",
                       ["read", "encrypt-read"],
                       bytes([0x11, 0x01, 0x00, 0x03]))            # HID info
        self._add_char(svc, "00002a4b-0000-1000-8000-00805f9b34fb",
                       ["read", "encrypt-read"],
                       REPORT_MAP)                                 # report map
        self._add_char(svc, "00002a4c-0000-1000-8000-00805f9b34fb",
                       ["write-without-response", "encrypt-write"], b"")            # control point
        # input report (id 1)
        self.report = self._add_char(
            svc, "00002a4d-0000-1000-8000-00805f9b34fb",
            ["read", "notify", "encrypt-read", "encrypt-notify"], bytes(8),
            descriptors=[("00002908-0000-1000-8000-00805f9b34fb",
                          bytes([0x01, 0x01]))],
            on_notify=self._set_notify)
        # output report (LEDs, id 1)
        self._add_char(svc, "00002a4d-0000-1000-8000-00805f9b34fb",
                       ["read", "write", "write-without-response",
                        "encrypt-read", "encrypt-write"], bytes([0, 0]),
                       descriptors=[("00002908-0000-1000-8000-00805f9b34fb",
                                     bytes([0x01, 0x02]))],
                       on_write=self._on_led)
        self._add_char(svc, "00002a4e-0000-1000-8000-00805f9b34fb",
                       ["read", "write-without-response",
                        "encrypt-read", "encrypt-write"], bytes([1]),
                       on_write=self._on_proto)                    # protocol mode
        self.boot = self._add_char(
            svc, "00002a22-0000-1000-8000-00805f9b34fb",
            ["read", "notify", "encrypt-read", "encrypt-notify"], bytes(8),
            on_notify=self._set_notify)
        self._add_char(svc, "00002a32-0000-1000-8000-00805f9b34fb",
                       ["read", "write", "write-without-response",
                        "encrypt-read", "encrypt-write"], bytes([0]),
                       on_write=self._on_led)

        self.adv = Advertisement(self.bus, name)
        self.agent = Agent(self.bus)

        adapter = self.bus.get_object(BLUEZ, ADAPTER)
        self.adapter = dbus.Interface(adapter, "org.freedesktop.DBus.Properties")
        self.gatt_mgr = dbus.Interface(adapter, "org.bluez.GattManager1")
        self.adv_mgr = dbus.Interface(adapter, "org.bluez.LEAdvertisingManager1")

        self._register_agent()
        self._power_on()
        self._register_gatt()
        self._register_adv()
        self._watch_devices()
        _RERENDER[0] = self._render
        log("started name=%r adv=%s" % (self.name, APP_PATH))

    # -- helpers ---------------------------------------------------------
    def _add_char(self, svc, uuid, flags, value=b"", descriptors=(),
                  on_write=None, on_notify=None):
        ch = Characteristic(self.bus, len(svc.chars), uuid, flags, svc.path,
                            value=value, descriptors=descriptors,
                            on_write=on_write, on_notify=on_notify, parent=self)
        svc.add(ch)
        self.app.add_char(ch)
        for d in ch.desc_objs:
            self.app.add_desc(d)
        return ch

    def _register_agent(self):
        try:
            mgr = dbus.Interface(self.bus.get_object(BLUEZ, "/org/bluez"),
                                 "org.bluez.AgentManager1")
            # iOS refuses Just Works (NoInputNoOutput) for HID keyboards:
            # it wants an authenticated pairing.  DisplayYesNo gives LE Secure
            # Connections "numeric comparison" -> the phone shows a 6-digit
            # code and we confirm it (auto-accept, code is logged/shown).
            mgr.RegisterAgent(dbus.ObjectPath(AGENT_PATH), "DisplayYesNo")
            mgr.RequestDefaultAgent(dbus.ObjectPath(AGENT_PATH))
        except Exception as e:
            print("agent:", e, file=sys.stderr)

    def _power_on(self):
        # Discoverable stays off on purpose: that flag controls *classic*
        # BR/EDR visibility, and the phone would otherwise pair with the
        # audio/HFP side of the adapter.  LE advertising is separate.
        for k, v in (("Powered", dbus.Boolean(True)),
                     ("Pairable", dbus.Boolean(True)),
                     ("PairableTimeout", dbus.UInt32(0)),
                     ("Discoverable", dbus.Boolean(False)),
                     ("DiscoverableTimeout", dbus.UInt32(0))):
            try:
                self.adapter.Set("org.bluez.Adapter1", k, v)
            except Exception as e:
                print("set %s: %s" % (k, e), file=sys.stderr)

    def _register_gatt(self):
        loop = GLib.MainLoop()
        done = {}

        def ok():
            done["ok"] = True
            loop.quit()

        def err(e):
            done["err"] = str(e)
            loop.quit()

        self.gatt_mgr.RegisterApplication(
            dbus.ObjectPath(APP_PATH), {}, reply_handler=ok, error_handler=err)
        GLib.timeout_add(5000, loop.quit)
        loop.run()
        if "err" in done:
            raise RuntimeError("RegisterApplication failed: " + done["err"])

    def _register_adv(self):
        loop = GLib.MainLoop()
        done = {}

        def ok():
            done["ok"] = True
            loop.quit()

        def err(e):
            done["err"] = str(e)
            loop.quit()

        self.adv_mgr.RegisterAdvertisement(
            dbus.ObjectPath(ADV_PATH), {}, reply_handler=ok, error_handler=err)
        GLib.timeout_add(5000, loop.quit)
        loop.run()
        if "err" in done:
            raise RuntimeError("RegisterAdvertisement failed: " + done["err"])

    # -- device tracking -------------------------------------------------
    def _watch_devices(self):
        om = dbus.Interface(self.bus.get_object(BLUEZ, "/"),
                            "org.freedesktop.DBus.ObjectManager")
        om.connect_to_signal("InterfacesAdded", self._dev_added)
        try:
            objs = om.GetManagedObjects()
        except Exception:
            objs = {}
        for path, ifaces in objs.items():
            if "org.bluez.Device1" in ifaces:
                self._dev_added(path, ifaces)

    def _dev_added(self, path, ifaces):
        dev = ifaces.get("org.bluez.Device1")
        if not dev:
            return
        name = str(dev.get("Alias") or dev.get("Name") or dev.get("Address"))
        try:
            props = dbus.Interface(
                self.bus.get_object(BLUEZ, path), "org.freedesktop.DBus.Properties")
            props.connect_to_signal("PropertiesChanged", self._dev_changed)
        except Exception:
            return
        if dev.get("Connected"):
            self._mark(name, path, True)

    def _dev_changed(self, iface, changed, invalidated, path=None):
        if iface != "org.bluez.Device1":
            return
        path = path or self._sender_path()
        name = self._dev_name(path)
        if "Connected" in changed:
            self._mark(name, path, bool(changed["Connected"]))
        elif "Name" in changed or "Alias" in changed:
            self._render()

    def _sender_path(self):
        return self._cur_sender

    def _dev_name(self, path):
        try:
            props = dbus.Interface(
                self.bus.get_object(BLUEZ, path), "org.freedesktop.DBus.Properties")
            d = props.GetAll("org.bluez.Device1")
            return str(d.get("Alias") or d.get("Name") or d.get("Address"))
        except Exception:
            return str(path).split("/")[-1].replace("_", ":")

    # Signals from PropertiesChanged carry the object path as sender path.
    _cur_sender = ""

    def _mark(self, name, path, on):
        log("device %s %s (%s)" % (name, "connected" if on else "disconnected", path))
        with self.lock:
            if on:
                if name not in self.connected:
                    self.connected.append(name)
            else:
                if name in self.connected:
                    self.connected.remove(name)
        self._render()

    # -- report callbacks ------------------------------------------------
    def _set_notify(self, on):
        self._notify = on
        log("StartNotify" if on else "StopNotify")
        self._render()

    def _on_led(self, data):
        if data:
            self.leds = data[0]
        self._render()

    def _on_proto(self, data):
        if data:
            self.boot_mode = (data[0] == 0)
        self._render()

    # -- sending ---------------------------------------------------------
    def _send_raw(self, mods, keys, boot=False):
        rep = bytes([mods, 0] + list(keys) + [0] * (6 - len(keys)))
        self.report.send(rep)
        if self.boot_mode:
            self.boot.send(bytes([mods, 0] + list(keys) + [0] * (6 - len(keys))))

    def key(self, mods, usage):
        self.q.put((mods, usage))
        notify_ui()

    def _sender_loop(self):
        while True:
            item = self.q.get()
            if item is None:
                break
            mods, usage = item
            log("key mods=%02x usage=%02x queue=%d" % (mods, usage, self.q.qsize()))
            if usage:
                self._send_raw(mods, [usage])
                time.sleep(0.012)
            self._send_raw(0, [])
            with self.lock:
                self.sent += 1
                if usage:
                    ch = REVERSEMAP.get(usage)
                    if mods & MOD_LSHIFT and ch and ch.isalpha():
                        ch = ch.upper()
                    self.last.append(ch or "?")
                    self.last = self.last[-10:]
            self._render()
            time.sleep(0.004)

    # -- screen ----------------------------------------------------------
    def _render(self):
        if self.quiet:
            return
        with self.lock:
            n = self.sent
            last = "".join(self.last)
            conn = ", ".join(self.connected) if self.connected else "-"
        code = _PASSKEY["code"]
        if self.connected:
            head = "\x1b[1;32mCONNECTED\x1b[0m"
        else:
            head = "\x1b[1;37madvertising\x1b[0m"
        lines = [
            "\x1b[1;37m BT Keyboard\x1b[0m  " + self.name,
            "",
            " " + head + "   notify: " + ("yes" if self._notify else "no"),
            " host: " + (conn[:24] if self.connected else "-"),
            "",
            " sent %-6d%s" % (n, ("  pair %06d" % code) if code else ""),
            " " + last[:30],
            "",
            " pair: phone > Bluetooth",
            "   tap \"CPZ Keyboard\"",
            " quit: Ctrl+\\   keys: 46",
        ]
        ui("\r\n".join(lines) + "\r\n")

    # -- stdin -----------------------------------------------------------
    def _decode(self, buf):
        """Split a byte buffer into key events; returns leftover."""
        while buf:
            if buf[0:1] == b"\x1b":
                seq = self._match_seq(buf)
                if seq is None:
                    if len(buf) == 1:
                        break               # wait for more
                    key = char_to_key("\x1b")
                    if key:
                        self.key(*key)
                    buf = buf[1:]
                    continue
                name, key = seq
                buf = buf[name:]
                if key:
                    self.key(*key)
                continue
            b0 = buf[0]
            try:
                ch = buf.decode("utf-8", "ignore")[0]
                ln = len(ch.encode("utf-8"))
            except Exception:
                ch, ln = chr(b0), 1
            buf = buf[ln:]
            key = char_to_key(ch)
            if key:
                self.key(*key)
        return buf

    def _match_seq(self, buf):
        # longest sequence first
        for seq in sorted(_SEQS, key=len, reverse=True):
            s = seq.encode()
            if buf.startswith(s):
                return (len(s), _SEQS[seq])
            if s.startswith(buf):           # incomplete: wait for more bytes
                return None
        return None


REVERSEMAP = {v[1]: k for k, v in _CHARS.items() if not k.isupper()}


# -------------------------------------------------------------------- main

QUIT_KEYS = (b"\x1c",)          # Ctrl+\


def dump_keys():
    """Debug: print raw bytes the launcher's VT delivers for each key."""
    fd = sys.stdin.fileno()
    saved = termios.tcgetattr(fd) if sys.stdin.isatty() else None
    if saved:
        tty.setraw(fd)
    sys.stdout.write("raw key dump (Ctrl+\\ quits)\r\n")
    sys.stdout.flush()
    try:
        while True:
            data = os.read(fd, 64)
            if not data or any(k in data for k in QUIT_KEYS):
                break
            hexs = " ".join("%02x" % b for b in data)
            sys.stdout.write("%-26s %s\r\n" % (hexs, data.decode("utf-8", "replace")))
            sys.stdout.flush()
    finally:
        if saved:
            termios.tcsetattr(fd, termios.TCSADRAIN, saved)
    return 0


def main():
    ap = argparse.ArgumentParser(description="CPZ as a BLE HID keyboard")
    ap.add_argument("--name", default="CPZ Keyboard")
    ap.add_argument("--quiet", action="store_true", help="no screen output")
    ap.add_argument("--dump", action="store_true",
                    help="only dump raw key bytes (no bluetooth)")
    args = ap.parse_args()

    if args.dump:
        return dump_keys()

    _QUIET[0] = args.quiet

    # one instance only: a second copy would register a second HID service
    # and iOS would see two keyboards (and subscribe to the wrong handles)
    global _LOCKFILE
    _LOCKFILE = open("/tmp/cpzbtkbd.lock", "w")
    try:
        fcntl.flock(_LOCKFILE, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        print("BT Keyboard is already running (second instance refused).")
        return 1

    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)

    try:
        kb = BtKeyboard(name=args.name, quiet=args.quiet)
    except Exception as e:
        print("failed to start: %s" % e)
        return 1

    loop = GLib.MainLoop()
    state = {"buf": b"", "stop": False}

    def shutdown(reason=""):
        if state["stop"]:
            return
        state["stop"] = True
        try:
            kb.adv_mgr.UnregisterAdvertisement(dbus.ObjectPath(ADV_PATH))
        except Exception:
            pass
        try:
            kb.gatt_mgr.UnregisterApplication(dbus.ObjectPath(APP_PATH))
        except Exception:
            pass
        try:
            kb.adapter.Set("org.bluez.Adapter1", "Discoverable", dbus.Boolean(False))
        except Exception:
            pass
        loop.quit()

    def on_signal(*_):
        shutdown("signal")
        return True

    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        GLib.unix_signal_add(GLib.PRIORITY_HIGH, sig, on_signal)

    fd = sys.stdin.fileno()
    saved = None
    if sys.stdin.isatty():
        saved = termios.tcgetattr(fd)
        tty.setraw(fd)

    def on_stdin(_fd, _cond):
        try:
            data = os.read(_fd, 512)
        except OSError:
            return False
        if not data:
            return False
        if any(k in data for k in QUIT_KEYS):
            shutdown("quit key")
            return False
        state["buf"] = kb._decode(state["buf"] + data)
        return True

    threading.Thread(target=kb._sender_loop, daemon=True).start()
    GLib.io_add_watch(fd, GLib.IO_IN, on_stdin)
    kb._render()

    try:
        loop.run()
    finally:
        if saved is not None:
            try:
                termios.tcsetattr(fd, termios.TCSADRAIN, saved)
            except Exception:
                pass
        if not args.quiet:
            ui("\x1b[2J\x1b[H BT Keyboard stopped\r\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
