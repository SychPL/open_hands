"""Probe: what the leader sees while a UAC prompt is up (input desktop name, foreground
integrity) and whether esp_move is refused. Needs a person to answer the prompt.

    python tools/hil_uac_probe.py
"""
import ctypes, threading, time
from hil_m3 import Mcp, Target

t = Target()
m = Mcp()
cid = m.tool("esp_control", operation="begin", task_id="uac probe")[0]["control_id"]
for i in range(5, 0, -1):
    t.show(f"Za {i} s monit UAC. Odczekaj w nim ok. 5 s, potem kliknij NIE.")
    print(f"monit za {i} s", flush=True)
    time.sleep(1)
t0 = time.perf_counter()
# ShellExecuteW("runas") returns only after the prompt is answered: run it aside
threading.Thread(target=lambda: ctypes.windll.shell32.ShellExecuteW(None, "runas", "cmd.exe", "/c exit", None, 1), daemon=True).start()
last, moves = None, 0
while time.perf_counter() - t0 < 12:
    s = m.rpc("tools/call", {"name": "esp_status", "arguments": {}})["result"]["structuredContent"]
    cur = (s.get("input_desktop"), s.get("foreground_elevated"))
    ms = (time.perf_counter() - t0) * 1000
    if cur != last:
        print(f"{ms:7.0f} ms  input_desktop={cur[0]!r} foreground_elevated={cur[1]}", flush=True)
        last = cur
    if cur[0] != "Default" and moves < 2:  # the prompt is up: a move must be refused
        moves += 1
        m.tool("esp_move", x=t.cx, y=t.cy, control_id=cid)
    time.sleep(0.05)
m.tool("esp_control", operation="end", control_id=cid)
m.close()
t.close()
