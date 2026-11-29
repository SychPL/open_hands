"""Controlled target for hardware tests: a topmost window that prints every mouse and key
event it gets as one JSON line on stdout (screen coordinates in physical pixels).

    python tools/hil_target.py [x y w h]

First line: {"ready": {"x": ..., "y": ..., "w": ..., "h": ...}} = the canvas on screen.
Each line written to its stdin is shown in the window (instructions for a person).
Close it by closing stdin or the window.
"""
import ctypes, json, sys, threading, tkinter as tk

ctypes.windll.shcore.SetProcessDpiAwareness(2)  # per-monitor: Tk coordinates = physical px
x, y, w, h = (int(v) for v in sys.argv[1:5]) if len(sys.argv) >= 5 else (300, 300, 600, 400)
root = tk.Tk()
root.title("espmouse HIL target")
root.geometry(f"{w}x{h}+{x}+{y}")
root.attributes("-topmost", True)
c = tk.Canvas(root, width=w, height=h, bg="#203040", highlightthickness=0)
c.pack(fill="both", expand=True)
msg = c.create_text(w // 2, h // 2, text="espmouse HIL target - do not touch", fill="white",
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


def ready():
    root.update_idletasks()
    out(ready={"x": c.winfo_rootx(), "y": c.winfo_rooty(), "w": c.winfo_width(), "h": c.winfo_height()})


def watch_stdin():
    for line in sys.stdin:  # each line: text to show in the window
        root.after(0, lambda t=line.strip(): c.itemconfigure(msg, text=t))
    root.after(0, root.destroy)


threading.Thread(target=watch_stdin, daemon=True).start()
root.after(300, ready)
root.mainloop()
