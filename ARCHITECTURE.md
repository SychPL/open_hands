# Architecture

This is the map for contributors: what the parts are, how a tool call travels through them, and
where to start for common changes. The full specification, with every limit, error code and the
reasons behind the decisions, is [SPEC.md](SPEC.md) (in Polish; section numbers are given below
as §n).

## The idea in one picture

```
+----------------------------- the PC the agent controls ------------------------------+
|  Claude Code         Claude Desktop        Codex / Cursor                             |
|     | stdio              | stdio               | stdio                                |
|  oh mcp               oh mcp                oh mcp          (one process per client) |
|  [LEADER]  <---------- named pipe \\.\pipe\open_hands-<random> -------+              |
|  device link, lease, guards, calibration, audit                        [clients]     |
|     |                                                                                 |
|     | USB CDC (a COM port, opened by the leader only)                                 |
+-----|---------------------------------------------------------------------------------+
      v
+--------------------+
| ESP32-S3 firmware  |  frame protocol -> one action slot -> HID reports
| watchdog, BOOT stop|
+--------------------+
      | USB HID on the same cable: mouse (absolute + relative), keyboard, media keys
      v
   Windows sees an ordinary mouse and keyboard
```

The agent never injects input with `SendInput`. Every movement, click and key press is a real
USB HID report from the board, which Windows treats as physical input. The host decides what the
agent may do with it: by default it refuses the lock screen, UAC prompts and administrator
windows (see Guards). The agent is stopped by the same things that stop a person: the board's
`BOOT` button, pulling the cable, or the user moving their own mouse.

## Firmware (`firmware/`)

ESP-IDF 6.1 with `esp_tinyusb`, C++17. The board enumerates as a composite device: a CDC-ACM
port (the control channel) and one HID interface with four report IDs (§5.2):

| ID | Collection | Used for |
|---|---|---|
| 1 | absolute mouse, no buttons | moving to a point |
| 2 | relative mouse with buttons, wheel, pan | clicks, drags, scrolling, relative moves |
| 3 | keyboard (6KRO) with LED output report | keys, typing; Caps Lock state comes back |
| 4 | consumer control | media keys |

Buttons live only in report 2, so Windows never sees one click twice (§5.2 explains why).

Three FreeRTOS tasks (§5.4), in `firmware/main/engine.cpp`:

- **rx_task** decodes frames from CDC and answers immediate commands (`HELLO`, `PING`,
  `STATUS`, `ABORT`, `RELEASE_ALL`); actions go to the action slot.
- **exec_task** is the only owner of the HID state and the only sender of reports. Every action
  can be cancelled between reports, and every cancel ends with the *neutral sequence*: all
  buttons, keys and media keys released.
- **safety_task** runs the session watchdog (no frame of the current session for `wd_ms`,
  default 1.5 s, while something is held or running), the max-hold timer (nothing stays pressed
  longer than `OPEN_HANDS_MAX_HOLD_MS`, default 30 s, Kconfig range 1-120 s), the `BOOT`
  emergency stop and the USB state. It never sends HID itself; it bumps the cancel generation
  and wakes exec_task.

Other safety paths (§5.4, §5.5): the CDC port closing (DTR drops) ends the session and releases
everything; after USB mount or resume the first report is always the neutral sequence; a task
watchdog (1 s) resets a hung firmware, and Windows releases everything on re-enumeration.

Arming: a short press of `BOOT` disarms the device and the host cannot arm it again. A person
arms it by holding `BOOT` for 2 s; a normal reset (power-on, `RESET` button, USB) also starts
armed (Kconfig `OPEN_HANDS_ARMED_ON_POWERON`), a crash reset (panic, watchdog, brownout) starts
disarmed. There is no status LED yet: SPEC §5.5 describes one, the firmware does not drive it.
`firmware/main/usb_hid.cpp` has the descriptors and the TinyUSB callbacks.

## Frame protocol (`firmware/components/protocol/`, `host/proto/`)

