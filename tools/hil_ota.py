"""Hardware test of the firmware update over USB (SPEC 16 M12), with a person at the board.

    python tools/hil_ota.py [path/to/oh.exe] [--image firmware/build/open_hands.bin]
    python tools/hil_ota.py [path/to/oh.exe] --rollback firmware/build-rollback/open_hands.bin
    python tools/hil_ota.py [path/to/oh.exe] --install N     (only N installs in a row)

Default run, one update after another; each time the LED blinks white, the person:
  1. presses BOOT once            -> cancelled (the board disarms: hold BOOT 2 s to arm it again)
  2. presses BOOT twice quickly   -> installed, the board restarts, the host commits the image
  3. presses BOOT twice quickly   -> installed again (two OTA cycles in a row)
  4. holds BOOT for about 3 s     -> cancelled (holding is the arming gesture, not a confirmation)
--rollback: an image built with OPEN_HANDS_TEST_REJECT_KEYS (build.ps1 -BuildDir build-rollback
-ExtraDefaults <file with CONFIG_OPEN_HANDS_TEST_REJECT_KEYS=y>). BOOT twice -> the board restarts
into it, the host's check fails and nothing is committed; then the person presses RESET and the
board must come back with the previous image (KEYS works again: oh selftest passes).
"""
import json, os, re, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
args = [a for a in sys.argv[1:]]
EXE = args.pop(0) if args and args[0].endswith(".exe") else os.path.join(HERE, "..", "host", "target", "debug", "oh.exe")
def opt(name, default=None):
    return args[args.index(name) + 1] if name in args else default
IMAGE = opt("--image", os.path.join(HERE, "..", "firmware", "build", "open_hands.bin"))
ROLLBACK = opt("--rollback")
INSTALLS = int(opt("--install", "0"))
results = []

def check(name, ok, detail=""):
    results.append(ok)
    print(f"  {'ok  ' if ok else 'FAIL'}  {name}{('  ' + detail) if detail else ''}", flush=True)

def status():
    r = subprocess.run([EXE, "status"], capture_output=True, text=True, encoding="utf-8")
    try:
        return json.loads(r.stdout)
    except json.JSONDecodeError:
        return {}

def wait_armed(why):
    t0 = time.time()
    while time.time() - t0 < 180:
        d = status().get("device", {})
        if d.get("armed"):
            if time.time() - t0 > 1:
                print("  ...  armed: release BOOT, the image goes out in 3 s", flush=True)
                time.sleep(3)  # a press while the image is sent drops the transfer
            return True
        print(f"  ...  {why}: the board is disarmed, hold BOOT for 2 s", flush=True)
        time.sleep(3)
    return False

def update(image, prompt):
    print("\n>> sending the image: do not touch BOOT until the LED blinks white", flush=True)
    t0 = time.time()
    p = subprocess.Popen([EXE, "update-firmware", image], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8")
    sent_at = None
    for line in p.stderr:
        if "is on the board" in line and sent_at is None:
            sent_at = time.time()
            print(f"  ...  transfer {sent_at - t0:.1f} s; the LED blinks white now: {prompt}", flush=True)
    out = p.stdout.read()
    p.wait()
    m = re.search(r"\{.*\}", out, re.S)
    r = json.loads(m.group(0)) if m else {}
    # how long the board waited: a cancel comes within seconds, no gesture after 60 s
    r["waited_s"] = round(time.time() - sent_at, 1) if sent_at else None
    return r, (sent_at - t0) if sent_at else None

def cancelled_by_hand(r):
    return r.get("updated") is False and (r.get("waited_s") or 99) < 50

def main():
    if INSTALLS:
        for n in range(1, INSTALLS + 1):
            if not wait_armed("before the update"):
                return check("armed board", False)
            r, _ = update(IMAGE, "press BOOT TWICE quickly (install)")
            check(f"update {n} installed and committed", r.get("updated") is True, json.dumps(r)[:200])
    elif ROLLBACK:
        if not wait_armed("before the update"):
            return check("armed board", False)
        r, _ = update(ROLLBACK, "press BOOT TWICE quickly (the test image will fail its check)")
        check("the test image is not committed", r.get("error") == "update_check_failed", json.dumps(r)[:200])
        bad = status().get("device", {}).get("boot_id")  # the test image runs now
        print("\n>> press RESET on the board: it returns to the previous firmware", flush=True)
        t0, after = time.time(), {}
        while time.time() - t0 < 120 and not (after.get("boot_id") and after.get("boot_id") != bad):
            time.sleep(1)
            after = status().get("device", {})
        check("the board restarted after RESET", after.get("boot_id") not in (None, bad), f"boot_id {bad} -> {after.get('boot_id')}")
        wait_armed("after RESET")
        st = subprocess.run([EXE, "selftest"], capture_output=True, text=True, encoding="utf-8")
        passed = st.returncode == 0 and re.search(r"(^|\s)0 failed\s*$", st.stdout) is not None
        check("the previous image runs: oh selftest passes (KEYS works)", passed, st.stdout.strip().splitlines()[-1] if st.stdout else "")
    else:
        if not wait_armed("before the first update"):
            return check("armed board", False)
        r, t = update(IMAGE, "press BOOT ONCE (cancel)")
        check("a single press cancels", cancelled_by_hand(r), f"transfer {t:.1f} s, {json.dumps(r)[:200]}" if t else json.dumps(r)[:200])
        wait_armed("after the single press")
        for n in (1, 2):
            r, t = update(IMAGE, "press BOOT TWICE quickly (install)")
            check(f"update {n} installed and committed", r.get("updated") is True, json.dumps(r)[:200])
        r, _ = update(IMAGE, "HOLD BOOT for about 3 s (must not install)")
        check("holding BOOT cancels, does not install", cancelled_by_hand(r), json.dumps(r)[:200])
    print(f"\n{sum(results)} passed, {len(results) - sum(results)} failed")
    sys.exit(0 if all(results) else 1)

main()
