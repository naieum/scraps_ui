#!/usr/bin/env python3
"""Exercise the real AT-SPI adapter with an isolated session bus and display.

Usage: python3 scripts/test-linux-services.py /path/to/scraps_ui_gallery
Requires Xvfb, xauth, Python dbus + GObject, dbus-run-session, and AT-SPI.
The portal, notification server and tray watcher below are test doubles.
The app, UI event path, AT-SPI registry and D-Bus traffic are real.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

WATCH = "org.kde.StatusNotifierWatcher"
PORTAL = "org.freedesktop.portal.Desktop"
NOTIFY = "org.freedesktop.Notifications"
PROPS = "org.freedesktop.DBus.Properties"
A11Y = "org.a11y.atspi"
ROOT = "/org/a11y/atspi"
CONFIG = "SCRAPS_UI_PRIVATE_TEST"


def launch(binary):
    # Never talk to the user's notification daemon, tray, accessibility bus
    # or real display. All files, including dconf state, are private to this run.
    with tempfile.TemporaryDirectory(prefix="scraps_ui-services-") as tmp:
        script = str(Path(__file__).resolve())
        env = dict(os.environ, HOME=tmp, SCRAPS_UI_WINDOW_BACKEND="x11", SCRAPS_UI_BENCH="1")
        for kind in ("RUNTIME_DIR", "CONFIG_HOME", "CACHE_HOME", "DATA_HOME"):
            path = Path(tmp, kind.lower())
            path.mkdir(mode=0o700)
            env[f"XDG_{kind}"] = str(path)
        for key in ("DBUS_SESSION_BUS_ADDRESS", "AT_SPI_BUS_ADDRESS", "WAYLAND_DISPLAY", "DISPLAY"):
            env.pop(key, None)
        env[CONFIG] = tmp
        return subprocess.call(["xvfb-run", "-a", "-s", "-screen 0 1280x960x24",
                                "dbus-run-session", "--", sys.executable, "-u", script,
                                "--session", str(Path(binary).resolve())], env=env, cwd=tmp)


def provide():
    import dbus
    import dbus.service as service
    from dbus.mainloop.glib import DBusGMainLoop
    from gi.repository import GLib
    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    names = [service.BusName(n, bus=bus, do_not_queue=True) for n in [WATCH, PORTAL, NOTIFY]]

    class Watcher(service.Object):
        @service.method(WATCH, in_signature="s", out_signature="")
        def RegisterStatusNotifierItem(self, name):
            Path("tray").write_text(str(name))

        @service.method(PROPS, in_signature="ss", out_signature="v")
        def Get(self, interface, key):
            return self.GetAll(interface)[key]

        @service.method(PROPS, in_signature="s", out_signature="a{sv}")
        def GetAll(self, interface):
            return {"IsStatusNotifierHostRegistered": dbus.Boolean(True),
                    "RegisteredStatusNotifierItems": dbus.Array([], signature="s"),
                    "ProtocolVersion": dbus.Int32(0)}

    class Messages(service.Object):
        @service.method(NOTIFY, in_signature="susssasa{sv}i", out_signature="u")
        def Notify(self, app, replace, icon, summary, body, actions, hints, timeout):
            Path("notification").write_text(json.dumps([summary, body]))
            return dbus.UInt32(1)

        @service.method(NOTIFY, in_signature="", out_signature="as")
        def GetCapabilities(self):
            return ["body"]

        @service.method(NOTIFY, in_signature="", out_signature="ssss")
        def GetServerInformation(self):
            return ("Test", "scrapsUI", "1", "1.2")

    class Request(service.Object):
        @service.signal("org.freedesktop.portal.Request", signature="ua{sv}")
        def Response(self, code, results):
            pass

    class Chooser(service.Object):
        @service.method("org.freedesktop.portal.FileChooser", in_signature="ssa{sv}",
                        out_signature="o", sender_keyword="sender")
        def SaveFile(self, parent, title, options, sender=None):
            ident = str(sender).lstrip(":").replace(".", "_")
            path = f"/org/freedesktop/portal/desktop/request/{ident}/{options['handle_token']}"
            request = Request(bus, path)
            uri = (Path.cwd() / "export.bui.json").as_uri()
            GLib.timeout_add(150, request.Response, 0, {"uris": dbus.Array([uri], signature="s")})
            return dbus.ObjectPath(path)

    objects = [Watcher(names[0], "/StatusNotifierWatcher"),
               Chooser(names[1], "/org/freedesktop/portal/desktop"),
               Messages(names[2], "/org/freedesktop/Notifications")]
    Path("server").write_text(bus.get_unique_name())
    GLib.MainLoop().run()
    return len(objects)


def wait_for(reason, condition, process):
    deadline = time.monotonic() + float(os.environ.get("SCRAPS_UI_TEST_TIMEOUT", "100"))
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"process exited with {process.returncode} during {reason}")
        value = condition()
        if value:
            return value
        time.sleep(0.25)
    raise TimeoutError(reason)


def session(binary):
    import dbus
    server = subprocess.Popen([sys.executable, "-u", __file__, "--provider"])
    app = None
    try:
        wait_for("test service startup", Path("server").is_file, server)
        bus = dbus.SessionBus()
        for name in [WATCH, NOTIFY, PORTAL]:
            if bus.get_name_owner(name) != Path("server").read_text():
                raise RuntimeError(f"Refusing to use a non-test service for {name}")
        status = bus.get_object("org.a11y.Bus", "/org/a11y/bus")
        status.Set("org.a11y.Status", "IsEnabled", dbus.Boolean(True), dbus_interface=PROPS)
        address = status.GetAddress(dbus_interface="org.a11y.Bus")
        a11y = dbus.bus.BusConnection(address)

        def obj(key):
            return a11y.get_object(str(key[0]), str(key[1]), introspect=False)

        desktop = obj((A11Y + ".Registry", ROOT + "/accessible/root"))
        print("AT-SPI registry ready")
        app = subprocess.Popen([binary, "--workbench", "--panel", "tools", "--size", "1010x870"])
        seen = set()

        def get_button(name):
            seen.clear()
            button = None
            for ref in desktop.GetChildren(dbus_interface=A11Y + ".Accessible"):
                cache = obj((ref[0], ROOT + "/cache"))
                try:
                    items = cache.GetItems(dbus_interface=A11Y + ".Cache")
                except dbus.DBusException:
                    continue
                for item in items:
                    label = str(item[6])
                    if label:
                        seen.add(label)
                    if button is None and label == name and A11Y + ".Action" in item[5]:
                        button = dbus.Interface(obj(item[0]), A11Y + ".Action")
            # Status text may occur after the button in the same snapshot.
            return button

        def click(name):
            try:
                button = wait_for("AT-SPI button " + name, lambda: get_button(name), app)
            except TimeoutError:
                print("Observed labels", sorted(seen)[:80])
                raise
            actions = button.GetActions()
            if not actions or not button.DoAction(0):
                raise RuntimeError(f"could not activate {name!r} via AT-SPI, actions {actions}")
            print("AT-SPI activated", name)

        click("Send test notification")
        wait_for("desktop notification", Path("notification").is_file, app)
        assert json.loads(Path("notification").read_text())[0] == "Silver Creek"
        click("Add tray menu")
        wait_for("status notifier registration", Path("tray").is_file, app)
        item = Path("tray").read_text()
        menu = dbus.Interface(bus.get_object(item, "/MenuBar"), "com.canonical.dbusmenu")
        _, layout = menu.GetLayout(0, -1, dbus.Array(["label"], signature="s"))
        ids = {str(child[1].get("label")): child[0] for child in layout[2]}
        wait_for("installed tray menu", lambda: get_button("Remove tray menu"), app)
        menu.Event(ids["Show Workbench"], "clicked", dbus.Int32(0), dbus.UInt32(0))
        print("Tray registered and responded to Show Workbench")
        # Teardown can release the menu's own bus connection before the
        # method reply. Verify both the bus name and the UI in either case.
        try:
            menu.Event(ids["Remove tray menu"], "clicked", dbus.Int32(0), dbus.UInt32(0))
        except dbus.DBusException as exc:
            if exc.get_dbus_name() != "org.freedesktop.DBus.Error.NoReply":
                raise
        wait_for("tray name released", lambda: not bus.name_has_owner(item), app)
        wait_for("tray command dispatched", lambda: get_button("Add tray menu"), app)
        print("Tray removal confirmed through the bus and UI")
        click("File")
        click("Export view as…")
        wait_for("file portal export", Path("export.bui.json").is_file, app)
        data = json.loads(Path("export.bui.json").read_text())
        assert data["schema"] == 1 and data["root"]["key"] == "log"
        print("AT-SPI, tray callback, notification and portal export passed")
        if os.environ.get("SCRAPS_UI_TEST_DIALOG") == "1":
            click("Show native dialog")

            def dialog_window():
                windows = subprocess.run(["xdotool", "search", "--onlyvisible", "--name",
                                          "^Silver Creek$"], stdout=subprocess.PIPE, text=True)
                return windows.stdout.strip().splitlines()

            window = wait_for("Zenity dialog", dialog_window, app)[0]
            print("Found the native Silver Creek dialog")
            subprocess.run(["xdotool", "windowfocus", window, "key", "Return"], check=True)
            wait_for("dialog dismissed", lambda: not dialog_window(), app)

            def callback():
                get_button("File")
                return any(label.startswith("Dialog closed") and label.endswith("Ok")
                           for label in seen)

            wait_for("message dialog callback", callback, app)
            print("Native message dialog returned a response")
        click("Detach Records")
        # "Dock Records" is the Tools panel button. Only the detached
        # window has the separate "Dock" button in its title bar.
        # Copy is disabled until a row is selected. It is named in the
        # accessible tree but has no Action interface in that state.
        wait_for("floating grid", lambda: get_button("Dock") and "Copy" in seen, app)
        click("Dock")
        wait_for("redocked grid",
                 lambda: get_button("Panels") and "Copy" in seen and "Dock" not in seen, app)
        print("AT-SPI detached and redocked Records")
    finally:
        for proc in (app, server):
            if proc and proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=15)


if __name__ == "__main__":
    if len(sys.argv) == 2 and not sys.argv[1].startswith("--"):
        sys.exit(launch(sys.argv[1]))
    if not os.environ.get(CONFIG) or os.environ[CONFIG] != str(Path.cwd()):
        sys.exit(__doc__)
    if sys.argv[1] == "--provider":
        provide()
    elif sys.argv[1] == "--session":
        session(sys.argv[2])
    else:
        sys.exit(__doc__)

