#!/usr/bin/env python3
"""espmouse S0 spike - measurement script for Windows (SPEC.md section 16, S0).

Talks to the spike firmware over its CDC port (text commands, one reply per line)
and measures what Windows actually does with the HID reports.

    python s0.py ports        list ports and monitors
    python s0.py map          [2,3]  abs mapping: primary monitor or virtual desktop
    python s0.py buttons      [4]    exactly one down/up per click, no teleport, wheel
    python s0.py uac          [5]    desktop switch event during a held button
    python s0.py throughput   [6,7]  reports/s and one completion callback per report
    python s0.py suspend      [7]    PC sleep with a held button, DTR, re-enumeration
    python s0.py keys         [8]    keyboard keydown/keyup, LED report after enumeration
    python s0.py rel          [9]    relative P controller on 20 targets
    python s0.py selftest            offline checks of the math in this file

Every test writes JSON to spike/results/. Needs: pip install pyserial.
"""
import argparse
import collections
import ctypes
import ctypes.wintypes as wt
import json
import math
import random
import statistics
import sys
import threading
import time
from pathlib import Path

VID, PID = 0x303A, 0x4E53
HID_MAX = 32767
RESULTS = Path(__file__).resolve().parent / "results"

if sys.platform == "win32":
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    shcore = ctypes.WinDLL("shcore")
    shell32 = ctypes.WinDLL("shell32", use_last_error=True)
    ctypes.WinDLL("winmm").timeBeginPeriod(1)  # 1 ms sleep/timer resolution (default ~15.6 ms skews every timing)
    try:  # physical pixels for GetCursorPos and monitor rects
        DPI_MODE = "per_monitor_v2" if user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4)) else "unchanged"
    except AttributeError:  # Windows 10 before 1703
        DPI_MODE = "per_monitor_v1" if shcore.SetProcessDpiAwareness(2) == 0 else "unchanged"


# ----------------------------------------------------------------- pure helpers (selftest)

def parse_kv(line):
    """'ok a=1 b=0x02 c=x' -> {'a': 1, 'b': 2, 'c': 'x'}"""
    out = {}
    for tok in line.split()[1:]:
        if "=" in tok:
            k, v = tok.split("=", 1)
            try:
                out[k] = int(v, 0)
            except ValueError:
                out[k] = v
    return out


def fit_axis(pairs):
    """[(hid, px)] -> (a, b, max_residual_px) for px = a*hid + b."""
    hid = [h for h, _ in pairs]
    px = [p for _, p in pairs]
    a, b = statistics.linear_regression(hid, px)
    return a, b, max(abs(p - (a * h + b)) for h, p in pairs)


def px_to_hid(px, a, b):
    return max(0, min(HID_MAX, round((px - b) / a)))


def chunks(total, limit=127):
    """Split a relative move into reports of at most +-limit counts."""
    out = []
    while total:
        step = max(-limit, min(limit, total))
        out.append(step)
        total -= step
    return out


def classify(reach, primary, virtual, tol=2):
    def same(r1, r2):
        return all(abs(x - y) <= tol for x, y in zip(r1, r2))
    if same(reach, virtual):
        return "virtual_desktop"
    if same(reach, primary):
        return "primary_monitor"
    return "other"


def selftest():
    assert parse_kv("ok a=1 b=0x02 c=A") == {"a": 1, "b": 2, "c": "A"}
    a, b, res = fit_axis([(0, 10), (16384, 1930), (32767, 3849.9)])
    assert abs(a - 3840 / 32767) < 1e-3 and abs(b - 10) < 0.5 and res < 0.5, (a, b, res)
    assert px_to_hid(10, a, b) == 0 and px_to_hid(99999, a, b) == HID_MAX
    assert px_to_hid(1930, a, b) in range(16380, 16390)
    assert chunks(300) == [127, 127, 46] and chunks(-130) == [-127, -3] and chunks(0) == []
    prim, virt = [0, 0, 1919, 1079], [-1920, 0, 1919, 1079]
    assert classify([0, 0, 1919, 1079], prim, virt) == "primary_monitor"
    assert classify([-1920, 0, 1918, 1080], prim, virt) == "virtual_desktop"
    assert classify([5, 5, 100, 100], prim, virt) == "other"
    print("selftest ok")


# ----------------------------------------------------------------- Windows helpers

class RECT(ctypes.Structure):
    _fields_ = [("left", wt.LONG), ("top", wt.LONG), ("right", wt.LONG), ("bottom", wt.LONG)]


class MONITORINFOEXW(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("rcMonitor", RECT), ("rcWork", RECT),
                ("dwFlags", wt.DWORD), ("szDevice", wt.WCHAR * 32)]


def cursor():
    p = wt.POINT()
    user32.GetCursorPos(ctypes.byref(p))
    return p.x, p.y


def lbutton_down():
    return bool(user32.GetAsyncKeyState(0x01) & 0x8000)


