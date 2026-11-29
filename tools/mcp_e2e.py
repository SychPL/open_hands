"""End-to-end test of `espmouse mcp` over stdio (moves the real cursor, no clicks).

    python tools/mcp_e2e.py [path/to/espmouse.exe]   (default: host/target/debug/espmouse.exe)

The COM port is exclusive: nothing else (an MCP session that already used esp_* tools,
espmouse selftest) may hold it while this runs.
"""
import json, os, subprocess, sys, time
exe = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "..", "host", "target", "debug", "espmouse.exe")
p = subprocess.Popen([exe, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8")
n = 0
def rpc(method, params=None, notify=False):
    global n
    msg = {"jsonrpc": "2.0", "method": method}
    if params is not None: msg["params"] = params
    if not notify:
        n += 1; msg["id"] = n
    p.stdin.write(json.dumps(msg) + "\n"); p.stdin.flush()
    if notify: return None
    while True:
        line = p.stdout.readline()
        if not line: raise SystemExit("server closed: " + p.stderr.read())
        r = json.loads(line)
        if r.get("id") == n: return r
def tool(name, args=None):
    t0 = time.perf_counter()
    r = rpc("tools/call", {"name": name, "arguments": args or {}})["result"]
    sc = r.get("structuredContent")
    print(f"{name} {json.dumps(args or {})} -> {'ERR ' if r.get('isError') else ''}{json.dumps(sc)[:400]} ({(time.perf_counter()-t0)*1000:.0f} ms)")
    return sc, r.get("isError")
init = rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "e2e", "version": "0"}})
print("server:", init["result"]["serverInfo"], init["result"]["protocolVersion"])
rpc("notifications/initialized", notify=True)
tools = rpc("tools/list")["result"]["tools"]
print("tools:", [t["name"] for t in tools])
st, _ = tool("esp_status")
before = (st["cursor"]["x"], st["cursor"]["y"])
tool("esp_move", {"x": 100, "y": 100, "control_id": "x"})          # control_required
c, _ = tool("esp_control", {"operation": "begin", "task_id": "e2e test"})
cid = c["control_id"]
tool("esp_control", {"operation": "begin", "task_id": "second"})   # control_busy
tool("esp_calibrate", {"control_id": cid})
vs = st["virtual_screen"]
fails = 0
for (x, y) in [(10, 10), (vs["w"]//2, vs["h"]//2), (vs["w"]-11, vs["h"]-11), (1234, 567), (0, 0), (vs["w"]-1, vs["h"]-1)]:
    r, err = tool("esp_move", {"x": vs["x"]+x, "y": vs["y"]+y, "control_id": cid, "tolerance_px": 0})
    fails += bool(err)
tool("esp_move", {"x": vs["x"]+vs["w"]+50, "y": 10, "control_id": cid})   # out_of_bounds
tool("esp_move", {"x": before[0], "y": before[1], "control_id": cid})
tool("esp_release_all")
tool("esp_control", {"operation": "end", "control_id": cid})
p.stdin.close(); p.wait(5)
print("moves failed:", fails)
