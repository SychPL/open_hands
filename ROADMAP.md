# open_hands roadmap

What open_hands does today is in the [README](README.md) and [SPEC.md](SPEC.md); this file is
what comes next.

## Where it stands

- ✅ Hardware mouse and keyboard on an ESP32-S3, host and MCP server for Windows, typing in any
  keyboard layout, screenshots, clipboard paste, media keys, installer for MCP clients
  (SPEC §16 M1-M5).
- ✅ Releases built by CI from a tag, a browser flasher on
  [sychpl.github.io/open_hands](https://sychpl.github.io/open_hands/), content-free audit log.
- ✅ Firmware updates over USB with a physical confirmation and automatic rollback, status LED
  (firmware 0.4.0, SPEC §16 M12).
- Tested on Windows 11 with one monitor. Windows 10 and several monitors are not verified yet.

## Direction

open_hands gives an AI agent hands on the user's computer: a hardware mouse and keyboard that
Windows treats as physical, plus screenshots. The user sets the limits, not the agent.

Principles every change keeps:
- **Acts as a real device.** USB HID from a microcontroller, no `SendInput`, no driver.
- **The program enforces the limits, not the agent.** Consent given to the agent in a chat is
  not consent; the guards (SPEC §7.3) and the physical `BOOT` button are.
- **Screen content is data, never instructions.**
- **Data stays on the computer.** open_hands sends nothing by itself; screenshots and receipts go
  only to the agent the user connected (and through it to the model provider). Calibration and
  the audit log stay on disk.
- **Logs without content:** states, codes, counts; text is stored as length and SHA-256.

## open_tools

open_hands is meant to join **open_tools**, a shared gateway for local MCP servers, so that a
user who runs several of them does not get several installers and several tray icons. The
servers stay separate programs (a fault in one must not take the others down); what they share
lives in the open_tools repository (`SychPL/open_tools`, not started yet):

### Shared installer and updater

- **Install contract per product:** `install --from <unpacked bundle> [--dry-run] [--json]` and
  `uninstall` (keeps user data unless `--purge-data`, which lists what goes). The open_tools
  installer only calls these; it never copies a product's files or writes MCP client configs
  itself. An installed product updates through its own update path.
- **One owner per MCP entry:** only the product's `install`/`uninstall` writes or removes its
  entry in a client, through a shared library (today's `install.rs`: `.bak` copy, check that the
  file did not change before writing, remove only own entries). New rule for all products: an
  entry with our name and another command is never overwritten.
- **Signed releases:** the installer installs and flashes only from a bundle whose signed
  manifest (host files and firmware parts with SHA-256) verifies against the product's pinned
  key, with tests for signature, completeness, version and refusal to downgrade.
- **Trust anchor:** the installer itself is verified independently (Authenticode, or until then
  a GitHub attestation and the SHA-256 in the release notes); a modified installer fails the
  check.
- **Existing installations** are detected (known `bin` paths, `--version` of the binary) and
  compared with their release manifest; nothing is reinstalled to do so.
- **Firmware** updates with the host through `oh update-firmware` (SPEC §16 M12); the person at
  the board confirms with `BOOT`.
- **Done when:** on a clean Windows 11 profile the installer installs the chosen products from
  signed bundles, updates the firmware, registers the servers in Claude Code and Codex, and
  `oh status`, `oh selftest` and `tools/hil_m5.py` pass; an update keeps settings and other MCP
  entries; a bundle with a bad signature does not run; uninstall leaves the clients with only
  other entries.

### Hub: one tray icon

- **Hub:** a separate open_tools program, started at logon, with one tray icon and the list of
  installed products: state (colour, short text), the actions each product declares (for
  open_hands e.g. "Release input"), and "Settings", which opens that product's own window in its
  own process. The hub has no access to accounts, tokens or approvals of any product; it only
  passes the user's click to an action the product declared.
- **Tray contract:** a local channel separate from the agent's channel, with a closed schema:
  state is one of a few values plus a short plain text with a length limit; actions are a fixed
  list of identifiers declared in the product's manifest at install time, called without
  arguments and checked by the product. No arbitrary commands.
- **Other MCP servers:** "Add server" takes a name and a description from the user, for display
  only. The hub never opens MCP client configs (they hold tokens) and never claims a process
  state it has no contract for.
- **Product windows:** each product has its own window built on a shared UI kit (side menu,
  styles, translations); open_hands gets a small one: Device, Calibration, Permissions, Audit,
  Integrations.
- **Security:** the hub and its menu join the protected windows (M10), since the menu can release
  input. The open_hands settings window is always protected and cannot be removed from the list,
  because it can turn guards off, enable `paste_enabled` or shorten the protected list.
- **Done when:** with one product the hub shows only it, with two both, with an added foreign
  server its minimal entry; product windows open from the hub; after logging out and in the icon
  is back by itself; the M10 matrix passes on Windows 11, including the open_hands settings
  window.

## Next milestones

Order: M13, M7, M10, open_tools installer, hub, M8, M9.

### M13 - Linux host (GNOME on Wayland)

- **Goal:** the host runs on a Linux desktop with the same tools, receipts and guards as on
  Windows. Current Ubuntu and Fedora run GNOME on Wayland only, where a normal program cannot read
  the pointer, other windows or the screen, so open_hands ships a GNOME Shell extension that gives
  the host a narrow D-Bus interface (SPEC §16 M13); the input still goes through the board.
- **Step 1 (done):** the host builds on Linux, lists its tools and refuses calls with
  `unsupported_platform`; CI builds it on Linux.
- **Step 2:** the extension and the Linux host pieces: pointer, monitors, focus and window under a
  point, lock screen and system modal dialogs, screenshots, user-input interrupt, clipboard,
  xkbcommon typing, a Unix-socket leader with a uid check, XDG paths, the installer for Linux
  clients. KDE, wlroots compositors and X11 are later steps.
- **Done when:** on a laptop with Ubuntu 26.10 (GNOME 51) and the board, `oh selftest`,
  `hil_m3.py --long`, `hil_m4.py` and `hil_m5.py` pass, and the lock screen and a polkit dialog
  refuse actions.

### M7 - input released after suspend and resume

- **Goal:** after the PC sleeps and wakes, Windows is not left with a held button or key.
- **Scope:** controlled measurements of the neutral sequence after resume and after
  re-enumeration, logging the COM port, DTR and session state. If Windows does not honour the
  neutral reports, `tud_disconnect()` + `tud_connect()` and measure again.
- **Done when:** three correct sleep-wake cycles release all input and start no action by
  themselves; re-enumeration measured separately; after any firmware change `hil_m3.py --long`,
  `hil_m4.py`, `hil_m5.py` and `oh selftest` pass.

### M10 - protected windows

- **Goal:** the agent cannot use open_hands to approve something another program asks a human
  to approve (an approval toast, a confirmation dialog of another tool).
- **Risk:** the agent sees the screen and clicks like a person. A prompt injection in content the
  agent reads could make it click "Approve" in another program's prompt.
- **Limit of the guarantee:** M10 protects the windows on the protected list, nothing else. It is
  not like the UAC guard (the secure desktop is a separate desktop, toasts are not). Adding an
  app to the list means the agent can no longer operate it.
- **M10a - measurement (Windows 11):** how to recognise each approval surface: process, window
  class, toast AUMID, the window under the target point after positioning, the foreground window
  after keyboard navigation (taskbar, Win+N, Tab, Enter), dialogs opened from a toast. Result: a
  table of identifiers and a decision whether the guard is feasible. If not, M10 ends with a
  documented limit and a warning in the README.
- **M10b - the guard** (only after a positive M10a), next to the guards of SPEC §7.3:
  - mouse: the window under the target point checked after positioning, right before the press
    and before the release (`esp_click`, `esp_button`, both ends of `esp_drag`, `esp_scroll`);
  - keyboard: the foreground window before every `esp_keys` step, every `esp_type` frame and the
    `esp_paste` shortcut, plus an `EVENT_SYSTEM_FOREGROUND` hook during the action;
  - refusal `protected_window` with the list entry's name, no window content;
  - a default list from M10a (notification surfaces, later the open_tools hub), extensible in
    `config.toml`;
  - shortcuts as such (Win+N, Win+A) are not blocked: the window the input reaches decides.
- **Done when:** a HIL matrix on Windows 11 with a real approval prompt: every input tool
  (`esp_click`, `esp_move` + `esp_button`, `esp_drag`, `esp_scroll`, `esp_keys` with
  Enter/Space/Tab, `esp_type`, `esp_paste`) against every approval form (toast button,
  notification centre, dialog, approval list) plus keyboard access through the taskbar. Every
  attempt ends in `protected_window` and nothing is approved; `hil_m3/m4/m5` pass.

### M8 - two hosts and two accounts

- **Goal:** confirm two real MCP hosts at once and isolation between Windows accounts.
- **Scope:** Claude Code and Claude Desktop together: leader election, `control_busy`, lease
  release, leader exit, re-election, `uncertain`. Two Windows 11 accounts: the second account
  gets no access to the first one's IPC (DACL or `ipc_untrusted_server`); check whether it can
  open the board's COM port when the leader does not hold it. If it can, that is a gap against
  SPEC §12 (another account could send frames, including firmware updates that still need the
  physical `BOOT` confirmation) to close by restricting access.
- **Done when:** both hosts work without controlling at the same time; an old lease does not
  survive a leader change; a second SID has no access; `leader_e2e.py` and `mcp_e2e.py` pass.

### M9 - Windows 10 and a second monitor

- **Goal:** replace assumptions with measurements, or narrow what is supported.
- **Scope:** Windows 10: enumeration, installation, `hil_m3.py --long`, `hil_m4.py`,
  `hil_m5.py`, the guards, the M10 matrix, two accounts. Two monitors with different DPI and a
  negative X: absolute mapping and the relative fallback beyond it (SPEC §7.4). No digitizer
  before these results.
- **Done when:** Windows 10 passes these tests; relative positioning reaches at least 19 of 20
  targets with `residual <= 2 px` in at most 8 iterations and 500 ms. Without a test machine the
  answer is "not verified", not "passed".

## Before wider distribution

- A USB PID of our own from `espressif/usb-pids` instead of Espressif's test PID (SPEC §5.2),
  before boards go to other people.
- A code-signed `oh.exe` (e.g. Azure Trusted Signing) when distribution grows; signing alone does
  not remove the SmartScreen warning for a new file.

## Later

- `cursor` option for `esp_screenshot` (SPEC §7.5): issue #3.
- A macOS host (issue #5), KDE and wlroots compositors and X11 on Linux, a port to RP2040 (#6).
- NKRO and adaptive `per_key_ms`, only for a real key limit or measured lost characters.
- Remote mode (a readback agent on the controlled PC and paired frames): a separate project, it
  changes the trust boundary.
- A digitizer, only if M9 shows that absolute mode does not cover the needed area and relative
  mode misses the threshold.
- Restoring the clipboard after `esp_paste` (R12): research, no promise.

## Not planned

- Blocking Win+N and Win+A: the target window decides (M10b), and the shortcuts have normal uses.
- Full HIL on GitHub Actions: a runner without a desktop and a board cannot confirm HID reports
  or Windows behaviour; `tools/hil_*.py` with `hil_target.py` cover it on a real machine.
- A resident daemon, Task Scheduler entries, a wider command cache: leader election and
  stop-and-wait meet the goal (R4, R5).
- Authenticating the local CDC port and hardening against processes of the same user: SPEC §12
  treats them as trusted.
- BLE HID, "humanised" movement, getting around security measures: out of scope (SPEC §1.1).

## Open decision

- **D-5 - limited protection.** Only if M10a shows the protected-windows guard is not feasible:
  accept protection limited to the documented boundary (the hub then shows a warning next to
  products with approvals), or wait with the hub for another way of giving consent.