def input_desktop_name():
    """Name of the input desktop, or None when it cannot be opened (secure desktop: UAC, lock screen)."""
    h = user32.OpenInputDesktop(0, False, 0x0001)  # DESKTOP_READOBJECTS
    if not h:
        return None
    try:
        buf = ctypes.create_unicode_buffer(64)
        need = wt.DWORD()
        user32.GetUserObjectInformationW(h, 2, buf, ctypes.sizeof(buf), ctypes.byref(need))  # UOI_NAME
        return buf.value
    finally:
        user32.CloseDesktop(h)


def wait_default_desktop(timeout=10.0):
    """GetAsyncKeyState reads 0 while another desktop is active, so state checks wait for 'Default'."""
    t0 = time.time()
    while time.time() - t0 < timeout:
        if input_desktop_name() == "Default":
            return True
        time.sleep(0.1)
    return False


def monitors():
    out = []
    proto = ctypes.WINFUNCTYPE(wt.BOOL, wt.HMONITOR, wt.HDC, ctypes.POINTER(RECT), wt.LPARAM)

    def cb(hmon, hdc, lprc, lparam):
        mi = MONITORINFOEXW()
        mi.cbSize = ctypes.sizeof(mi)
        user32.GetMonitorInfoW(hmon, ctypes.byref(mi))
        dx, dy = wt.UINT(), wt.UINT()
        shcore.GetDpiForMonitor(hmon, 0, ctypes.byref(dx), ctypes.byref(dy))
        r = mi.rcMonitor
        # rect as inclusive pixel coordinates, like GetCursorPos can return them
        out.append({"device": mi.szDevice, "rect": [r.left, r.top, r.right - 1, r.bottom - 1],
                    "primary": bool(mi.dwFlags & 1), "dpi": dx.value})
        return True

    proc = proto(cb)
    user32.EnumDisplayMonitors(None, None, proc, 0)
    return out


def virtual_rect():
    x, y = user32.GetSystemMetrics(76), user32.GetSystemMetrics(77)
    return [x, y, x + user32.GetSystemMetrics(78) - 1, y + user32.GetSystemMetrics(79) - 1]


def wait_at(x, y, timeout=0.1, tol=1):
    """Wait until the cursor is within tol px of (x, y). -> bool."""
    t0 = time.perf_counter()
    while time.perf_counter() - t0 < timeout:
        cx, cy = cursor()
        if abs(cx - x) <= tol and abs(cy - y) <= tol:
            return True
        time.sleep(0.001)
    return False


def wait_cursor(prev, timeout=0.06):
    """Wait until the cursor leaves `prev` (or timeout), then until it stops. -> (pos, ms)."""
    t0 = time.perf_counter()
    cur = cursor()
    while cur == prev and time.perf_counter() - t0 < timeout:
        time.sleep(0.001)
        cur = cursor()
    moved_ms = (time.perf_counter() - t0) * 1000
    for _ in range(20):
        time.sleep(0.003)
        nxt = cursor()
        if nxt == cur:
            break
        cur = nxt
    return cur, moved_ms


LRESULT = ctypes.c_ssize_t
HOOKPROC = ctypes.WINFUNCTYPE(LRESULT, ctypes.c_int, wt.WPARAM, wt.LPARAM)
WINEVENTPROC = ctypes.WINFUNCTYPE(None, wt.HANDLE, wt.DWORD, wt.HWND, wt.LONG, wt.LONG, wt.DWORD, wt.DWORD)


class MSLLHOOKSTRUCT(ctypes.Structure):
    _fields_ = [("pt", wt.POINT), ("mouseData", wt.DWORD), ("flags", wt.DWORD),
                ("time", wt.DWORD), ("dwExtraInfo", ctypes.c_size_t)]


class KBDLLHOOKSTRUCT(ctypes.Structure):
    _fields_ = [("vkCode", wt.DWORD), ("scanCode", wt.DWORD), ("flags", wt.DWORD),
                ("time", wt.DWORD), ("dwExtraInfo", ctypes.c_size_t)]


MOUSE_MSGS = {0x201: "L_down", 0x202: "L_up", 0x204: "R_down", 0x205: "R_up", 0x207: "M_down",
              0x208: "M_up", 0x20A: "wheel", 0x20B: "X_down", 0x20C: "X_up", 0x20E: "hwheel"}

if sys.platform == "win32":
    user32.CallNextHookEx.argtypes = [wt.HANDLE, ctypes.c_int, wt.WPARAM, wt.LPARAM]
    user32.CallNextHookEx.restype = LRESULT
    user32.SetWindowsHookExW.argtypes = [ctypes.c_int, HOOKPROC, wt.HINSTANCE, wt.DWORD]
    user32.SetWindowsHookExW.restype = wt.HANDLE
    user32.SetWinEventHook.argtypes = [wt.DWORD, wt.DWORD, wt.HANDLE, WINEVENTPROC, wt.DWORD, wt.DWORD, wt.DWORD]
    user32.SetWinEventHook.restype = wt.HANDLE
    user32.UnhookWindowsHookEx.argtypes = [wt.HANDLE]
    user32.UnhookWinEvent.argtypes = [wt.HANDLE]
    user32.GetMonitorInfoW.argtypes = [wt.HMONITOR, ctypes.c_void_p]
    shcore.GetDpiForMonitor.argtypes = [wt.HMONITOR, ctypes.c_int, ctypes.POINTER(wt.UINT), ctypes.POINTER(wt.UINT)]
    user32.OpenInputDesktop.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
    user32.OpenInputDesktop.restype = wt.HANDLE
    user32.GetUserObjectInformationW.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD,
                                                 ctypes.POINTER(wt.DWORD)]
    user32.CloseDesktop.argtypes = [wt.HANDLE]
    shell32.ShellExecuteW.argtypes = [wt.HWND, wt.LPCWSTR, wt.LPCWSTR, wt.LPCWSTR, wt.LPCWSTR, ctypes.c_int]
    shell32.ShellExecuteW.restype = wt.HINSTANCE
    kernel32.GetModuleHandleW.restype = wt.HMODULE


