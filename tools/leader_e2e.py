"""Leader election through several `espmouse mcp` processes (SPEC 7.3): one leader owns the
board, the others go through its pipe; lease, release by another client, held input and
the leader dying mid-action. Buttons are pressed only over tools/hil_target.py.

    python tools/leader_e2e.py [path/to/espmouse.exe]   (default: the debug build)
"""
import threading, time
from hil_m3 import Mcp, Target, check, ev
import hil_m3


def main():
    t = Target()
    a = Mcp(name="A")
    procs = [a]
    try:
        run(t, a, procs)
    finally:
        for p in procs:
            try:
                p.tool("esp_release_all")
                p.close()
            except Exception:
                p.p.kill()
        t.close()
    print(f"\n{hil_m3.passed} passed, {hil_m3.failed} failed")
    raise SystemExit(1 if hil_m3.failed else 0)


def run(t, a, procs):
    cx, cy = t.cx, t.cy
    s, _, _ = a.tool("esp_status")
    check("A is the leader", s["ipc"]["role"] == "leader", s.get("ipc"))
    home = (s["cursor"]["x"], s["cursor"]["y"])
    b = Mcp(name="B")
    procs.append(b)
    s, _, _ = b.tool("esp_status")
    check("B is a client of A", s["ipc"]["role"] == "client" and s["ipc"]["leader_pid"] == a.p.pid and s["device"].get("armed"), s.get("ipc"))

    print("lease across processes")
    ca = a.tool("esp_control", operation="begin", task_id="A task")[0]["control_id"]
    r, err, _ = b.tool("esp_control", operation="begin", task_id="B task")
    check("B begin while A holds the lease -> control_busy with A's task", err and r["error"] == "control_busy" and r["owner"]["task_id"] == "A task", r)
    r, err, _ = b.tool("esp_move", x=cx, y=cy, control_id=ca)
    check("B using A's control_id -> control_busy (the lease belongs to A's connection)", err and r["error"] == "control_busy", r)

    print("release by another client")
    box = {}
    th = threading.Thread(target=lambda: box.update(r=a.tool("esp_keys", combo="f24", hold_ms=2000, control_id=ca)))
    th.start()
    time.sleep(0.4)
    b.tool("esp_release_all")
    th.join(5)
    r, err, ms = box["r"]
    check("B esp_release_all aborts A's 2 s hold: released_by_other", err and r.get("abort_reason") == "released_by_other" and ms < 1200, (r, ms))
    r, err, _ = a.tool("esp_move", x=cx, y=cy, control_id=ca)
    check("A keeps the lease", not err, r)
    a.tool("esp_button", button="left", state="down", control_id=ca)
    b.tool("esp_release_all")
    r, err, _ = a.tool("esp_move", x=cx + 20, y=cy, control_id=ca)
    check("A's held button released by B -> held_input_released once", err and r["error"] == "held_input_released" and r["reason"] == "released_by_other", r)
    e = t.events()
    check("the button went down and up once", len(ev(e, "down", b=1)) == 1 and len(ev(e, "up", b=1)) == 1, e)

    print("lease handover")
    a.tool("esp_control", operation="end", control_id=ca)
    cb = b.tool("esp_control", operation="begin", task_id="B task")[0]["control_id"]
    r, err, _ = b.tool("esp_move", x=cx + 30, y=cy + 30, tolerance_px=0, control_id=cb)
    check("B moves through A's pipe, 0 px", not err and r["residual"] == {"dx": 0, "dy": 0}, r)
    r, err, _ = b.tool("esp_click", x=cx, y=cy, request_id="leader-r1", control_id=cb)
    r2, _, _ = b.tool("esp_click", x=cx, y=cy, request_id="leader-r1", control_id=cb)
    check("request_id through the pipe: one click", r == r2 and len(ev(t.events(), "down", b=1)) == 1, (r, r2))

    print("cancel through the pipe")
    cb = hil_m3.cancel_leaves_nothing(b, cb, t)

    print("a client dies during its key sequence")
    d = Mcp(name="D")
    procs.append(d)
    b.tool("esp_control", operation="end", control_id=cb)
    cd = d.tool("esp_control", operation="begin", task_id="D task")[0]["control_id"]
    d.tool("esp_click", x=cx, y=cy, control_id=cd)  # focus the target
    t.events()
    d.start("tools/call", {"name": "esp_keys", "arguments": {"sequence": ["f24"] * 6, "hold_ms": 400, "control_id": cd}})
    time.sleep(0.6)
    d.p.kill()
    procs.remove(d)
    time.sleep(3)
    k = ev(t.events(), "keyup", keysym="F24")
    check("the leader stops the dead client's sequence (1-2 of 6 steps ran)", 1 <= len(k) <= 2, len(k))
    for _ in range(20):
        r, err, _ = b.tool("esp_control", operation="begin", task_id="B task")
        if not err:
            break
        time.sleep(0.05)
    check("the dead client's lease is freed", not err, r)
    cb = r.get("control_id")

    print("the leader dies during B's action")
    box = {}
    th = threading.Thread(target=lambda: box.update(r=b.tool("esp_keys", combo="f24", hold_ms=2000, control_id=cb)))
    th.start()
    time.sleep(0.4)
    a.p.kill()
    procs.remove(a)
    th.join(5)
    r, err, ms = box["r"]
    check("B's in-flight call -> uncertain", err and r.get("outcome") == "uncertain" and ms < 1500, (r, ms))
    k = t.events(0.5)
    check("F24 released when the leader's port closed", len(ev(k, "keyup", keysym="F24")) == 1, k)
    r, err, _ = b.tool("esp_move", x=cx, y=cy, control_id=cb)
    check("B's next call: B is the new leader, the lease is gone -> control_lost", err and r["error"] == "control_lost", r)
    s, _, _ = b.tool("esp_status")
    check("B is the leader now and has the device", s["ipc"]["role"] == "leader" and s["device"].get("armed"), s)
    c = Mcp(name="C")
    procs.append(c)
    s, _, _ = c.tool("esp_status")
    check("a third process C is a client of B", s["ipc"]["role"] == "client" and s["ipc"]["leader_pid"] == b.p.pid, s.get("ipc"))
    cc = c.tool("esp_control", operation="begin", task_id="C task")[0]["control_id"]
    r, err, _ = c.tool("esp_move", x=home[0], y=home[1], tolerance_px=0, control_id=cc)
    check("C moves through B, 0 px", not err and r["residual"] == {"dx": 0, "dy": 0}, r)
    c.close()
    procs.remove(c)
    for _ in range(20):  # the leader notices the closed pipe, releases, then frees the lease
        r, err, _ = b.tool("esp_control", operation="begin", task_id="B again")
        if not err:
            break
        time.sleep(0.05)
    check("C's connection closed -> its lease is gone, B can begin", not err, r)
    b.tool("esp_control", operation="end", control_id=r.get("control_id"))


if __name__ == "__main__":
    main()