The same protocol is implemented twice: in C++ for the firmware (no ESP-IDF dependency, so it
is tested on a PC with sanitizers) and in Rust for the host. `testvectors/` is generated from
the Rust side and checked by both, so the two cannot drift apart (§6, §11).

- A frame is COBS-encoded and ends with `0x00`: version, type, session, sequence number,
  payload, CRC-16 (§6.1).
- Stop-and-wait: one action at a time. The firmware keeps one *action slot* per session, so a
  retransmitted action is answered from the slot instead of running twice (§6.2).
- `HELLO` starts a session and releases everything; frames of an old session are refused.
- Commands (§6.3): `MOVE_ABS`, `MOVE_REL`, `BUTTONS`, `CLICK`, `WHEEL`, `DRAG`, `KEYS`, `TAP`,
  `TYPE` (up to 48 keys per frame), `CONSUMER`. Every limit is checked on both sides.
- `host/proto/src/device.rs` is a firmware simulator; the host's dispatcher tests run against
  it in real time (`host/open-hands/src/sim.rs`, `dispatch_tests.rs`).

## Host (`host/open-hands/`, binary `oh`)

Rust, Windows only today. One binary is the MCP server (`oh mcp`, stdio) and the CLI.

**Leader election instead of a daemon (§7.3, `leader.rs`, `mcp.rs`).** An `oh mcp` process
elects at its first tool call that needs the device, not at start: it tries to open
`%LOCALAPPDATA%\open_hands\leader.lock` exclusively. The winner is the leader: it serves the
other processes over a named pipe with a random name, a DACL for the user's SID and a SID check
on the client side, and opens the COM port when the device is first needed. When the leader's
process exits, its clients see the pipe close and the next call elects again. There is no
background service.

**Dispatcher (`dispatch.rs`).** Every input tool needs a *lease* from `esp_control begin`, so
two agents cannot interleave their input; `esp_release_all` is always allowed. Calls with a
`request_id` are idempotent for 5 minutes. Input actions return a *receipt* (§8): the outcome,
and the fields that apply to that tool, e.g. the cursor before and after and the residual for
positional tools, the keys sent for `esp_type`, the windows in front and under the cursor. A
receipt confirms what the board sent and the PC's USB host received, not the effect in the
application; a reply lost on the way gives `outcome: uncertain`.

**Guards (`win.rs`, `dispatch.rs`, §7.3):**

| Guard | When | Result |
|---|---|---|
| the lock screen or a UAC prompt is the input desktop | before an action, between `TYPE` frames, and a desktop-switch hook during one | `secure_desktop` |
| an administrator window is in front | before an action, and a foreground hook during one | `elevated_foreground` |
| the user holds a key or button on another device | before an action (waits up to 500 ms) | `user_input_active` |
| the user moves their mouse or keyboard (Raw Input from another device) | during an action, and between calls while the agent holds a button | `user_interrupt` |
| the foreground window changes | during `esp_type`, and between the steps of an `esp_keys` sequence | `focus_changed` |

The first two are policies (`allow_secure_desktop`, `allow_elevated_foreground`, off by
default).

**Positioning (`screen.rs`, §7.4).** The host does not assume how Windows maps absolute HID
coordinates to the screen. It calibrates (a grid of absolute moves, read back with
`GetCursorPos`), then moves with correction and reports the residual. A click does not happen
when the cursor misses.

**Text (`keymap.rs`, §7.6).** `esp_type` maps every character to a key with `VkKeyScanExW` for
the keyboard layout of the window in front, verifies the mapping with `ToUnicodeEx` before
sending anything, compensates Caps Lock with Shift, and refuses characters the layout cannot
type. `esp_paste` (`clip.rs`, §7.7) pastes those through the clipboard; it is off unless
`paste_enabled = true`, and the text stays on the clipboard afterwards.

**Screenshots (`shot.rs`, §7.5)** are taken in the MCP front process, not in the leader, and
tools can take coordinates in screenshot pixels.