class HookThread:
    """Low-level mouse/keyboard hooks + desktop switch WinEvent, counted in one message loop thread."""

    def __init__(self, on_desktop_switch=None):
        self.counts = collections.Counter()
        self.lock = threading.Lock()
        self.on_desktop_switch = on_desktop_switch
        self.switch_times = []
        self.ready = threading.Event()
        self.thread = threading.Thread(target=self._run, daemon=True)

    def __enter__(self):
        self.thread.start()
        if not self.ready.wait(3):
            raise RuntimeError("hook thread did not start")
        return self

    def __exit__(self, *exc):
        user32.PostThreadMessageW(self.tid, 0x0012, 0, 0)  # WM_QUIT
        self.thread.join(2)

    def snapshot(self):
        with self.lock:
            return dict(self.counts)

    def _bump(self, key):
        with self.lock:
            self.counts[key] += 1

    def _run(self):
        self.tid = kernel32.GetCurrentThreadId()

        def mouse(code, wparam, lparam):
            if code == 0 and wparam in MOUSE_MSGS:
                info = ctypes.cast(lparam, ctypes.POINTER(MSLLHOOKSTRUCT)).contents
                self._bump(MOUSE_MSGS[wparam] + ("_injected" if info.flags & 1 else ""))
            return user32.CallNextHookEx(None, code, wparam, lparam)

        def keyboard(code, wparam, lparam):
            if code == 0:
                info = ctypes.cast(lparam, ctypes.POINTER(KBDLLHOOKSTRUCT)).contents
                kind = "down" if wparam in (0x100, 0x104) else "up"
                self._bump(f"vk{info.vkCode:02x}_{kind}" + ("_injected" if info.flags & 0x10 else ""))
            return user32.CallNextHookEx(None, code, wparam, lparam)

        def winevent(hook, event, hwnd, obj, child, thread, ms):
            self.switch_times.append(time.perf_counter())
            if self.on_desktop_switch:
                self.on_desktop_switch()

        self._procs = (HOOKPROC(mouse), HOOKPROC(keyboard), WINEVENTPROC(winevent))
        hmod = kernel32.GetModuleHandleW(None)
        hooks = [user32.SetWindowsHookExW(14, self._procs[0], hmod, 0),
                 user32.SetWindowsHookExW(13, self._procs[1], hmod, 0)]
        ev = user32.SetWinEventHook(0x0020, 0x0020, None, self._procs[2], 0, 0, 0)  # EVENT_SYSTEM_DESKTOPSWITCH
        self.ready.set()
        msg = wt.MSG()
        while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
            pass
        for h in hooks:
            user32.UnhookWindowsHookEx(h)
        user32.UnhookWinEvent(ev)


# ----------------------------------------------------------------- device

OPEN_DEVICES = []  # main() sends "n" (release all) to these on any exit, also Ctrl+C


class Device:
    def __init__(self, port=None):
        import serial  # noqa: F401  (pyserial)
        self.port = port or self.find()
        self.lock = threading.Lock()
        self.open()
        OPEN_DEVICES.append(self)

    @staticmethod
    def find():
        from serial.tools import list_ports
        for p in list_ports.comports():
            if p.vid == VID and p.pid == PID:
                return p.device
        raise SystemExit(f"espmouse spike not found (VID {VID:04X} PID {PID:04X}). Run: python s0.py ports")

    def open(self):
        import serial
        self.ser = serial.Serial(self.port, 115200, timeout=1)
        self.ser.dtr = True
        time.sleep(0.05)
        self.ser.reset_input_buffer()

    def close(self):
        try:
            self.ser.close()
        except Exception:
            pass

    def reconnect(self, timeout=15):
        self.close()
        t0 = time.time()
        while time.time() - t0 < timeout:
            time.sleep(0.3)
            try:
                self.port = self.find()
                self.open()
                self.cmd("s")
                return time.time() - t0
            except (SystemExit, Exception):
                self.close()
        raise RuntimeError("device did not come back")

    def cmd(self, line, timeout=1.0):
        with self.lock:
            self.ser.reset_input_buffer()  # drop a late reply of an earlier, timed-out command
            self.ser.timeout = timeout
            self.ser.write((line + "\n").encode())
            resp = self.ser.readline().decode(errors="replace").strip()
        if not resp.startswith("ok"):
            raise RuntimeError(f"{line!r} -> {resp!r}")
        return parse_kv(resp)


