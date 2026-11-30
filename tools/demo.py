"""Demo for the README and the project page: an agent fills in a form in our own window through
the board (every move, click and key is a USB HID report), and ffmpeg records only that window.

    python tools/demo.py [path/to/oh.exe] [--record out.gif]

Do not touch the mouse or keyboard while it runs (about 30 s): that would stop it, as designed.
"""
import ctypes, os, queue, subprocess, sys, threading, time, tkinter as tk

from hil_m3 import Mcp

ctypes.windll.shcore.SetProcessDpiAwareness(2)  # Tk coordinates = physical px, as the host's
args = [a for a in sys.argv[1:] if not a.startswith("--")]
EXE = args[0] if args and args[0].endswith(".exe") else os.path.join(os.path.dirname(__file__), "..", "host", "target", "debug", "oh.exe")
OUT = sys.argv[sys.argv.index("--record") + 1] if "--record" in sys.argv else None
X, Y, W, H = 240, 160, 960, 540

BG, CARD, FG, MUTED, ACCENT, LOG_BG = "#f6f4ef", "#ffffff", "#1c1b19", "#6b675f", "#0a6e5c", "#16201e"
root = tk.Tk()
root.title("open_hands demo")
root.geometry(f"{W}x{H}+{X}+{Y}")
root.attributes("-topmost", True)
root.configure(bg=BG)

left = tk.Frame(root, bg=BG, padx=28, pady=22)
left.place(x=0, y=0, width=560, height=H)
tk.Label(left, text="Contact form", font=("Segoe UI", 20, "bold"), bg=BG, fg=FG).pack(anchor="w")
tk.Label(left, text="filled in by an AI agent through a USB mouse and keyboard", font=("Segoe UI", 11), bg=BG, fg=MUTED).pack(anchor="w", pady=(0, 16))
tk.Label(left, text="Name", font=("Segoe UI", 11, "bold"), bg=BG, fg=FG).pack(anchor="w")
name = tk.Entry(left, font=("Segoe UI", 14), relief="solid", bd=1)
name.pack(fill="x", ipady=6, pady=(2, 12))
tk.Label(left, text="Message", font=("Segoe UI", 11, "bold"), bg=BG, fg=FG).pack(anchor="w")
msg = tk.Text(left, font=("Segoe UI", 13), relief="solid", bd=1, height=5, wrap="word")
msg.pack(fill="x", pady=(2, 12))
copy = tk.IntVar()
check = tk.Checkbutton(left, text="Send me a copy", variable=copy, font=("Segoe UI", 12), bg=BG, fg=FG, activebackground=BG, selectcolor=CARD)
check.pack(anchor="w", pady=(0, 14))
status = tk.StringVar(value="")
send = tk.Button(left, text="Send", font=("Segoe UI", 13, "bold"), bg=ACCENT, fg="white", activebackground=ACCENT,
                 activeforeground="white", relief="flat", padx=26, pady=6, command=lambda: status.set("Sent. Thank you!"))
send.pack(anchor="w")
tk.Label(left, textvariable=status, font=("Segoe UI", 12, "bold"), bg=BG, fg=ACCENT).pack(anchor="w", pady=(12, 0))

log = tk.Text(root, font=("Cascadia Mono", 10), bg=LOG_BG, fg="#cfe8df", relief="flat", padx=14, pady=14, wrap="word")
log.place(x=560, y=0, width=W - 560, height=H)
log.insert("end", "agent -> open_hands (MCP)\n\n")
lines = queue.Queue()


def drain():
    while not lines.empty():
        log.insert("end", lines.get())
        log.see("end")
    root.after(50, drain)


def centre(w):
    return w.winfo_rootx() + w.winfo_width() // 2, w.winfo_rooty() + w.winfo_height() // 2


def agent():
    time.sleep(1.5)
    m = Mcp(EXE, name="demo")

    def call(tool, show, **a):
        time.sleep(0.6)  # a beat between steps, so a viewer can follow
        lines.put(f"{tool} {show}\n")
        sc, err, ms = m.tool(tool, **a)
        if err:
            lines.put(f"  ! {sc.get('error')}\n")
            raise SystemExit(f"{tool}: {sc}")
        r = sc.get("residual") or sc.get("position", {}).get("residual")
        lines.put(f"  ok {ms:.0f} ms" + (f", residual {r['dx']},{r['dy']} px" if isinstance(r, dict) else "") + "\n")
        return sc

    try:
        c = call("esp_control", "begin", operation="begin", task_id="demo: fill in the contact form")["control_id"]
        x, y = centre(name)
        call("esp_click", f"({x}, {y})", x=x, y=y, control_id=c)
        call("esp_type", '"Ada Lovelace"', text="Ada Lovelace", per_key_ms=45, control_id=c)
        x, y = centre(msg)
        call("esp_click", f"({x}, {y})", x=x, y=y, control_id=c)
        text = "Hello! This was typed by an agent through a real USB keyboard - zażółć gęślą jaźń."
        call("esp_type", '"Hello! This was typed..."', text=text, per_key_ms=40, control_id=c)
        x, y = centre(check)
        call("esp_click", f"({x}, {y})", x=x, y=y, control_id=c)
        x, y = centre(send)
        call("esp_click", f"({x}, {y})", x=x, y=y, control_id=c)
        call("esp_control", "end", operation="end", control_id=c)
        lines.put("\ndone. Move your own mouse at any\ntime and the agent stops.\n")
    finally:
        m.close()
        time.sleep(3.5)
        if rec:
            rec[0][0].communicate(b"q")  # stop recording while the window still covers the area
        root.after(0, root.destroy)


def record():
    # only the demo window's client area is captured, at 15 fps; turned into a GIF afterwards
    mp4 = OUT + ".mp4"
    x, y = root.winfo_rootx(), root.winfo_rooty()
    p = subprocess.Popen(["ffmpeg", "-y", "-loglevel", "error", "-f", "gdigrab", "-framerate", "15", "-offset_x", str(x), "-offset_y", str(y),
                          "-video_size", f"{W}x{H}", "-i", "desktop", "-c:v", "libx264", "-pix_fmt", "yuv420p", mp4], stdin=subprocess.PIPE)
    return p, mp4


rec = []


def start():
    if OUT:
        rec.append(record())
    threading.Thread(target=agent, daemon=True).start()


root.after(50, drain)
root.after(600, start)  # once the window is on screen and its position is known
root.mainloop()
if rec:
    p, mp4 = rec[0]
    p.wait()
    pal = "fps=12,scale=760:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=96[p];[b][p]paletteuse=dither=bayer:bayer_scale=4"
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", mp4, "-vf", pal, OUT], check=True)
    os.remove(mp4)
    # the recording is public: every frame must be our window (light form left, dark log right),
    # never what was behind it
    from PIL import Image, ImageSequence
    with Image.open(OUT) as gif:
        bad = [i for i, f in enumerate(ImageSequence.Iterator(gif))
               if not (sum(f.convert("RGB").getpixel((10, 10))) > 650 and sum(f.convert("RGB").getpixel((f.width - 10, f.height - 10))) < 120)]
    if bad:
        os.remove(OUT)
        raise SystemExit(f"frames {bad} do not show the demo window; {OUT} deleted")
    print(f"{OUT}: {os.path.getsize(OUT) // 1024} KB, every frame is the demo window")
