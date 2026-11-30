"""Guards that need a person (SPEC 11.4): physical mouse during an action and between calls,
UAC prompt (secure desktop) and an administrator window (elevated_foreground).
Prompts are in Polish; buttons are pressed only over tools/hil_target.py.

    python tools/hil_guards.py [--steps=1,2,3,4,5] [path/to/oh.exe]   (default: the debug build)
"""
import ctypes, sys, threading, time
from hil_m3 import Mcp, Target, check, ev
import hil_m3


T = None  # the target window shows every instruction in big letters


def say(msg):
    print(f"\n>>> {msg}", flush=True)
    T.show(msg)


def countdown(n, what):
    for i in range(n, 0, -1):
        print(f"    {what} za {i} s...", flush=True)
        T.show(f"{what} za {i} s...")
        time.sleep(1)


def now(msg):
    print(f"    {msg}", flush=True)
    T.show(msg)


def released(k, key="F24"):
    """Held keys auto-repeat; what counts is that the last event is the release."""
    ks = [e for e in k if e.get("keysym") == key]
    return bool(ks) and ks[-1]["ev"] == "keyup"


def uac(cmd_args):
    """Open a UAC prompt for cmd.exe (the person answers it)."""
    # ShellExecuteW("runas") returns only after the prompt is answered: run it aside
    threading.Thread(target=lambda: ctypes.windll.shell32.ShellExecuteW(None, "runas", "cmd.exe", cmd_args, None, 1), daemon=True).start()


def until(m, cid, tool, args, want, tries):
    """Repeat a long action until a guard stops it with `want` (the person acts meanwhile)."""
    for _ in range(tries):
        r, err, ms = m.tool(tool, control_id=cid, **args)
        if err and r.get("error") == want:
            return r
    return r


def main():
    global T
    t = T = Target()
    m = Mcp()
    try:
        run(m, t)
    finally:
        m.tool("esp_release_all")
        m.close()
        t.close()
    print(f"\n{hil_m3.passed} passed, {hil_m3.failed} failed")
    raise SystemExit(1 if hil_m3.failed else 0)


STEPS = {int(n) for a in sys.argv if a.startswith("--steps=") for n in a[8:].split(",")} or {1, 2, 3, 4, 5}


def run(m, t):
    cx, cy = t.cx, t.cy
    cid = m.tool("esp_control", operation="begin", task_id="hil guards")[0]["control_id"]
    m.tool("esp_click", x=cx, y=cy, control_id=cid)  # focus the target
    t.events()

    say("Test strażników open_hands. Polecenia pojawią się tutaj. Start za 5 s.")
    time.sleep(5)
    if 1 in STEPS:
        step1(m, t, cid)
    if 2 in STEPS:
        step2(m, t, cid)
    if 3 in STEPS:
        step3(m, t, cid)
    if 4 in STEPS:
        step4(m, t, cid)
    if 5 in STEPS:
        step5(m, t, cid)
    m.tool("esp_control", operation="end", control_id=cid)


def step1(m, t, cid):
    say("1/5 Fizyczna mysz W TRAKCIE akcji: zaraz ruszy seria 2-sekundowych przytrzymań F24. "
        "Gdy zobaczysz 'TERAZ', porusz lekko swoją myszą.")
    countdown(3, "start")
    now("TERAZ - porusz lekko myszą")
    r = until(m, cid, "esp_keys", {"combo": "f24", "hold_ms": 2000}, "user_interrupt", 5)
    check("physical mouse during an action -> user_interrupt", r.get("error") == "user_interrupt", r)
    k = t.events(0.5)
    check("F24 released", released(k), k[-3:])