def save(name, data):
    RESULTS.mkdir(exist_ok=True)
    path = RESULTS / f"{name}-{time.strftime('%Y%m%d-%H%M%S')}.json"
    path.write_text(json.dumps(data, indent=2))
    print(f"\nzapisano: {path}")
    return path


def latest(name):
    files = sorted(RESULTS.glob(f"{name}-*.json"))
    if not files:
        raise SystemExit(f"brak wyniku '{name}' - uruchom najpierw: python s0.py {name}")
    return json.loads(files[-1].read_text())


def verdict(ok):
    return "ZALICZONE" if ok else "NIEZALICZONE"


class Mapping:
    def __init__(self, m):
        self.ax, self.bx = m["fit"]["x"]["a"], m["fit"]["x"]["b"]
        self.ay, self.by = m["fit"]["y"]["a"], m["fit"]["y"]["b"]
        self.reach = m["reachable_rect"]

    def hid(self, x, y):
        return px_to_hid(x, self.ax, self.bx), px_to_hid(y, self.ay, self.by)

    def inside(self, x, y):
        return self.reach[0] <= x <= self.reach[2] and self.reach[1] <= y <= self.reach[3]


def current_mapping():
    """Latest map result, refused when the monitor layout changed since it was measured."""
    saved = latest("map")
    if not saved.get("accepted"):
        raise SystemExit("ostatni 'map' nie przyjął wariantu abs - zbuduj wariant B i powtórz map")
    now = {"monitors": monitors(), "virtual_rect": virtual_rect()}
    if now["monitors"] != saved["monitors"] or now["virtual_rect"] != saved["virtual_rect"]:
        raise SystemExit("układ monitorów zmienił się od ostatniego 'map' - uruchom ponownie: python s0.py map")
    return Mapping(saved)


def desktop_target(dev):
    """Ask the user to put the cursor on an empty desktop spot; return it in HID units."""
    m = current_mapping()
    input("Zminimalizuj okna (Win+D), ustaw kursor na pustym miejscu pulpitu w zasięgu abs i naciśnij Enter...")
    x, y = cursor()
    if not m.inside(x, y):
        raise SystemExit(f"kursor {x},{y} poza zasięgiem abs {m.reach}")
    return m, (x, y), m.hid(x, y)


def goto(dev, hid, target):
    """Abs move and check that the cursor really is on the target before anything is pressed."""
    dev.cmd("a {} {}".format(*hid))
    return wait_at(*target, timeout=0.15)


# ----------------------------------------------------------------- tests

def t_ports(args):
    from serial.tools import list_ports
    for p in list_ports.comports():
        mark = "  <- espmouse" if (p.vid, p.pid) == (VID, PID) else ""
        vidpid = f"{p.vid:04X}:{p.pid:04X}" if p.vid is not None else "----:----"
        print(f"{p.device:8} {vidpid} {p.description}{mark}")
    print("\nmonitory:")
    for m in monitors():
        print(f"  {m['device']:16} rect={m['rect']} dpi={m['dpi']}{' (główny)' if m['primary'] else ''}")
    print(f"pulpit wirtualny: {virtual_rect()}")


def t_status(args):
    print(Device(args.port).cmd("s"))


def t_map(args):
    dev = Device(args.port)
    dev.cmd("n")
    start = cursor()
    grid = [0, 3277, 16384, 29490, HID_MAX]
    points, latencies = [], []
    prev = cursor()
    for hy in grid:
        for hx in grid:
            # Windows ignores an absolute report of exactly (0,0) (measured in S0); (1,0) lands on pixel 0 too
            dev.cmd(f"a {hx or (1 if hy == 0 else 0)} {hy}")
            pos, ms = wait_cursor(prev)
            time.sleep(0.03)  # a report applied later than wait_cursor's window shows up here
            late = cursor() != pos
            if late:
                pos = wait_cursor(pos, 0.2)[0]
            points.append({"hid": [hx, hy], "px": list(pos), "late": late})
            if pos != prev:
                latencies.append(round(ms, 1))
            prev = pos
    xs = [p["px"][0] for p in points]
    ys = [p["px"][1] for p in points]
    if max(xs) - min(xs) < 10 and max(ys) - min(ys) < 10:
        print("Kursor się nie rusza: Windows nie przyjął kolekcji abs (pomiar 3). Zbuduj wariant B: .\\build.ps1 -Variant B -Port COMx -Flash")
        save("map", {"accepted": False, "points": points, "status": dev.cmd("s")})
        sys.exit(2)
    ax, bx, rx = fit_axis([(p["hid"][0], p["px"][0]) for p in points])
    ay, by, ry = fit_axis([(p["hid"][1], p["px"][1]) for p in points])
    reach = [round(bx), round(by), round(ax * HID_MAX + bx), round(ay * HID_MAX + by)]
    mons = monitors()
    primary = next(m["rect"] for m in mons if m["primary"])
    kind = classify(reach, primary, virtual_rect())
    # restore the user's cursor position if it is reachable
    m = Mapping({"fit": {"x": {"a": ax, "b": bx}, "y": {"a": ay, "b": by}}, "reachable_rect": reach})
    if m.inside(*start):
        dev.cmd("a {} {}".format(*m.hid(*start)))
    data = {"accepted": True, "points": points, "fit": {"x": {"a": ax, "b": bx, "max_residual_px": rx},
            "y": {"a": ay, "b": by, "max_residual_px": ry}}, "reachable_rect": reach, "mapping": kind,
            "monitors": mons, "virtual_rect": virtual_rect(), "latency_ms": latencies, "status": dev.cmd("s")}
    late_n = sum(p["late"] for p in points)
    if late_n:
        print(f"UWAGA: {late_n} punktów ustaliło się później niż 60 ms - powtórz 'map' przy mniejszym obciążeniu PC")
    data["late_points"] = late_n
    data["dpi_mode"] = DPI_MODE
    print(f"wariant {data['status'].get('variant')} przyjęty jako mysz absolutna: TAK")
    print(f"zasięg abs: {reach}  ->  {kind}")
    print(f"dopasowanie: x px = {ax:.5f}*hid + {bx:.2f} (residuum {rx:.2f} px), y px = {ay:.5f}*hid + {by:.2f} (residuum {ry:.2f} px)")
    if latencies:
        print(f"opóźnienie raport -> ruch kursora: mediana {statistics.median(latencies):.1f} ms, max {max(latencies):.1f} ms")
    save("map", data)


