"""M3 hardware test through `oh mcp`: clicks, drag, scroll, buttons, keys and guards,
all aimed at tools/hil_target.py (a topmost window of our own), so nothing else on the
desktop is clicked or typed into.

    python tools/hil_m3.py [--long] [path/to/oh.exe]   (default: the debug build)

--long adds the 30 s max-hold check. The COM port must be free (no other open_hands holding it).
"""
import ctypes, json, os, queue, subprocess, sys, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
args = [a for a in sys.argv[1:] if not a.startswith("--")]
LONG = "--long" in sys.argv
EXE = args[0] if args else os.path.join(HERE, "..", "host", "target", "debug", "oh.exe")


class Mcp:
    """Minimal MCP stdio client; replies are matched by id, so calls may overlap."""

    def __init__(self, exe=EXE, name="hil"):
        self.p = subprocess.Popen([exe, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE, text=True, encoding="utf-8")
        self.n, self.lock, self.waiting = 0, threading.Lock(), {}
        threading.Thread(target=self._read, daemon=True).start()
        self.rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": name, "version": "0"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def _read(self):
        for line in self.p.stdout:
            r = json.loads(line)
            q = self.waiting.pop(r.get("id"), None)
            if q:
                q.put(r)

    def send(self, msg):
        with self.lock:
            self.p.stdin.write(json.dumps(msg) + "\n")
            self.p.stdin.flush()

    def start(self, method, params):
        with self.lock:
            self.n += 1
            i = self.n
        q = queue.Queue()
        self.waiting[i] = q
        self.send({"jsonrpc": "2.0", "id": i, "method": method, "params": params})
        return i, q

    def rpc(self, method, params=None, timeout=30):
        _, q = self.start(method, params or {})
        return q.get(timeout=timeout)

    def tool(self, name, **a):
        t0 = time.perf_counter()
        r = self.rpc("tools/call", {"name": name, "arguments": a})["result"]
        ms = (time.perf_counter() - t0) * 1000
        sc = r.get("structuredContent")
        print(f"    {name} {json.dumps(a)[:120]} -> {'ERR ' if r.get('isError') else ''}{json.dumps(sc)[:220]} ({ms:.0f} ms)")
        return sc, bool(r.get("isError")), ms

    def close(self):
        self.p.stdin.close()
        self.p.wait(5)


class Target:
    def __init__(self):
        self.p = subprocess.Popen([sys.executable, os.path.join(HERE, "hil_target.py")], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True, encoding="utf-8")
        self.q = queue.Queue()
        threading.Thread(target=lambda: [self.q.put(json.loads(l)) for l in self.p.stdout], daemon=True).start()
        self.rect = self.q.get(timeout=10)["ready"]
        self.cx, self.cy = self.rect["x"] + self.rect["w"] // 2, self.rect["y"] + self.rect["h"] // 2
        # nothing is clicked until our window is really the one under the target point
        u = ctypes.windll.user32
        u.WindowFromPoint.restype = ctypes.c_void_p
        for _ in range(50):
            pid = ctypes.c_ulong()
            u.GetWindowThreadProcessId(ctypes.c_void_p(u.WindowFromPoint(ctypes.c_longlong(self.cx | self.cy << 32))), ctypes.byref(pid))
            if pid.value == self.p.pid:
                break
            time.sleep(0.1)
        else:
            self.close()
            sys.exit("the HIL target window is not under its own centre; not clicking anything")

    def show(self, text):
        self.p.stdin.write(" ".join(text.splitlines()) + "\n")
        self.p.stdin.flush()

    def events(self, settle=0.25):
        time.sleep(settle)
        out = []
        while not self.q.empty():
            out.append(self.q.get())
        return out

    def close(self):
        self.p.stdin.close()
        self.p.wait(5)


passed = failed = 0


def check(name, ok, detail=""):
    global passed, failed
    passed += bool(ok)
    failed += not ok
    print(f"  {'ok  ' if ok else 'FAIL'}  {name}" + ("" if ok else f": {detail}"))


def ev(evs, kind, **kv):
    return [e for e in evs if e.get("ev") == kind and all(e.get(k) == v for k, v in kv.items())]


# SendInput for the user_input_active check: synthetic LCtrl (Raw Input guard ignores it)
class KI(ctypes.Structure):
    _fields_ = [("wVk", ctypes.c_ushort), ("wScan", ctypes.c_ushort), ("dwFlags", ctypes.c_ulong),
                ("time", ctypes.c_ulong), ("dwExtraInfo", ctypes.c_size_t)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", ctypes.c_ulong), ("ki", KI), ("pad", ctypes.c_ubyte * 8)]


def lctrl(down):
    i = INPUT(type=1, ki=KI(wVk=0xA2, dwFlags=0 if down else 2))
    ctypes.windll.user32.SendInput(1, ctypes.byref(i), ctypes.sizeof(INPUT))


def cancel_leaves_nothing(m, cid, t):
    """Cancel right after sending: the call either never ran or ran and was undone (the
    client never sees its reply), so no button stays down and no lease is orphaned."""
    unknown = []  # held buttons the client got no reply for
    for _ in range(5):
        i, q = m.start("tools/call", {"name": "esp_button", "arguments": {"button": "left", "state": "down", "control_id": cid}})
        m.send({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": i}})
        time.sleep(0.3)
        if not q.empty():  # the cancel came after the reply: the client knows it holds the button
            m.tool("esp_button", button="left", state="up", control_id=cid)
            continue
        s = m.rpc("tools/call", {"name": "esp_status", "arguments": {}})["result"]["structuredContent"]
        unknown += s["device"]["buttons_held"]
        m.tool("esp_move", x=t.cx, y=t.cy, control_id=cid)  # takes a held_input_released note, if any
    check("a cancelled esp_button down without a reply never leaves the button held", not unknown, unknown)
    t.events()
    m.tool("esp_control", operation="end", control_id=cid)
    orphans = 0
    for _ in range(5):
        i, q = m.start("tools/call", {"name": "esp_control", "arguments": {"operation": "begin", "task_id": "cancelled"}})
        m.send({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": i}})
        time.sleep(0.2)
        if not q.empty():  # replied before the cancel: a lease the client knows, give it back
            m.tool("esp_control", operation="end", control_id=q.get()["result"]["structuredContent"]["control_id"])
        orphans += m.tool("esp_control", operation="status")[0]["lease"] is not None
    check("a cancelled esp_control begin without a reply leaves no lease behind", orphans == 0, orphans)
    return m.tool("esp_control", operation="begin", task_id="hil m3")[0]["control_id"]


def main():
    t = Target()
    box = [Mcp()]  # run() swaps in a new server process for the restart check
    try:
        run(box, t)
    finally:
        box[0].tool("esp_release_all")
        box[0].close()
        t.close()
    print(f"\n{passed} passed, {failed} failed")
    sys.exit(1 if failed else 0)


def run(box, t):
    m = box[0]
    cx, cy = t.cx, t.cy
    st, _, _ = m.tool("esp_status")
    home = (st["cursor"]["x"], st["cursor"]["y"])
    check("status: device armed, input desktop Default", st["device"].get("armed") and st["input_desktop"] == "Default", st)
    c, _, _ = m.tool("esp_control", operation="begin", task_id="hil m3")
    cid = c["control_id"]

    print("click")
    m.tool("esp_click", x=cx, y=cy, control_id=cid)
    e = t.events()
    check("left click: exactly one down and one up, at the target",
          len(ev(e, "down", b=1)) == 1 and len(ev(e, "up", b=1)) == 1 and ev(e, "down", b=1)[0]["x"] == cx, e)
    m.tool("esp_click", x=cx + 10, y=cy, count=2, control_id=cid)
    e = t.events()
    check("double click: two downs, two ups", len(ev(e, "down", b=1)) == 2 and len(ev(e, "up", b=1)) == 2, e)
    m.tool("esp_click", x=cx, y=cy + 10, button="right", control_id=cid)
    e = t.events()
    check("right click", len(ev(e, "down", b=3)) == 1 and len(ev(e, "up", b=3)) == 1, e)
    m.tool("esp_click", x=cx, y=cy, modifiers=["ctrl"], control_id=cid)
    e = t.events()
    d = ev(e, "down", b=1)
    check("ctrl+click: Control in the click state", len(d) == 1 and d[0]["state"] & 0x4, e)
    r, err, _ = m.tool("esp_click", x=-50, y=cy, control_id=cid)
    check("click out of reach: refused, no click", err and r["error"] == "out_of_bounds" and not ev(t.events(), "down"), r)

    print("drag")
    fx, fy, tx, ty = cx - 150, cy - 50, cx + 120, cy + 80
    r, err, _ = m.tool("esp_drag", from_x=fx, from_y=fy, to_x=tx, to_y=ty, duration_ms=300, control_id=cid)
    e = t.events()
    d, u = ev(e, "down", b=1), ev(e, "up", b=1)
    check("drag: one down at the start, one up at the end",
          not err and len(d) == 1 and len(u) == 1 and (d[0]["x"], d[0]["y"]) == (fx, fy) and (u[0]["x"], u[0]["y"]) == (tx, ty), (r, e))

    print("scroll")
    m.tool("esp_scroll", direction="up", amount=3, x=cx, y=cy, control_id=cid)
    w = ev(t.events(), "wheel")
    check("scroll up 3: three +120 notches", [x["delta"] for x in w] == [120] * 3, w)
    m.tool("esp_scroll", direction="down", amount=2, control_id=cid)
    w = ev(t.events(), "wheel")
    check("scroll down 2 (in place): two -120 notches", [x["delta"] for x in w] == [-120] * 2, w)
    r, err, _ = m.tool("esp_scroll", direction="right", amount=2, control_id=cid)
    check("horizontal scroll accepted", not err, r)

    print("button")
    m.tool("esp_button", button="left", state="down", control_id=cid)
    r, err, _ = m.tool("esp_click", control_id=cid)
    check("click with esp_button-held left -> button_held", err and r["error"] == "button_held", r)
    m.tool("esp_move", x=cx + 40, y=cy + 40, control_id=cid)
    m.tool("esp_button", button="left", state="up", control_id=cid)
    e = t.events()
    check("esp_button down, move, up: one down, one up at the moved spot",
          len(ev(e, "down", b=1)) == 1 and len(ev(e, "up", b=1)) == 1 and ev(e, "up", b=1)[0]["x"] == cx + 40, e)

    print("keys (the target has focus after the first click)")
    m.tool("esp_keys", combo="a", control_id=cid)
    m.tool("esp_keys", combo="shift+b", control_id=cid)
    m.tool("esp_keys", sequence=["f24", "ctrl+z", "esc"], control_id=cid)
    k = [x["keysym"] for x in ev(t.events(), "key")]
    check("keys: a, Shift B, F24, Ctrl z, Escape", [s for s in k if s not in ("Shift_L", "Control_L")] == ["a", "B", "F24", "z", "Escape"], k)
    r, err, _ = m.tool("esp_keys", combo="ctrl+nonsense", control_id=cid)
    check("unknown key -> bad_args, nothing pressed", err and r["error"] == "bad_args" and not ev(t.events(), "key"), r)

    print("guards")
    lctrl(True)
    try:
        r, err, ms = m.tool("esp_move", x=cx, y=cy, control_id=cid)
    finally:
        lctrl(False)
    check("LCtrl held in the OS (not by open_hands) -> user_input_active after ~500 ms",
          err and r["error"] == "user_input_active" and "lctrl" in r["keys"] and 450 < ms < 1500, (r, ms))
    t.events()
    # rmcp drops the reply to a cancelled request (MCP), so the proof is the next action:
    # it would wait for the 2 s hold if the cancel had not aborted it
    i, q = m.start("tools/call", {"name": "esp_keys", "arguments": {"combo": "f24", "hold_ms": 2000, "control_id": cid}})
    time.sleep(0.3)
    m.send({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": i, "reason": "test"}})
    r, err, ms = m.tool("esp_move", x=cx, y=cy, control_id=cid)
    check("MCP cancel during a 2 s hold aborts it: the next action runs at once", not err and ms < 700, (r, ms))
    k = t.events()
    check("cancelled F24: pressed and released once", len(ev(k, "key", keysym="F24")) == 1 and len(ev(k, "keyup", keysym="F24")) == 1, k)
    check("no reply to the cancelled request", q.empty())
    cid = cancel_leaves_nothing(m, cid, t)


    if LONG:
        print("max hold (30 s) -> held_input_released")
        m.tool("esp_button", button="left", state="down", control_id=cid)
        time.sleep(31)
        r, err, _ = m.tool("esp_move", x=cx, y=cy, control_id=cid)
        check("next call after max hold -> held_input_released, not executed",
              err and r["error"] == "held_input_released" and r["released"] == ["left"], r)
        r, err, _ = m.tool("esp_move", x=cx, y=cy, control_id=cid)
        check("only once", not err, r)
        t.events()

    print("request_id")
    r1, err, _ = m.tool("esp_click", x=cx, y=cy, request_id="hil-r1", control_id=cid)
    r2, _, ms = m.tool("esp_click", x=cx, y=cy, request_id="hil-r1", control_id=cid)
    e = t.events()
    check("repeated request_id: same receipt, clicked once", not err and r1 == r2 and len(ev(e, "down", b=1)) == 1 and ms < 50, (r2, e))

    m.tool("esp_move", x=home[0], y=home[1], control_id=cid)
    m.tool("esp_control", operation="end", control_id=cid)

    print("calibration file")
    path = os.path.join(os.environ["LOCALAPPDATA"], "open_hands", "calibration.json")
    saved = json.load(open(path)) if os.path.exists(path) else []
    check("calibration.json has this device", any(":".join(f"{b:02x}" for b in c["mac"]) == st["device"]["mac"] for c in saved), saved)
    m.close()
    # a measurement rewrites the file: its time says whether one ran (durations do not, the link got fast)
    written = os.path.getmtime(path)
    m2 = box[0] = Mcp()
    c, _, _ = m2.tool("esp_control", operation="begin", task_id="hil m3 restart")
    r, err, ms = m2.tool("esp_move", x=cx, y=cy, tolerance_px=0, control_id=c["control_id"])
    check("new process: first move uses the saved calibration (no new measurement), 0 px", not err and os.path.getmtime(path) == written, (r, ms))
    m2.tool("esp_control", operation="end", control_id=c["control_id"])
    if m2.tool("esp_status")[0]["ipc"]["role"] != "leader":
        print("  (stale calibration file skipped: another process is the leader and keeps its calibration in memory)")
        return  # main() releases and closes m2
    m2.close()
    for cal in saved:
        cal["x"]["b"] += 40  # the saved mapping is now 40 px off
    json.dump(saved, open(path, "w"))
    m3 = box[0] = Mcp()
    c, _, _ = m3.tool("esp_control", operation="begin", task_id="hil m3 stale calibration")
    r, err, ms = m3.tool("esp_move", x=cx, y=cy, tolerance_px=0, control_id=c["control_id"])
    check("stale saved calibration: the first move still hits 0 px", not err and r.get("residual") == {"dx": 0, "dy": 0}, (r, ms))
    fixed = json.load(open(path))
    check("calibration.json rewritten with the new measurement", abs(fixed[0]["x"]["b"] - saved[0]["x"]["b"]) > 30, fixed)
    m3.tool("esp_move", x=home[0], y=home[1], control_id=c["control_id"])
    m3.tool("esp_control", operation="end", control_id=c["control_id"])


if __name__ == "__main__":
    main()