def step2(m, t, cid):
    cx, cy = t.cx, t.cy
    say("2/5 Fizyczna mysz W TRAKCIE dragu: zaraz ruszy powolny drag (3 s) w oknie testowym. "
        "Gdy zobaczysz 'TERAZ', porusz lekko myszą (nie klikaj).")
    countdown(3, "start")
    now("TERAZ - porusz lekko myszą (nie klikaj)")
    r = until(m, cid, "esp_drag", {"from_x": cx - 150, "from_y": cy, "to_x": cx + 150, "to_y": cy, "duration_ms": 3000}, "user_interrupt", 3)
    e = t.events(0.5)
    check("physical mouse during a drag -> user_interrupt, button released",
          r.get("error") == "user_interrupt" and len(ev(e, "down", b=1)) == len(ev(e, "up", b=1)), (r, e))



def step3(m, t, cid):
    cx, cy = t.cx, t.cy
    say("3/5 Fizyczna mysz MIĘDZY wywołaniami, gdy agent trzyma przycisk. NIE RUSZAJ teraz myszą: "
        "open_hands wciśnie lewy przycisk w oknie testowym. Gdy zobaczysz 'TERAZ', porusz lekko myszą.")
    for _ in range(15):  # wait until the mouse rests (any movement aborts these two calls)
        time.sleep(1)
        if not m.tool("esp_move", x=cx, y=cy, control_id=cid)[1] and not m.tool("esp_button", button="left", state="down", control_id=cid)[1]:
            break
    t.events()
    now("TERAZ - porusz lekko myszą (masz 8 s)")
    deadline = time.time() + 8
    while time.time() < deadline and not ev(t.events(0.2), "up", b=1):
        pass
    r, err, _ = m.tool("esp_move", x=cx, y=cy, control_id=cid)
    check("button released at once, next call -> user_interrupt (not executed)",
          err and r["error"] == "user_interrupt" and r.get("released") == ["left"], r)


def step4(m, t, cid):
    cx, cy = t.cx, t.cy
    say("4/5 Ekran UAC (secure desktop): zaraz ruszy przytrzymanie F24 i otworzy się monit UAC "
        "dla 'cmd.exe /c exit'. Kliknij w nim NIE.")
    countdown(3, "start")
    box = {}
    th = threading.Thread(target=lambda: box.update(r=m.tool("esp_keys", combo="f24", hold_ms=2000, control_id=cid)))
    th.start()
    time.sleep(0.4)
    uac("/c exit")
    th.join(10)
    r, err, ms = box["r"]
    check("UAC prompt during an action -> secure_desktop", err and r.get("error") == "secure_desktop", r)
    r, err, _ = m.tool("esp_move", x=cx, y=cy, control_id=cid)
    check("while the prompt is up an action is refused -> secure_desktop", err and r["error"] == "secure_desktop", r)
    say("Kliknij teraz NIE w monicie UAC.")
    wait_status(m, "input_desktop", "Default", 90)


def step5(m, t, cid):
    cx, cy = t.cx, t.cy
    say("5/5 Okno administratora: otworzy się monit UAC dla okna 'cmd' - tym razem kliknij TAK (nie NIE). "
        "Okno cmd administratora stanie na wierzchu; nic w nim nie rób.")
    countdown(3, "monit")
    uac('/k title open_hands elevated test & echo Test open_hands - zamknij to okno, gdy test o to poprosi')
    if wait_status(m, "foreground_elevated", True, 90):
        r, err, _ = m.tool("esp_move", x=cx, y=cy, control_id=cid)
        check("administrator window in the foreground -> elevated_foreground", err and r["error"] == "elevated_foreground", r)
    else:
        check("administrator window in the foreground (no elevated window appeared)", False)
    say("Zamknij teraz okno cmd administratora.")
    wait_status(m, "foreground_elevated", False, 90)


def wait_status(m, key, want, seconds):
    """Poll esp_status until status[key] == want (the person acts meanwhile)."""
    end = time.time() + seconds
    while time.time() < end:
        r = m.rpc("tools/call", {"name": "esp_status", "arguments": {}})["result"]["structuredContent"]
        if r.get(key) == want:
            return True
        time.sleep(0.5)
    return False


if __name__ == "__main__":
    main()