def t_buttons(args):
    dev = Device(args.port)
    m, (x, y), (hx, hy) = desktop_target(dev)
    results = []

    # move to the right unless the chosen spot is close to the right edge
    d = 1 if x + 400 < min(m.reach[2], virtual_rect()[2]) else -1

    def step(name, cmds, expect, checks=()):
        if not goto(dev, (hx, hy), (x, y)):
            results.append({"test": name, "ok": False, "cursor": cursor(),
                            "error": "kursor nie dotarł do wskazanego miejsca - nic nie kliknięto"})
            print(f"  {verdict(False):13} {name}: kursor nie dotarł do celu, pominięto")
            return
        marks = []
        with HookThread() as hook:
            time.sleep(0.05)
            for c in cmds:
                if c == "MARK":
                    marks.append(wait_cursor(cursor(), 0.02)[0])
                    continue
                dev.cmd(c)
                time.sleep(0.03)
            time.sleep(0.15)
            counts = hook.snapshot()
        after = wait_cursor(cursor(), 0.02)[0]
        ok = all(counts.get(k, 0) == v for k, v in expect.items())
        ok = ok and not any(k.endswith("_injected") for k in counts)
        extra = {"marks": marks, "after": after}

        def dist(p, q):
            return max(abs(p[0] - q[0]), abs(p[1] - q[1]))
        if "no_teleport" in checks:  # releasing the button must not move the cursor
            extra["release_jump_px"] = dist(after, marks[-1])
            ok = ok and extra["release_jump_px"] <= 1
        if "moved" in checks:  # the drag really moved the cursor
            extra["moved_px"] = dist(after, (x, y))
            ok = ok and extra["moved_px"] >= 20
        if "rel_from_abs" in checks:  # first rel report after abs moves relative to the abs position
            sx, sy = marks[1][0] - marks[0][0], marks[1][1] - marks[0][1]
            extra["rel_step_px"] = [sx, sy]  # commanded: 30*d, 20 counts; gain stays below 4 px/count
            ok = ok and sx * d > 0 and sy > 0 and abs(sx) <= 120 and sy <= 80
        results.append({"test": name, "ok": ok, "expect": expect, "counts": counts, **extra})
        print(f"  {verdict(ok):13} {name}: {counts} " + str({k: v for k, v in extra.items() if k.endswith("_px")}))

    print("Pomiar 4 (przyciski, drag, teleport, scroll):")
    step("klik L", ["b 1", "b 0"], {"L_down": 1, "L_up": 1})
    step("double L", ["b 1", "b 0", "b 1", "b 0"], {"L_down": 2, "L_up": 2})
    step("drag rel", ["b 1", f"r {40 * d} 0", f"r {40 * d} 0", f"r {40 * d} 0", "MARK", "b 0"],
         {"L_down": 1, "L_up": 1}, ("no_teleport", "moved"))
    step("drag abs", ["b 1"] + [f"a {hx + 150 * i * d} {hy}" for i in range(1, 6)] + ["MARK", "b 0"],
         {"L_down": 1, "L_up": 1}, ("no_teleport", "moved"))
    step("drag abs->rel", ["b 1", f"a {hx + 300 * d} {hy}", "MARK", f"r {30 * d} 20", "MARK", "b 0"],
         {"L_down": 1, "L_up": 1}, ("rel_from_abs", "no_teleport", "moved"))
    step("klik R + Esc", ["b 2", "b 0", "k 0 0x29", "k 0 0"], {"R_down": 1, "R_up": 1})
    step("klik M", ["b 4", "b 0"], {"M_down": 1, "M_up": 1})
    step("back + forward", ["b 8", "b 0", "b 16", "b 0"], {"X_down": 2, "X_up": 2})
    step("scroll V", ["w 1 0", "w -1 0"], {"wheel": 2})
    step("scroll H", ["w 0 1", "w 0 -1"], {"hwheel": 2})
    dev.cmd("n")
    dev.cmd(f"a {hx} {hy}")
    ok = all(r["ok"] for r in results)
    print(f"\nPomiar 4: {verdict(ok)}")
    save("buttons", {"target_px": [x, y], "results": results, "ok": ok, "status": dev.cmd("s")})


