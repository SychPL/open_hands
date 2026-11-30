"""M5 hardware test through `oh mcp`: esp_media (Consumer Control, seen through Raw
Input) and esp_paste into tools/hil_target.py.

    python tools/hil_m5.py [path/to/oh.exe]   (default: the debug build)

Needs firmware 0.3.0 and the COM port free (this script's open_hands becomes the leader; the
paste part needs that, because the leader's config decides whether esp_paste is on).
Media: mute is pressed an even number of times, so the mute state ends as it started.
Paste replaces the clipboard: the script saves every format first and puts them back after;
when a format cannot be saved (metafile, GDI objects) the paste part is skipped.
"""
import ctypes as C, ctypes.wintypes as W, os, pickle, struct, tempfile, threading, time
from hil_m3 import Mcp, Target, check, ev
import hil_m3

u, k = C.windll.user32, C.windll.kernel32
for f, res, args in [
    (u.DefWindowProcW, C.c_ssize_t, [W.HWND, W.UINT, W.WPARAM, W.LPARAM]),
    (u.GetRawInputData, W.UINT, [W.HANDLE, W.UINT, C.c_void_p, C.POINTER(W.UINT), W.UINT]),
    (u.GetRawInputDeviceInfoW, W.UINT, [W.HANDLE, W.UINT, C.c_void_p, C.POINTER(W.UINT)]),
    (u.CreateWindowExW, W.HWND, [W.DWORD, W.LPCWSTR, W.LPCWSTR, W.DWORD, C.c_int, C.c_int, C.c_int, C.c_int, W.HWND, W.HMENU, W.HINSTANCE, W.LPVOID]),
    (u.OpenClipboard, W.BOOL, [W.HWND]),
    (u.GetClipboardData, C.c_void_p, [W.UINT]),
    (u.SetClipboardData, C.c_void_p, [W.UINT, C.c_void_p]),
    (u.EnumClipboardFormats, W.UINT, [W.UINT]),
    (u.RegisterClipboardFormatW, W.UINT, [W.LPCWSTR]),
    (u.IsClipboardFormatAvailable, W.BOOL, [W.UINT]),
    (k.GlobalLock, C.c_void_p, [C.c_void_p]),
    (k.GlobalUnlock, W.BOOL, [C.c_void_p]),
    (k.GlobalSize, C.c_size_t, [C.c_void_p]),
    (k.GlobalAlloc, C.c_void_p, [W.UINT, C.c_size_t]),
    (k.GlobalFree, C.c_void_p, [C.c_void_p]),
    (u.GetClipboardSequenceNumber, W.DWORD, []),
]:
    f.restype, f.argtypes = res, args

WNDPROC = C.WINFUNCTYPE(C.c_ssize_t, W.HWND, W.UINT, W.WPARAM, W.LPARAM)


class WNDCLASSW(C.Structure):
    _fields_ = [("style", W.UINT), ("lpfnWndProc", WNDPROC), ("cbClsExtra", C.c_int), ("cbWndExtra", C.c_int),
                ("hInstance", W.HINSTANCE), ("hIcon", W.HICON), ("hCursor", W.HANDLE), ("hbrBackground", W.HBRUSH),
                ("lpszMenuName", W.LPCWSTR), ("lpszClassName", W.LPCWSTR)]


class RAWINPUTDEVICE(C.Structure):
    _fields_ = [("usUsagePage", W.USHORT), ("usUsage", W.USHORT), ("dwFlags", W.DWORD), ("hwndTarget", W.HWND)]


class RAWINPUTHEADER(C.Structure):
    _fields_ = [("dwType", W.DWORD), ("dwSize", W.DWORD), ("hDevice", W.HANDLE), ("wParam", W.WPARAM)]


