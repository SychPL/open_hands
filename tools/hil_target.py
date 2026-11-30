"""Controlled target for hardware tests: a topmost window that prints every mouse and key
event it gets as one JSON line on stdout (screen coordinates in physical pixels).

    python tools/hil_target.py [x y w h]

First line: {"ready": {"x": ..., "y": ..., "w": ..., "h": ...}} = the canvas on screen.
Each line written to its stdin is shown in the window (instructions for a person), except
"!popup" / "!unpopup": open or close a second window of ours that takes the focus.
A text field at the bottom ("entry" in the ready line) reports {"ev": "text", "value": ...}
on every change. Close it by closing stdin or the window.
"""
import ctypes, json, sys, threading, tkinter as tk

ctypes.windll.shcore.SetProcessDpiAwareness(2)  # per-monitor: Tk coordinates = physical px
x, y, w, h = (int(v) for v in sys.argv[1:5]) if len(sys.argv) >= 5 else (300, 300, 600, 400)
root = tk.Tk()
root.title("open_hands HIL target")
root.geometry(f"{w}x{h}+{x}+{y}")
root.attributes("-topmost", True)
c = tk.Canvas(root, width=w, height=h, bg="#203040", highlightthickness=0)
c.pack(fill="both", expand=True)
msg = c.create_text(w // 2, h // 2, text="open_hands HIL target - do not touch", fill="white",
                    font=("Segoe UI", 18, "bold"), width=w - 40, justify="center")


def out(**ev):
    sys.stdout.write(json.dumps(ev) + "\n")
    sys.stdout.flush()


def btn(kind):
    return lambda e: out(ev=kind, b=e.num, x=e.x_root, y=e.y_root, state=e.state)


for n in (1, 2, 3):
    c.bind(f"<ButtonPress-{n}>", btn("down"))
    c.bind(f"<ButtonRelease-{n}>", btn("up"))
c.bind("<ButtonPress-1>", lambda e: (c.focus_set(), btn("down")(e)))
c.bind("<MouseWheel>", lambda e: out(ev="wheel", delta=e.delta, state=e.state, x=e.x_root, y=e.y_root))
c.bind("<Shift-MouseWheel>", lambda e: out(ev="wheel", delta=e.delta, state=e.state, x=e.x_root, y=e.y_root))
c.bind("<KeyPress>", lambda e: out(ev="key", keysym=e.keysym, state=e.state))
c.bind("<KeyRelease>", lambda e: out(ev="keyup", keysym=e.keysym, state=e.state))
sv = tk.StringVar()
sv.trace_add("write", lambda *_: out(ev="text", value=sv.get()))
entry = tk.Entry(root, textvariable=sv, font=("Consolas", 14))
entry.place(x=10, y=h - 42, width=w - 20, height=32)
popup = None


def command(t):
    global popup
    if t == "!popup" and popup is None:
        popup = tk.Toplevel(root)
        popup.geometry(f"300x120+{x + w + 20}+{y}")
        popup.attributes("-topmost", True)
        popup.focus_force()
    elif t == "!unpopup" and popup is not None:
        popup.destroy()
        popup = None
    elif not t.startswith("!"):
        c.itemconfigure(msg, text=t)


def ready():
    root.update_idletasks()
    e = {"x": entry.winfo_rootx(), "y": entry.winfo_rooty(), "w": entry.winfo_width(), "h": entry.winfo_height()}
    out(ready={"x": c.winfo_rootx(), "y": c.winfo_rooty(), "w": c.winfo_width(), "h": c.winfo_height(), "entry": e})


def watch_stdin():
    for line in sys.stdin:  # each line: text to show in the window
        root.after(0, lambda t=line.strip(): command(t))
    root.after(0, root.destroy)


threading.Thread(target=watch_stdin, daemon=True).start()
root.after(300, ready)
root.mainloop()