def t_keys(args):
    dev = Device(args.port)
    print("Pomiar 8 (klawiatura). Klawisz testowy: F24 (bez skutków ubocznych).")
    with HookThread() as hook:
        time.sleep(0.05)
        dev.cmd("k 0 0x73")  # HID usage F24
        time.sleep(0.03)
        dev.cmd("k 0 0")
        time.sleep(0.15)
        counts = hook.snapshot()
    ok_keys = counts.get("vk87_down", 0) == 1 and counts.get("vk87_up", 0) == 1 and len(counts) == 2
    print(f"  {verdict(ok_keys):13} F24 down/up: {counts}")

    s0 = dev.cmd("s")
    input("Wciśnij DWA RAZY Caps Lock na fizycznej klawiaturze i naciśnij Enter...")
    s1 = dev.cmd("s")
    led_delta = s1["led_reports"] - s0["led_reports"]
    ok_led = led_delta >= 2
    print(f"  {verdict(ok_led):13} raporty LED po Caps Lock: +{led_delta} (leds=0x{s1['leds']:02x})")

    print("  re-enumeracja urządzenia (x 500)...")
    before_x = dev.cmd("s")["led_reports"]  # firmware counter survives re-enumeration (no reset)
    dev.cmd("x 500")
    back_s = dev.reconnect()
    time.sleep(1.0)
    s2 = dev.cmd("s")
    enum_leds = s2["led_reports"] - before_x
    initial_led = enum_leds >= 1
    print(f"  raport LED zaraz po enumeracji: {'TAK' if initial_led else 'NIE'} "
          f"(+{enum_leds} raportów, powrót portu po {back_s:.1f} s)")
    print("  -> " + ("caps_state_unknown praktycznie nie wystąpi" if initial_led
                     else "SPEC 5.2: bez raportu LED esp_type zwraca caps_state_unknown"))
    print(f"\nPomiar 8: {verdict(ok_keys)} (warunek bramki: dokładnie jedno keydown i keyup)")
    save("keys", {"counts": counts, "ok_keys": ok_keys, "led_reports_delta": led_delta, "ok_led": ok_led,
                  "led_after_enumeration": initial_led, "status": s2})


def t_throughput(args):
    dev = Device(args.port)
    r = dev.cmd(f"p {args.count}", timeout=args.count / 200 + 2)
    per_s = r["sent"] / (r["us"] / 1e6)
    ok_cb = r["completed"] == r["sent"]
    print(f"Pomiar 6: {r['sent']}/{r['count']} raportów w {r['us'] / 1000:.0f} ms = {per_s:.0f} raportów/s")
    print(f"Pomiar 7 (część): callback ukończenia {r['completed']}/{r['sent']} -> {verdict(ok_cb)}")
    if not ok_cb:
        print("  SPEC 16: OK akcji zmienia znaczenie na 'raport przyjęty przez TinyUSB'.")
    save("throughput", {"result": r, "reports_per_s": per_s, "ok_completion_per_report": ok_cb, "status": dev.cmd("s")})


def t_uac(args):
    dev = Device(args.port)
    m, (x, y), (hx, hy) = desktop_target(dev)
    rounds = []
    state = {"sent": None, "returned": 0.0}

    def on_switch():
        # act only on the switch TO the secure desktop (the input desktop then cannot be opened / is not Default)
        if state["sent"] is None and input_desktop_name() != "Default":
            try:
                dev.cmd("b 0")
                state["sent"] = time.perf_counter()
            except Exception as e:
                state["sent"] = e

    print(f"Pomiar 5: {args.rounds} rund. W każdej pojawi się prompt UAC - kliknij 'Nie'.")
    with HookThread(on_desktop_switch=on_switch) as hook:
        for i in range(args.rounds):
            if not goto(dev, (hx, hy), (x, y)):
                print("  kursor nie dotarł do wskazanego miejsca - przerywam test")
                break
            dev.cmd("b 1")
            time.sleep(0.1)
            if not lbutton_down():
                dev.cmd("n")
                rounds.append({"round": i + 1, "held_before": False, "valid": False})
                print(f"  runda {i + 1}: Windows nie zarejestrował wciśnięcia - runda nieważna")
                continue
            state["sent"] = None
            state["returned"] = 0.0
            n_switch = len(hook.switch_times)
            t_launch = time.perf_counter()
            def runas():
                shell32.ShellExecuteW(None, "runas", "cmd.exe", "/c exit", None, 0)
                state["returned"] = time.perf_counter()
            th = threading.Thread(target=runas)
            th.start()
            th.join()  # returns once the user answered the prompt
            t_wait = time.time()
            while len(hook.switch_times) == n_switch and time.time() - t_wait < 5:
                time.sleep(0.05)  # in case ShellExecuteW returned before the prompt appeared
            back = wait_default_desktop(120)  # GetAsyncKeyState is only valid on the Default desktop
            back_t = time.perf_counter()
            time.sleep(0.2)
            got = len(hook.switch_times) > n_switch
            t_event = hook.switch_times[n_switch] if got else None
            released = back and not lbutton_down()
            if not isinstance(state["sent"], float):
                dev.cmd("n")  # event missed or the send failed: release now, the round counts as failed
            sent_ok = isinstance(state["sent"], float) and state["sent"] < max(state["returned"], back_t)
            r = {"round": i + 1, "held_before": True, "valid": back, "event": got, "released_after": released,
                 "release_sent_while_prompt_open": sent_ok,
                 "launch_to_event_ms": round((t_event - t_launch) * 1000, 1) if got else None,
                 "event_to_release_sent_ms": round((state["sent"] - t_event) * 1000, 1)
                 if got and isinstance(state["sent"], float) else None}
            rounds.append(r)
            print(f"  runda {i + 1}: zdarzenie={'TAK' if got else 'NIE'} zwolniony={'TAK' if released else 'NIE'} "
                  f"event->b0 {r['event_to_release_sent_ms']} ms")
    dev.cmd("n")
    ok = args.rounds >= 10 and len(rounds) == args.rounds and all(
        r["valid"] and r["event"] and r["released_after"] and r["release_sent_while_prompt_open"] for r in rounds)
    if args.rounds < 10:
        print("(test kontrolny: werdykt bramki wymaga co najmniej 10 rund)")
    print(f"\nPomiar 5: {verdict(ok)}")
    save("uac", {"rounds": rounds, "ok": ok, "status": dev.cmd("s")})


