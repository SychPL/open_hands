"""M4 hardware test through `espmouse mcp`: screenshots and the screenshot coordinate space,
esp_input_status and esp_type. Clicks and typing go only into tools/hil_target.py.

    python tools/hil_m4.py [path/to/espmouse.exe]   (default: the debug build)

Works as the leader or as a client of a running leader (the screenshot part lives in the MCP
front process); the esp_type part is skipped when the leader does not have esp_type yet.
"""
import base64, struct, time, zlib
from hil_m3 import Mcp, Target, check, ev
import hil_m3


def raw(m, name, **a):
    t0 = time.perf_counter()
    r = m.rpc("tools/call", {"name": name, "arguments": a})["result"]
    print(f"    {name} {a} -> {'ERR ' if r.get('isError') else ''}{str(r.get('structuredContent'))[:200]} "
          f"({(time.perf_counter() - t0) * 1000:.0f} ms)")
    return r


def png_pixels(b):
    """Minimal decoder for 8-bit RGB PNGs (what esp_screenshot writes): [[(r, g, b), ...], ...]."""
    assert b[:8] == b"\x89PNG\r\n\x1a\n"
    pos, idat, w = 8, b"", 0
    while pos < len(b):
        n, kind = struct.unpack(">I4s", b[pos:pos + 8])
        data = b[pos + 8:pos + 8 + n]
        if kind == b"IHDR":
            w, h, depth, color = struct.unpack(">IIBB", data[:10])
            assert (depth, color) == (8, 2)
        elif kind == b"IDAT":
            idat += data
        pos += 12 + n
    raw_rows, stride, rows, prev = zlib.decompress(idat), w * 3, [], bytearray(w * 3)
    for y in range(h):
        f, line = raw_rows[y * (stride + 1)], bytearray(raw_rows[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a, up, c = line[i - 3] if i >= 3 else 0, prev[i], prev[i - 3] if i >= 3 else 0
            if f == 1: line[i] = (line[i] + a) & 255
            elif f == 2: line[i] = (line[i] + up) & 255
            elif f == 3: line[i] = (line[i] + (a + up) // 2) & 255
            elif f == 4:
                p = a + up - c
                pa, pb, pc = abs(p - a), abs(p - up), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else up if pb <= pc else c)) & 255
        rows.append([tuple(line[i:i + 3]) for i in range(0, stride, 3)])
        prev = line
    return rows


def jpeg_size(b):
    pos = 2
    while pos < len(b):
        marker, n = b[pos + 1], struct.unpack(">H", b[pos + 2:pos + 4])[0]
        if marker in (0xC0, 0xC1, 0xC2):
            h, w = struct.unpack(">HH", b[pos + 5:pos + 9])
            return w, h
        pos += 2 + n
    return None


def image(r):
    return next((c for c in r.get("content", []) if c["type"] == "image"), None)


def main():
    t = Target()
    m = Mcp(name="m4")
    try:
        run(t, m)
    finally:
        try:
            m.tool("esp_release_all")
            m.close()
        except Exception:
            m.p.kill()
        t.close()
    print(f"\n{hil_m3.passed} passed, {hil_m3.failed} failed")
    raise SystemExit(1 if hil_m3.failed else 0)


def run(t, m):
    s, _, _ = m.tool("esp_status")
    print(f"  role {s['ipc']['role']}, leader pid {s['ipc']['leader_pid']}")

    print("input status")
    st, err, _ = m.tool("esp_input_status")
    fg = st.get("foreground") or {}
    check("input desktop Default, foreground window with pid/exe/title/rect",
          not err and st["input_desktop"] == "Default" and {"pid", "exe", "title", "rect"} <= fg.keys(), st)
    check("device part from the leader (armed, caps_lock)", st["device"].get("armed") is True and "caps_lock" in st, st["device"])

    print("screenshots")
    r = raw(m, "esp_screenshot", region={k: t.rect[k] for k in "xywh"}, format="png")
    sc, img = r["structuredContent"], image(r)
    check("region at 1:1: PNG, scale 1, origin = region", img and img["mimeType"] == "image/png" and sc["scale"] == 1
          and (sc["origin_x"], sc["origin_y"], sc["width"]) == (t.rect["x"], t.rect["y"], t.rect["w"]), sc)
    px = png_pixels(base64.b64decode(img["data"]))
    check("pixels: the target's background #203040 in the corner (RGB order right)", px[5][5] == (0x20, 0x30, 0x40), px[5][5])
    r = raw(m, "esp_screenshot", max_width=800)
    sc, img = r["structuredContent"], image(r)
    w, h = jpeg_size(base64.b64decode(img["data"]))
    check("primary monitor scaled to 800 px: JPEG of the size in the receipt", img["mimeType"] == "image/jpeg"
          and sc["width"] == 800 and (w, h) == (sc["width"], sc["height"]) and sc["scale"] < 1, (w, h, sc))
    r = raw(m, "esp_screenshot", region={"x": 0, "y": 0, "w": 0, "h": 5})
    check("empty region -> bad_args", r.get("isError") and r["structuredContent"]["error"] == "bad_args")

    print("screenshot space")
    c = m.tool("esp_control", operation="begin", task_id="hil m4")[0]["control_id"]
    scale, ox, oy = sc["scale"], sc["origin_x"], sc["origin_y"]
    ix, iy = int((t.cx - ox) * scale), int((t.cy - oy) * scale)
    ex, ey = ox + int((ix + 0.5) / scale), oy + int((iy + 0.5) / scale)
    near = lambda r, x, y: abs(r["cursor_after"]["x"] - x) <= 1 and abs(r["cursor_after"]["y"] - y) <= 1
    r, err, _ = m.tool("esp_move", x=ix, y=iy, coords="screenshot", screenshot_id=sc["screenshot_id"], control_id=c)
    # the translation is exact; the cursor itself is within the default 1 px (SPEC 7.4)
    check("move in screenshot space aims at the centre of that image pixel",
          not err and r["target"] == {"x": ex, "y": ey, "coords": "screen"} and r["target_screenshot"]["x"] == ix and near(r, ex, ey), (r, ex, ey))
    r, err, _ = m.tool("esp_move", x=1, y=1, coords="screenshot", screenshot_id="s-nope", control_id=c)
    check("unknown screenshot_id -> unknown_screenshot", err and r["error"] == "unknown_screenshot", r)
    r, err, _ = m.tool("esp_move", x=sc["width"], y=0, coords="screenshot", screenshot_id=sc["screenshot_id"], control_id=c)
    check("outside the image -> bad_args, no move", err and r["error"] == "bad_args", r)
    e = t.rect["entry"]
    cx, cy = e["x"] + e["w"] // 2, e["y"] + e["h"] // 2
    r = raw(m, "esp_screenshot", region={k: e[k] for k in "xywh"}, format="png")
    shot = r["structuredContent"]
    r, err, _ = m.tool("esp_click", x=cx - e["x"], y=cy - e["y"], coords="screenshot", screenshot_id=shot["screenshot_id"], control_id=c)
    check("click in screenshot space at the text field (our window)", not err and r["target"]["x"] == cx and r["target"]["y"] == cy and near(r, cx, cy), r)
    t.events()

    print("esp_type")
    r, err, _ = m.tool("esp_type", text="x", per_key_ms=1, control_id=c)  # rejected before typing anything
    if "unknown tool" in r.get("message", ""):
        print("  (skipped: the leader has no esp_type yet; close the MCP hosts holding an older espmouse)")
        return
    check("per_key_ms 1 -> bad_args, nothing typed", err and r["error"] == "bad_args" and not ev(t.events(), "text"), r)
    text = "Zażółć gęślą jaźń ~/.claude [x]{y} @#$%^&*()_+ ŁÓDŹ 123"
    r, err, _ = m.tool("esp_type", text=text, control_id=c)
    vals = [x["value"] for x in t.events(0.5) if x.get("ev") == "text"]
    check("typed text equals the request (PL letters, AltGr, ~ dead key)", not err and vals and vals[-1] == text, (r, vals[-1:]))
    r, err, _ = m.tool("esp_type", text="a\U0001F600b", control_id=c)
    check("emoji -> unmappable_text, nothing typed", err and r["error"] == "unmappable_text" and not ev(t.events(), "text"), r)
    m.tool("esp_keys", sequence=["ctrl+a", "delete"], control_id=c)
    t.events()
    box = {}
    import threading
    th = threading.Thread(target=lambda: box.update(r=m.tool("esp_type", text="b" * 60, per_key_ms=30, control_id=c)))
    th.start()
    time.sleep(0.5)
    t.show("!popup")
    th.join(10)
    r, err, _ = box["r"]
    vals = [x["value"] for x in t.events(0.5) if x.get("ev") == "text"]
    check("focus taken by another window mid-frame -> focus_changed, typing stops",
          err and r["error"] == "focus_changed" and 5 <= r["steps_done"] < 48, r)
    check("the field got at most steps_done characters (later ones went to the new window)",
          vals and 0 < len(vals[-1]) <= r.get("steps_done", 0), (vals[-1:], r.get("steps_done")))
    t.show("!unpopup")
    m.tool("esp_control", operation="end", control_id=c)


if __name__ == "__main__":
    main()