class Consumer:
    """Raw Input of Consumer Control collections (page 0x0C) from open_hands only, on a message
    window of our own; `usages` = the usage of every report, 0 = released."""

    def __init__(self):
        self.usages, self.hwnd, self.ready = [], None, threading.Event()
        threading.Thread(target=self._run, daemon=True).start()
        self.ready.wait(5)

    def _ours(self, dev):
        n = W.UINT(0)
        u.GetRawInputDeviceInfoW(dev, 0x20000007, None, C.byref(n))  # RIDI_DEVICENAME
        b = C.create_unicode_buffer(n.value + 1)
        u.GetRawInputDeviceInfoW(dev, 0x20000007, b, C.byref(n))
        return "VID_303A&PID_4E54" in b.value.upper()

    def _proc(self, h, msg, w, l):
        if msg == 0x00FF:  # WM_INPUT
            n, hs = W.UINT(0), C.sizeof(RAWINPUTHEADER)
            u.GetRawInputData(l, 0x10000003, None, C.byref(n), hs)
            buf = C.create_string_buffer(n.value)
            u.GetRawInputData(l, 0x10000003, buf, C.byref(n), hs)
            hdr = RAWINPUTHEADER.from_buffer_copy(buf)
            if hdr.dwType == 2 and self._ours(hdr.hDevice):  # RIM_TYPEHID
                size, count = struct.unpack_from("<II", buf.raw, hs)
                for i in range(count):
                    r = buf.raw[hs + 8 + i * size: hs + 8 + (i + 1) * size]
                    if r[0] == 4:
                        self.usages.append(struct.unpack_from("<H", r, 1)[0])
        return u.DefWindowProcW(h, msg, w, l)

    def _run(self):
        self.cb = WNDPROC(self._proc)
        wc = WNDCLASSW(lpfnWndProc=self.cb, lpszClassName="open_hands_hil_m5", hInstance=k.GetModuleHandleW(None))
        u.RegisterClassW(C.byref(wc))
        self.hwnd = u.CreateWindowExW(0, "open_hands_hil_m5", "", 0, 0, 0, 0, 0, W.HWND(-3), None, wc.hInstance, None)
        dev = RAWINPUTDEVICE(0x0C, 0x01, 0x100, self.hwnd)  # RIDEV_INPUTSINK
        u.RegisterRawInputDevices(C.byref(dev), 1, C.sizeof(dev))
        self.ready.set()
        m = W.MSG()
        while u.GetMessageW(C.byref(m), None, 0, 0) > 0:
            u.TranslateMessage(C.byref(m))
            u.DispatchMessageW(C.byref(m))


# ---- clipboard: save every format, put them back ---------------------------------------------

UNSAVABLE = {2, 3, 9, 14, 0x80, 0x82, 0x83, 0x8E}  # GDI handles and metafiles


def opened(hwnd):
    for _ in range(50):
        if u.OpenClipboard(hwnd):
            return True
        time.sleep(0.02)
    raise SystemExit("the clipboard stays open in another program; not touching it")


def clip_save(hwnd):
    """([(format, bytes)] of the whole clipboard, or a reason why it cannot be saved; the
    sequence number of exactly that content, read while the clipboard is open)."""
    opened(hwnd)
    try:
        seq = u.GetClipboardSequenceNumber()
        fmts, f = [], 0
        while (f := u.EnumClipboardFormats(f)):
            fmts.append(f)
        synthesized = {1, 7, 16} if 13 in fmts else set()
        if 8 in fmts or 17 in fmts:
            synthesized |= {2, 9}
        out = []
        for f in fmts:
            if f in synthesized:
                continue
            if f in UNSAVABLE or 0x200 <= f <= 0x3FF:
                return f"format {f} cannot be copied", seq
            h = u.GetClipboardData(f)
            p = k.GlobalLock(h) if h else None
            if not p:
                return f"format {f} has no data", seq
            out.append((f, C.string_at(p, k.GlobalSize(h))))
            k.GlobalUnlock(h)
        return out, seq
    finally:
        u.CloseClipboard()


def clip_restore(hwnd, saved):
    """Every block is ready before the clipboard is emptied; True when all formats went back."""
    blocks = []
    for f, data in saved:
        h = k.GlobalAlloc(0x0002, max(len(data), 1))  # GMEM_MOVEABLE
        p = k.GlobalLock(h) if h else None
        if not p:
            for _, b in blocks:
                k.GlobalFree(b)
            return False
        C.memmove(p, data, len(data))
        k.GlobalUnlock(h)
        blocks.append((f, h))
    opened(hwnd)
    try:
        u.EmptyClipboard()
        ok = True
        for f, h in blocks:
            if not u.SetClipboardData(f, h):
                k.GlobalFree(h)  # not taken by the clipboard
                ok = False
        return ok
    finally:
        u.CloseClipboard()


def clip_text(hwnd):
    opened(hwnd)
    try:
        h = u.GetClipboardData(13)
        return C.wstring_at(k.GlobalLock(h)) if h else None
    finally:
        if h:
            k.GlobalUnlock(h)
        u.CloseClipboard()


# ---- the test ---------------------------------------------------------------------------------

def main():
    t, cons = Target(), Consumer()
    try:
        media(t, cons)
        paste(t, cons)
    finally:
        t.close()
    print(f"\n{hil_m3.passed} passed, {hil_m3.failed} failed")
    raise SystemExit(1 if hil_m3.failed else 0)


