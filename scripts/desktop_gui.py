"""Native input smoke test, only on disposable GitHub-hosted desktops."""
import ctypes
import os
from pathlib import Path
import signal
import subprocess
import sys
import time

from bench import OUT

LINUX = sys.platform == "linux"
MAC = sys.platform == "darwin"


def wait(predicate, label, app, seconds=20):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise RuntimeError(f"Reader exited during {label}")
        result = predicate()
        if result:
            return result
        time.sleep(.1)
    raise TimeoutError(label)


def xdo(*args):
    return subprocess.check_output(["xdotool", *map(str, args)], text=True, timeout=5).strip()


class Desktop:
    def __init__(self, app, edition):
        self.app = app
        if LINUX:
            def linux_window():
                try:
                    matches = xdo("search", "--onlyvisible", "--name", "Panelight").splitlines()
                except subprocess.CalledProcessError as error:
                    if error.returncode != 1:
                        raise
                    return None
                return matches[-1] if matches else None

            self.window = wait(linux_window, "Linux window", app)
            xdo("windowfocus", self.window)
            geometry = dict(line.split("=") for line in
                            xdo("getwindowgeometry", "--shell", self.window).splitlines())
            self.rect = [int(geometry[k]) for k in ("X", "Y", "WIDTH", "HEIGHT")]
        elif MAC:
            import Quartz as q
            from AppKit import NSRunningApplication

            def activate():
                running = NSRunningApplication.runningApplicationWithProcessIdentifier_(app.pid)
                if running is None:
                    return None
                running.activateWithOptions_(2)
                return running

            wait(activate, "Mac application", app)

            def window_bounds():
                return next((w["kCGWindowBounds"] for w in q.CGWindowListCopyWindowInfo(1, 0)
                             if w["kCGWindowOwnerPID"] == app.pid and w["kCGWindowLayer"] == 0), None)
            bounds = wait(window_bounds, "Mac window", app)
            self.rect = [int(bounds[k]) for k in ("X", "Y", "Width", "Height")]
        else:
            import ctypes.wintypes as win
            user = ctypes.windll.user32
            def windows_window():
                window = user.FindWindowW(None, "Panelight " + edition)
                if not window or not user.IsWindowVisible(window):
                    return None
                owner = win.DWORD()
                user.GetWindowThreadProcessId(window, ctypes.byref(owner))
                return window if owner.value == app.pid else None

            self.window = wait(windows_window, "Windows window", app)
            # Windows cascades new windows. Fit within the work area so the
            # taskbar cannot cover the reader or contaminate captured pixels.
            area = win.RECT()
            if not user.SystemParametersInfoW(0x0030, 0, ctypes.byref(area), 0):
                raise ctypes.WinError()
            if not user.MoveWindow(self.window, area.left, area.top, min(1000, area.right - area.left),
                                   min(700, area.bottom - area.top), True):
                raise ctypes.WinError()
            user.SetForegroundWindow(self.window)
            time.sleep(.5)
            bounds, origin = win.RECT(), win.POINT()
            user.GetClientRect(self.window, ctypes.byref(bounds))
            user.ClientToScreen(self.window, ctypes.byref(origin))
            self.rect = [origin.x, origin.y, bounds.right, bounds.bottom]
        if not LINUX:
            import pyautogui
            self.input = pyautogui
            if MAC and not self.focused():
                x, y, w, _ = self.rect
                self.input.click(x + w // 2, y + 12)

    def focused(self):
        if LINUX:
            return xdo("getwindowfocus") == self.window
        if MAC:
            from AppKit import NSWorkspace
            running = NSWorkspace.sharedWorkspace().frontmostApplication()
            return running is not None and running.processIdentifier() == self.app.pid
        return ctypes.windll.user32.GetForegroundWindow() == self.window

    def activate(self):
        if MAC:
            from AppKit import NSRunningApplication
            running = NSRunningApplication.runningApplicationWithProcessIdentifier_(self.app.pid)
            if running is not None:
                running.activateWithOptions_(2)

    def key(self, key):
        if MAC and key != "escape":
            self.activate()
            x, y, w, _ = self.rect
            self.input.click(x + w // 2, y + 12)
            time.sleep(.25)
        elif not MAC and key != "escape":
            wait(self.focused, "focus", self.app, 4)
        if LINUX:
            keys = {"right": "Right", "left": "Left", "enter": "Return",
                    "escape": "Escape", "=": "equal",
                    "pagedown": "Page_Down", "pageup": "Page_Up"}
            xdo("key", keys.get(key, key))
        else:
            self.input.hotkey(*key.replace("ctrl", "command" if MAC else "ctrl").split("+"))
        time.sleep(.25)

    def scroll(self, steps, sidebar=False):
        if MAC:
            self.activate()
            x, y, w, _ = self.rect
            self.input.click(x + w // 2, y + 12)
            time.sleep(.25)
        else:
            wait(self.focused, "wheel focus", self.app)
        x, y, w, h = self.rect
        point = (x + (65 if sidebar else w // 2), y + h // 2)
        if LINUX:
            xdo("mousemove", *point)
            time.sleep(.2)
            xdo("click", 4 if steps > 0 else 5)
        else:
            self.input.moveTo(*point)
            time.sleep(.2)
            if MAC:
                self.input.scroll(steps)
            else:
                ctypes.windll.user32.mouse_event(0x800, 0, 0, 120 * steps, 0)
        time.sleep(.4)

    def capture(self):
        from PIL import ImageGrab
        x, y, w, h = self.rect
        return ImageGrab.grab((x + w//3, y + h//4, x + 3*w//4, y + 2*h//3)).convert("RGB")


def available():
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise RuntimeError("Native input requires a disposable hosted runner")
    if MAC:
        import Quartz as q
        services = ctypes.CDLL("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices")
        services.AXIsProcessTrusted.restype = ctypes.c_bool
        if not services.AXIsProcessTrusted() or not q.CGPreflightScreenCaptureAccess():
            return "macOS Accessibility or Screen Recording unavailable"
    if os.name == "nt":
        user = ctypes.windll.user32
        user.SetProcessDPIAware()
        desktop = user.OpenInputDesktop(0, False, 0x100)
        if not desktop:
            return "Windows session has no interactive input desktop"
        user.CloseDesktop(desktop)
    return None


def changed(a, b):
    from PIL import ImageChops, ImageStat
    # Compare the artwork, allowing minor pixel alignment changes on restart.
    a, b = (image.resize((48, 48)) for image in (a, b))
    return max(ImageStat.Stat(ImageChops.difference(a, b)).mean) > 5


def stop(app):
    if os.name == "nt":
        if app.poll() is None:
            subprocess.run(["taskkill", "/PID", str(app.pid), "/T", "/F"], timeout=10, check=False)
    else:
        try:
            os.killpg(app.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
    app.wait(timeout=10)


def exercise(exe, sample, profile, edition):
    reason = available()
    if reason:
        return "SKIP " + reason
    profile.mkdir()
    env = dict(os.environ, XDG_STATE_HOME=str(profile), XDG_CONFIG_HOME=str(profile / "config"))
    if os.name == "nt":
        env.update(GALLIUM_DRIVER="llvmpipe", LIBGL_ALWAYS_SOFTWARE="1")
    position = profile / "panelight/positions"
    skips = []
    for phase in ("initial", "restart", "rtl"):
        if phase == "rtl":
            fields = saved.read_text().split()
            fields[0:4] = ["0", "0", "true", "true"]
            saved.write_text(" ".join(fields) + "\n")
        app = subprocess.Popen([exe, sample], cwd=profile, env=env, start_new_session=os.name != "nt")
        desktop = None
        try:
            saved = wait(lambda: next(position.glob("?" * 16), None), "position", app, 60)
            # A saved file can predate launch. Wait for a visible window and a painted crop too.
            desktop = Desktop(app, edition)

            def at(page, panel, seconds=20):
                expected = [str(page), str(panel), "true", str(phase == "rtl").lower()]
                wait(lambda: saved.read_text().split()[:4] == expected, str(expected), app, seconds)
                print(phase, expected, flush=True)

            def advance(page, panel, key):
                for attempt in range(3):
                    desktop.key(key)
                    try:
                        at(page, panel, seconds=3)
                        return
                    except TimeoutError:
                        if attempt == 2:
                            raise
                raise AssertionError("unreachable")

            def painted():
                shot = desktop.capture()
                return shot if max(hi - lo for lo, hi in shot.getextrema()) > 80 else None

            frame = wait(painted, "sample pixels", app, 45)
            if phase == "restart":
                at(2, 0)
                wait(lambda: not changed(page_three, desktop.capture()), "restored crop", app)
                advance(3, 0, "pagedown")
                continue
            at(0, 0)
            if phase == "rtl":
                desktop.key("left")
                at(0, 1)
                desktop.key("right")
                at(0, 0)
                continue
            desktop.key("right")
            at(0, 1)
            wait(lambda: changed(frame, desktop.capture()), "panel change", app)
            desktop.key("left")
            at(0, 0)
            desktop.scroll(-1)
            at(0, 1)
            desktop.scroll(1)
            at(0, 0)
            if MAC:
                import Quartz as q
                event = q.CGEventCreateScrollWheelEvent(None, q.kCGScrollEventUnitPixel, 1, -18)
                q.CGEventPost(q.kCGHIDEventTap, event)
                at(0, 1)
                desktop.key("left")
                at(0, 0)
            elif os.name == "nt":
                for _ in range(4):
                    ctypes.windll.user32.mouse_event(0x800, 0, 0, -30, 0)
                    time.sleep(.1)
                at(0, 1)
                desktop.key("left")
                at(0, 0)
            else:
                skips.append("X11 precise pixel input")
            desktop.scroll(-1, sidebar=True)
            at(0, 0)
            desktop.key("=")
            wait(lambda: changed(frame, desktop.capture()), "zoom", app)
            at(0, 0)
            desktop.key("0")
            desktop.key("ctrl+g")
            desktop.key("3")
            desktop.key("enter")
            at(2, 0)
            desktop.key("ctrl+o")
            time.sleep(1.5)
            if desktop.focused() and not MAC:
                skips.append("native file chooser unavailable")
            else:
                desktop.key("escape")
                if LINUX:
                    # Bare Xvfb has no window manager to transfer focus back.
                    xdo("windowfocus", desktop.window)
                elif MAC:
                    desktop.activate()
                    x, y, w, _ = desktop.rect
                    desktop.input.click(x + w // 2, y + 12)
                    time.sleep(.25)
                else:
                    wait(desktop.focused, "dialog return", app)
            advance(3, 0, "pagedown")
            time.sleep(.5)
            page_four = wait(painted, "page four pixels", app)
            desktop.key("pageup")
            at(2, 0)

            def settled_crop():
                shot = painted()
                if shot is None or not changed(page_four, shot):
                    return None
                time.sleep(.25)
                return shot if not changed(shot, desktop.capture()) else None

            page_three = wait(settled_crop, "stable page three crop", app)
        except Exception:
            if desktop and desktop.focused():
                OUT.mkdir(parents=True, exist_ok=True)
                desktop.capture().save(OUT / "sample-failure.png")
                if phase == "restart":
                    page_three.save(OUT / "sample-expected.png")
            raise
        finally:
            stop(app)
    return "PASS navigation, wheel, sidebar, zoom, jump, restart and RTL. " + (
        "SKIP " + ", ".join(skips) if skips else "Dialog cancelled.")