def t_suspend(args):
    dev = Device(args.port)
    m, (x, y), (hx, hy) = desktop_target(dev)
    cases = []

    def case(name, setup, action):
        dev.cmd(setup)
        if not goto(dev, (hx, hy), (x, y)):
            raise SystemExit("kursor nie dotarł do wskazanego miejsca - przerywam test")
        dev.cmd("b 1")
        time.sleep(0.1)
        s_before = dev.cmd("s")
        if not lbutton_down():
            dev.cmd("n")
            cases.append({"case": name, "valid": False, "held_before": False})
            print(f"  {name}: Windows nie zarejestrował wciśnięcia - przypadek nieważny")
            return
        held = True
        port_survived = None
        if action == "sleep":
            input(f"[{name}] Lewy przycisk jest wciśnięty. Uśpij komputer (Start > Zasilanie > Uśpij), "
                  "obudź go i naciśnij Enter...")
            try:
                s_after = dev.cmd("s")
                port_survived = True
            except Exception:
                port_survived = False
                dev.reconnect()
                s_after = dev.cmd("s")
        else:
            dev.cmd("x 500")
            dev.reconnect()
            s_after = dev.cmd("s")
        valid = wait_default_desktop(30)  # after wake-up the lock screen may still be active
        time.sleep(0.3)
        released = valid and not lbutton_down()
        # a lower uptime means the firmware restarted (USB power cut in sleep): that is re-enumeration, not resume
        fw_reset = s_after["uptime_ms"] < s_before["uptime_ms"]
        reenumerated = s_after["mounts"] > s_before["mounts"]  # Windows re-enumerated without an ESP reset
        resumed = (not fw_reset and not reenumerated and s_after["suspends"] > s_before["suspends"]
                   and s_after["resumes"] > s_before["resumes"])
        if action == "sleep" and not resumed:
            valid = False
        r = {"case": name, "valid": valid, "firmware_reset": fw_reset, "reenumerated": reenumerated,
             "usb_suspend_resume_seen": resumed,
             "held_before": held, "released_after": released, "port_survived": port_survived,
             "suspends": s_after["suspends"] - s_before["suspends"], "resumes": s_after["resumes"] - s_before["resumes"],
             "dtr_after": s_after["dtr"], "status_before": s_before, "status_after": s_after}
        cases.append(r)
        if action == "sleep" and not resumed:
            print(f"  {name}: brak czystego suspend+resume (reset={fw_reset}, re-enumeracja={reenumerated}) "
                  "- przypadek nieważny dla neutralu")
        print(f"  {name}: przycisk po wznowieniu {'puszczony' if released else 'WCIĄŻ WCIŚNIĘTY'}, "
              f"port przetrwał={port_survived}, suspend/resume={r['suspends']}/{r['resumes']}, dtr={r['dtr_after']}")
        dev.cmd("n")

    print("Pomiar 7 (suspend/resume, DTR, re-enumeracja):")
    # No "sleep without neutral" case: it held the button through wake-up into the lock screen
    # (2026-11-29 the account was locked after that run; cause unconfirmed). Only firmware-released cases remain.
    case("sleep, neutral po resume", "N 1", "sleep")
    case("re-enumeracja (tud_disconnect/connect)", "N 0", "reenum")
    dev.cmd("N 1")
    neutral_ok = cases[0].get("valid", False) and cases[0]["released_after"]
    reenum_ok = cases[1].get("valid", False) and cases[1]["released_after"]
    print(f"\nneutral po resume zwalnia przycisk: {verdict(neutral_ok)}")
    print(f"re-enumeracja zwalnia przycisk:     {verdict(reenum_ok)}")
    print("Bramka D4: zaliczona, gdy działa neutral po resume albo zweryfikowana re-enumeracja.")
    save("suspend", {"cases": cases, "neutral_after_resume_ok": neutral_ok, "reenumeration_ok": reenum_ok,
                     "ok": neutral_ok or reenum_ok})