def media(t, cons):
    m = Mcp(name="m5 media")
    cons.usages.clear()  # every mute press from here on counts for the parity below
    c = None
    try:
        s, _, _ = m.tool("esp_status")
        print(f"  role {s['ipc']['role']}, firmware {s['device'].get('firmware')}")
        c = m.tool("esp_control", operation="begin", task_id="hil m5")[0]["control_id"]
        print("esp_paste without opt-in")
        # only when this leader has it off: with paste on it would paste into the window in front
        if s["ipc"]["role"] == "leader" and s["config"]["values"].get("paste_enabled") is False:
            r, err, _ = m.tool("esp_paste", text="x", control_id=c)
            check("esp_paste is off by default -> paste_disabled", err and r["error"] == "paste_disabled", r)

        print("esp_media")
        time.sleep(0.3)
        start = len(cons.usages)  # after the neutral reports of HELLO
        r, err, _ = m.tool("esp_media", key="mute", count=2, control_id=c)
        time.sleep(0.3)
        got = cons.usages[start:]
        check("mute x2: Consumer reports E2, 0, E2, 0 (mute state back as it was)", not err and got == [0xE2, 0, 0xE2, 0], (r, got))
        r, err, _ = m.tool("esp_media", key="mute", count=0, control_id=c)
        check("count 0 -> bad_args, nothing sent", err and r["error"] == "bad_args" and cons.usages[start:] == got, r)

        start = len(cons.usages)
        box = {}
        th = threading.Thread(target=lambda: box.update(r=m.tool("esp_media", key="mute", count=50, control_id=c)))
        th.start()
        time.sleep(0.25)
        m.tool("esp_release_all")
        th.join(10)
        r, err, _ = box["r"]
        time.sleep(0.3)
        mid = cons.usages[start:]
        downs = mid.count(0xE2)
        check("esp_release_all mid esp_media -> aborted, the last report releases (neutral)",
              err and r["error"] == "aborted" and mid and mid[-1] == 0 and 0 < downs < 50, (r, mid))
    finally:
        # whatever failed above: an even number of mute presses leaves the user's state as it was
        for _ in range(3):
            if not (cons.usages.count(0xE2) % 2 and c):
                break
            m.tool("esp_media", key="mute", control_id=c)
            time.sleep(0.3)
        odd = cons.usages.count(0xE2) % 2
        check("mute pressed an even number of times overall", not odd, cons.usages)
        if odd:
            print("  !! the mute state may be flipped: press the mute key once")
        if c:
            m.tool("esp_control", operation="end", control_id=c)
        m.close()


def paste(t, cons):
    print("esp_paste (opt-in)")
    saved, seq = clip_save(cons.hwnd)
    if isinstance(saved, str):
        print(f"  (skipped: {saved}; copy some plain text or an image-free selection and run again)")
        return
    # a copy on disk until the clipboard is back, whatever happens to this process
    backup = os.path.join(tempfile.gettempdir(), "open_hands_hil_m5_clipboard.pickle")
    with open(backup, "wb") as f:
        pickle.dump(saved, f)
    text = "Zażółć gęślą jaźń 😀 中文 ê ~/.claude [x]{y} Ł"
    os.environ["OPEN_HANDS_PASTE_ENABLED"] = "true"
    try:
        m = Mcp(name="m5 paste")
    finally:
        del os.environ["OPEN_HANDS_PASTE_ENABLED"]
    try:
        s, _, _ = m.tool("esp_status")
        if s["ipc"]["role"] != "leader" or s["config"]["values"].get("paste_enabled") is not True:
            print("  (skipped: another open_hands is the leader; its config decides)")
            return
        c = m.tool("esp_control", operation="begin", task_id="hil m5 paste")[0]["control_id"]
        e = t.rect["entry"]
        m.tool("esp_click", x=e["x"] + e["w"] // 2, y=e["y"] + e["h"] // 2, control_id=c)
        t.events()
        if u.GetClipboardSequenceNumber() != seq:
            print("  (skipped: the clipboard changed since it was saved; nothing pasted)")
            return
        r, err, _ = m.tool("esp_paste", text=text, control_id=c)
        vals = [x["value"] for x in t.events(0.5) if x.get("ev") == "text"]
        check("pasted text equals the request (PL, emoji, CJK, dead-key letters)", not err and vals and vals[-1] == text, (r, vals[-1:]))
        check("receipt: clipboard replaced, characters counted", not err and r["clipboard"] == "replaced" and r["characters"] == len(text), r)
        check("the clipboard holds the text", clip_text(cons.hwnd) == text)
        names = ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"]
        opened(cons.hwnd)
        have = [bool(u.IsClipboardFormatAvailable(u.RegisterClipboardFormatW(n))) for n in names]
        u.CloseClipboard()
        check("formats that keep it out of clipboard history and cloud sync", all(have), dict(zip(names, have)))
        r, err, _ = m.tool("esp_paste", text="a\x00b", control_id=c)
        check("NUL in the text -> bad_args, nothing pasted", err and r["error"] == "bad_args" and not ev(t.events(), "text"), r)
        m.tool("esp_control", operation="end", control_id=c)
    finally:
        m.close()
        now = clip_text(cons.hwnd)
        if now == text:
            ok = clip_restore(cons.hwnd, saved) and clip_save(cons.hwnd)[0] == saved
            check("the user's clipboard is back (every saved format)", ok)
            if ok:
                os.remove(backup)
            else:
                print(f"  !! the clipboard could not be restored; its formats are saved in {backup} (pickle)")
        elif clip_save(cons.hwnd)[0] == saved:
            os.remove(backup)  # never replaced (the paste did not run)
        else:
            # someone copied something during the test: keep theirs, do not restore the old copy
            print(f"  (the clipboard changed during the test; not restored, the old copy is in {backup})")


if __name__ == "__main__":
    main()