**Other files:** `mcp.rs` (tool definitions and descriptions), `device.rs` (the serial link:
HELLO, PING, retransmission, reconnect), `config.rs` (`config.toml` and `OPEN_HANDS_*`),
`audit.rs` (the audit log; with `redact_text = true`, the default, it keeps no typed text,
keys or task descriptions), `install.rs` (`oh install`: MCP client registration).

## How one tool call travels

1. The agent calls `esp_click {x, y, control_id}` on its `oh mcp` (stdio).
2. If that process is not the leader, it forwards the call over the named pipe.
3. The leader checks the lease and the guards, then positions the cursor (`MOVE_ABS`, read
   back with `GetCursorPos`, corrected up to twice). Before sending `CLICK` it checks that no
   hook reported an interruption and that the monitor layout is still the one it calibrated
   for; a cursor that missed means no click (`position_mismatch`).
4. The firmware's exec_task sends the HID reports; the answer comes back when the PC's USB host
   has received the last report. That is all the receipt can confirm: whether the application
   reacted, the agent checks on screen.
5. The leader writes the audit line and returns the receipt.

If the user moves the mouse at step 3 or 4, Raw Input sees a device that is not the board, the
leader sends `ABORT`, the firmware releases everything, and the agent gets `user_interrupt`.

## Threat model in short (§12)

Trusted: the user, their physical access, and all processes of the same Windows user. Untrusted:
what the model sends (every argument is validated) and what is on screen. Other Windows users
are kept out of the leader's pipe. Out of scope: malicious processes of the same user (they can
open the COM port anyway), physical attacks, malicious firmware, bot detection. A plugged-in
HID keyboard is BadUSB by definition; the README says so.

## Tests

| Layer | Where | Needs |
|---|---|---|
| protocol, Rust and C++ | `host/proto`, `firmware/components/protocol/test` | nothing (CI) |
| host unit and dispatcher tests on the simulator (the simulator does not move the real cursor, so positioning is covered only by hardware tests) | `host/open-hands/src` | a desktop session (CI) |
| firmware build | `firmware/` | ESP-IDF (CI) |
| hardware tests | `tools/hil_*.py`, `oh selftest` | the board, and nobody touching the mouse |
| guard tests with a person | `tools/hil_guards.py`, `tools/hil_uac_probe.py` | the board and you |

Hardware tests click and type only into their own window, `tools/hil_target.py`.

## Where to start

A non-trivial change (a tool, a protocol command, the guards, the installer) starts as a short
plan in SPEC §16 (goal, names, steps, tests); an issue or a draft pull request with that plan is
fine too, and the maintainer has it reviewed before code (`.specs/review/`).

- **A new MCP tool:** arguments as a `*Args` struct and a method in `dispatch.rs`, the tool
  entry in `mcp.rs`, a dispatcher test on the simulator, the tool in SPEC §8.
- **A new protocol command:** `host/proto/src/cmd.rs`, the simulator in
  `host/proto/src/device.rs`, `firmware/components/protocol/` and the action in
  `firmware/main/engine.cpp`; then regenerate the vectors from `host/`:
  `$env:UPDATE_VECTORS=1; cargo test -p open-hands-proto --test vectors` (PowerShell) or
  `UPDATE_VECTORS=1 cargo test -p open-hands-proto --test vectors` (sh).
- **Another board:** any ESP32-S3 with native USB works; check that its stop button is on the
  GPIO in Kconfig (`OPEN_HANDS_BOOT_GPIO`, default 0). Others with TinyUSB (ESP32-S2, RP2040)
  need the engine and the descriptors ported, while the protocol component is portable.
- **Linux or macOS host:** the Windows-specific parts are `win.rs` (cursor, windows, desktops,
  Raw Input, called from many places in `dispatch.rs`), `screen.rs` (monitor geometry),
  `keymap.rs`, `shot.rs`, `clip.rs`, the pipe in `leader.rs` and `install.rs`. The protocol and
  the device link are portable.

See [CONTRIBUTING.md](CONTRIBUTING.md) for the checks to run, and the issues labelled
`good first issue`.