def t_rel(args):
    dev = Device(args.port)
    m = current_mapping()
    mons = monitors()
    outside = [mo for mo in mons if not (m.inside(mo["rect"][0], mo["rect"][1]) and m.inside(mo["rect"][2], mo["rect"][3]))]
    pool = outside or mons
    print(f"Pomiar 9: cele na monitorach {'spoza zasięgu abs' if outside else '(wszystkie w zasięgu abs - test kontrolny)'}: "
          f"{[mo['device'] for mo in pool]}")
    input("Za chwilę kursor będzie skakał po ekranie przez kilka sekund. Nie ruszaj myszą. Enter...")
    rng = random.Random(args.seed)
    results = []
    for i in range(args.targets):
        mo = rng.choice(pool)
        r = mo["rect"]
        tx, ty = rng.randint(r[0] + 20, r[2] - 20), rng.randint(r[1] + 20, r[3] - 20)
        # start: nearest point of the abs reachable area (or a random offset when the target is reachable)
        sx = min(max(tx if not m.inside(tx, ty) else tx - rng.randint(200, 600), m.reach[0]), m.reach[2])
        sy = min(max(ty, m.reach[1]), m.reach[3])
        dev.cmd("a {} {}".format(*m.hid(sx, sy)))
        if not wait_at(sx, sy, timeout=0.15):  # the timer starts only once the start point is reached
            results.append({"target": [tx, ty], "start": [sx, sy], "ok": False, "error": "start_not_reached"})
            print(f"  cel {i + 1:2}: kursor nie dotarł do punktu startowego {sx},{sy} - pominięto")
            continue
        cur = cursor()
        t0 = time.perf_counter()
        gx = gy = 1.0
        it = 0
        while it < 8:
            ex, ey = tx - cur[0], ty - cur[1]
            if abs(ex) <= 2 and abs(ey) <= 2:
                break
            it += 1
            cx, cy = round(ex / gx), round(ey / gy)
            sx_, sy_ = chunks(cx), chunks(cy)
            for k in range(max(len(sx_), len(sy_))):
                dev.cmd(f"r {sx_[k] if k < len(sx_) else 0} {sy_[k] if k < len(sy_) else 0}")
                time.sleep(0.008)
            new = wait_cursor(cur, 0.03)[0]
            if abs(cx) >= 10 and new[0] != cur[0]:
                gx = min(5.0, max(0.2, (new[0] - cur[0]) / cx))
            if abs(cy) >= 10 and new[1] != cur[1]:
                gy = min(5.0, max(0.2, (new[1] - cur[1]) / cy))
            cur = new
        ms = (time.perf_counter() - t0) * 1000
        res = max(abs(tx - cur[0]), abs(ty - cur[1]))
        ok = res <= 2 and ms <= 500
        results.append({"target": [tx, ty], "final": list(cur), "residual_px": res, "iterations": it,
                        "ms": round(ms, 1), "ok": ok, "gain": [round(gx, 3), round(gy, 3)]})
        print(f"  cel {i + 1:2}: residuum {res:3} px, {it} iteracji, {ms:5.0f} ms {'ok' if ok else 'X'}")
    dev.cmd("n")
    passed = sum(r["ok"] for r in results)
    need = math.ceil(args.targets * 0.95)
    ok = args.targets >= 20 and passed >= need
    if args.targets < 20:
        print(f"\nPomiar 9: {passed}/{args.targets} - test kontrolny, werdykt bramki wymaga co najmniej 20 celów")
    else:
        print(f"\nPomiar 9: {passed}/{args.targets} celów (próg {need}) -> {verdict(ok)}")
    save("rel", {"results": results, "passed": passed, "ok": ok, "targets_outside_abs": bool(outside)})


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", help="COM port of the espmouse CDC interface (auto by VID/PID)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("ports", "status", "map", "buttons", "keys", "suspend", "selftest"):
        sub.add_parser(name)
    p = sub.add_parser("throughput")
    p.add_argument("--count", type=int, default=1000)
    p = sub.add_parser("uac")
    p.add_argument("--rounds", type=int, default=10)
    p = sub.add_parser("rel")
    p.add_argument("--targets", type=int, default=20)
    p.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    if args.cmd == "selftest":
        return selftest()
    if sys.platform != "win32":
        raise SystemExit("Windows only")
    try:
        globals()["t_" + args.cmd](args)
    finally:  # also on Ctrl+C / errors: never leave a button or key held
        for dev in OPEN_DEVICES:
            try:
                dev.cmd("n")
            except Exception:
                print("UWAGA: nie udało się zwolnić przycisków/klawiszy. Odłącz kabel USB płytki.")


if __name__ == "__main__":
    main()
