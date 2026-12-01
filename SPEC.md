# open_hands - hardware mouse and keyboard for AI agents (ESP32-S3)

**Prior art:** [SonicloudTech/mouse-mcp](https://github.com/SonicloudTech/mouse-mcp) (uMouse MCP, shared-v2)

---

## 0. Key decisions

| # | Decision | Reason |
|---|---|---|
| D1 | One control transport: **CDC on the same PC**. UART0 is for flashing and logs. A remote mode (the board controlled from another PC, with a readback agent on the controlled PC) would be a separate project (ROADMAP). | Two transports would have no common owner of the input. A controlling PC elsewhere cannot apply the secure desktop policy or see a desktop switch on the controlled PC. |
| D2 | The firmware has a **session**: `HELLO` creates a new one, interrupts the current action and releases the input. Frames of an old session get `STALE_SESSION` and do not refresh the watchdog. `boot_id` detects a firmware restart. | Only the heartbeat of the one controlling session may keep held input alive. A retransmission must not run an action twice, also across a firmware restart. |
| D3 | **Stop-and-wait:** at most one action in progress per session. Instead of an action queue and a cache of past `seq` values there is one slot `{seq, payload crc, state, result}` with the state `IN_PROGRESS`. | A `seq` cache can be evicted (e.g. by `PING` frames) and has no "in progress" state, so a retransmission could run an action twice. |
| D4 | `exec_task` is the **only owner of HID**. All cancel paths only increment `cancel_gen` and wake the executor. When the neutral report cannot be sent, the device disarms (`FAULT`). A task watchdog (TWDT) covers the tasks. | A release sent from another task could lose a race with the executor or with USB and leave input held. |
| D5 | **Buttons, wheel and pan only in the relative report (ID 2).** The absolute report (ID 1) carries only X/Y. This removes double edges and the cursor "teleport". | Windows keeps a separate button state for each Mouse collection (§5.2). |
| D6 | **An explicit lease for every input action** (as in uMouse). It expires after 300 s idle, never during an action. `esp_release_all` interrupts the action but does not take the lease away. | An implicit lease does not guarantee exclusivity, and a lease must not expire in the middle of an action. |
| D7 | IPC through a **named pipe with a random name** (DACL for the user only, server SID check), not TCP and a token file. Only the user profile knows the name. Processes of the same user are trusted (§12). | A token file does not protect against a process of the same user, and a TCP port can be squatted by another process. |
| D8 | **No background daemon.** The `oh mcp` process that takes the exclusive lock file in the user profile becomes the leader (device + dispatcher in that process); the others are clients. No Job Objects, MSIX or Task Scheduler. | A daemon auto-started by an MCP client can be killed together with the client's job. Leader election needs no auto-start. |
| D9 | MCP through **`rmcp`** (exact version pinned) + `schemars` for the tool schemas. `notifications/cancelled` → `ABORT`. | A hand-written MCP implementation is an unnecessary risk. |
| D10 | The tools are split into `esp_move/click/drag/scroll/button`, each with required fields. `screenshot_id` carries `display_generation`, and a stale screenshot is rejected. A click with `x,y` does not click when the cursor did not land within the tolerance. | One tool with many optional parameters is ambiguous. A screenshot taken before a monitor layout change maps to wrong coordinates. |
| D11 | `esp_type` maps characters through the **Windows layout API** (`VkKeyScanExW` + verification with `ToUnicodeEx`), not hand-made US/PL tables. Caps Lock is compensated with Shift only after verification. Paste is a separate tool (`esp_paste`, D18). | Hand-made tables cover only the layouts written into them. Caps Lock is never toggled (§14 Q5). |
| D12 | Guards in the host: a desktop switch (`EVENT_SYSTEM_DESKTOPSWITCH`), a change of the foreground window during `type` or a sequence, physical input of the user from another device (Raw Input). Each of them ends with `ABORT`. | The firmware cannot see the screen. A long `TYPE` could go on into the lock screen, a UAC prompt or another window, and the user must be able to take over at any time. |
| D13 | Calibration on a 3×3 grid + the extremes. 0 px is a hardware-test target, not a guarantee. A receipt always gives `residual` and `reachable_rect`. | How Windows maps absolute coordinates is not known in advance; a few calibration points cannot prove 0 px on every setup. |
| D14 | Firmware on **ESP-IDF + `esp_tinyusb`** (pinned versions, §5.1), not Arduino. The protocol is preceded by the **S0 spike** on hardware. | The composite device has to be proven on hardware before the protocol depends on it. IDF gives the USB callbacks, TWDT and reset reasons natively (§5.1). |
| D15 | BOOT is a "firmware emergency stop". After a reset caused by a fault (panic/WDT/brownout) the device starts disarmed; after power-on it starts armed. | BOOT is read by the firmware, so it is not an independent hardware cut-off (that is pulling the cable). A board that crashed must not come back armed. |
| D16 | Windows only. Linux/macOS hosts and a remote transport are later work (ROADMAP). | A narrow scope: the hardware first, then movement, clicks, keys, the explicit lease and safety. |
| D17 | The receipt has `outcome: uncertain`, `steps_done` and `device{boot_id, session, seq}`. When the epoch is lost, the host never repeats an action automatically. | Accepting a frame and delivering the HID reports are different things. After a firmware restart or a leader change the host cannot know whether the action ran. |
| D18 | M5 adds three things to the core: clipboard paste (`esp_paste`, opt-in, the clipboard is not restored), media keys (`esp_media`, Consumer Control report) and the MCP client installer (`oh install`). | Paste covers the characters `esp_type` cannot type (§7.7); media keys need the Consumer Control report (§5.2); the installer registers `oh` in the MCP clients (§9.1). |

Rejected and modified alternatives are in the decision register (§15).

---

## 1. Goal

An MCP server that gives an AI agent a **real USB HID input device** (mouse + keyboard), built from a cheap ESP32-S3 board, with a PC-side application in Rust. It does what uMouse does: movement, click, scroll, drag, keyboard, exclusive tasks, and one device shared by several MCP hosts. It avoids uMouse's main weaknesses (§2).

**Platform:** Windows 10/11 x64, with the board plugged into the same PC the agent runs on.

### 1.1 Non-goals

- Voice dictation. A hook for it is described in §13.
- BLE HID. Only ESP32-S3 is supported.
- Verifying the effect in the application. A receipt confirms that the HID reports reached the USB host, not their effect. `esp_screenshot` is for verification.
- Bypassing protections (anti-cheat, proctoring, CAPTCHA). There is no "humanization" of movement either.
- Remote mode (control from another PC over UART) and Linux/macOS hosts: later work (ROADMAP).
- Exactly-once execution after a firmware restart or a leader change. Such a case ends with `outcome: uncertain` (§6.5).

---

## 2. Prior art: uMouse

### 2.1 uMouse architecture (shared-v2, from its sources)

```
model → MCP host (stdio) → connector → shared daemon (Node, :47192, Streamable HTTP + bearer)
      → C++ worker (sdk-host, closed uMouse SDK DLLs) → USB HID vendor report 0xF0/0xF1
      → mouse firmware → standard HID mouse/keyboard report → Windows
```

- **Commands to the device:** 12-byte frames `03 F0` (mouse: `buttons, dx, dy, wheel`, int8) and `03 F1` (boot keyboard: `modifiers, 6×usage`). Rolling seq 0x01-0xFF. ACK with the frame `0A 17 81 <len> <flag> <seq> <status>`; the SDK does not pair ACKs, the host does.
- **Relative movement only.** The cursor reaches the target through a closed loop: send dx/dy → `GetCursorPos` → correct. An 11-bucket gain curve learned online, seeded from `SPI_GETMOUSE`/`SPI_GETMOUSESPEED`, decay after 60 s, a `precision: high` mode (≤1 px), nominally 2 frames (~356 ms) per move.
- **The firmware ignores moves of ≤2 counts**, so the smallest correction is 3 counts, plus a `position_below_device_resolution` timeout.
- **Button verification:** Raw Input / `GetAsyncKeyState` count the down/up edges.
- **Exclusivity:** `umouse_control begin/end` gives a `control_id`, which is attached to every action. The lease is per connection and cleaned up on disconnect.
- **Safety:** on the locked screen / UAC / secure desktop actions are refused. Stuck keys are the host's responsibility ("firmware watchdog: to be confirmed"). `effectConfirmed=false` always.
- **uMouse roadmap (not done):** micro-corrections of 1-2 counts, scroll ACK, an absolute positioning mode.

### 2.2 How open_hands compares

| Area | uMouse | open_hands |
|---|---|---|
| Positioning | relative + learned curve, 2+ frames | **absolute HID (0..32767)**: one frame, no Windows pointer ballistics; calibration + verification with the cursor; a point outside the absolute reach is refused (`out_of_bounds`) |
| Precision | ≤4 px standard, ≤1 px high | hardware-test target: 0 px within the absolute reach; the receipt always gives the achieved `residual` |
| Stuck keys | the host's responsibility | **watchdog in the firmware** + max hold + TWDT + neutral report after USB resume |
| Emergency interrupt | no hardware one | **firmware emergency stop** (BOOT) + LED; interrupt when the user physically moves the mouse |
| Click/double-click/drag timing | by the host over USB, with jitter | executed in the firmware |
| ACK | rolling 8-bit seq, paired by the host | session + 16-bit seq, CRC16, stop-and-wait, `IN_PROGRESS`, retransmission dedupe |
| Scroll | no ACK, vertical only | ACK, vertical + horizontal (AC Pan) |
| Keyboard | raw HID frames | `esp_type` through the OS layout API (any layout, without dead keys), shortcuts by name |
| Verification | "look for yourself" | `esp_screenshot` with coordinate mapping screenshot↔screen |
| Code | MIT + closed DLLs | 100% open |
| Hardware | a dedicated mouse | ESP32-S3 DevKitC-1 (~30 PLN) |
| Runtime | Node 22 + VC runtime + daemon | one `.exe` file, no background process |

---

## 3. Hardware

- **Reference board:** ESP32-S3-DevKitC-1 (N8R2 or similar):
  - `USB` (native OTG, GPIO19/20) → **the controlled computer**: HID + CDC (control channel),
  - `UART` (CP210x/CH343 bridge on UART0) → flashing and the debug log.
- TinyUSB takes over the PHY of the native port, so USB-Serial-JTAG is gone. The first flashing goes through the `UART` port or in download mode (BOOT + RESET); after that the firmware updates itself over the same USB cable (`oh update-firmware`, §16 M12).
- **Emergency stop:** the `BOOT` button (GPIO0, active low, pull-up). It is a firmware function, not a hardware cut-off. The hardware cut-off is pulling the `USB` cable (README).
- **LED:** a WS2812 driven on every GPIO of Kconfig `OPEN_HANDS_LED_GPIOS`, by default 48, 38 and 21 (DevKitC-1 v1.0, DevKitC-1 v1.1, ESP32-S3-Zero).
- Other S3 boards with native USB work unchanged, only without the UART log.
- **ESP32-S3-Zero** (Waveshare and clones, ESP32-S3FH4R2): one USB-C connected to the native USB, BOOT and RESET buttons, WS2812 on GPIO21. The first flashing goes through the native port (USB-Serial-JTAG in ROM). Once the open_hands firmware has taken over USB, the next flashing needs download mode: hold BOOT, press RESET (or plug in the cable with BOOT held). The log is only on UART0 on the pins (TX = GPIO43), with an external USB-UART adapter.

---

## 4. Architecture

```
┌──────────────────────────── PC (controlling = controlled) ─────────────────────────────┐
│ Claude Desktop        Claude Code         Cursor                                       │
│     │ stdio              │ stdio             │ stdio                                   │
│ oh mcp                oh mcp              oh mcp                                       │
│ [LEADER: device,       [client]           [client]                                     │
│  dispatcher, lease,      │                   │                                         │
│  calibration, audit] ◄───┴─── named pipe ────┘   \\.\pipe\open_hands-<128 random bits> │
│     │                                                                                  │
│     │ USB CDC (COMx, leader only)                                                      │
└─────┼──────────────────────────────────────────────────────────────────────────────────┘
┌─────▼─────────────┐
│ ESP32-S3 fw       │ rx_task → action slot → exec_task (the only owner of HID)
│ session, watchdog │ safety_task: watchdog, max hold, BOOT, LED, TWDT
└─────┬─────────────┘
      │ USB HID (the same cable, composite)
      ▼ Windows
```

- The leader serves its own stdio client through the same path as the clients from the pipe (a shared dispatcher).
- Readback (cursor, screenshots, foreground window, layout, desktop) is done by the leader. This is always the same PC the HID is plugged into.

---

## 5. Firmware (ESP32-S3)

### 5.1 Stack

- **ESP-IDF 6.1** + the **`espressif/esp_tinyusb` 2.x** component (API `TINYUSB_DEFAULT_CONFIG`, `tinyusb_cdcacm_init`). The exact versions are pinned by `dependencies.lock` from the S0 spike. Local build: CMake + Ninja with the ESP-IDF installed by PlatformIO (`spike/build.ps1`). CI: the `espressif/idf:v6.1` image.
- Rationale: the spec relies on `tud_hid_ready()`, `tud_hid_report_complete_cb`, `tud_hid_set_report_cb`, the suspend/resume/mount callbacks, TWDT and `esp_reset_reason()`. In IDF all of these are native, without the Arduino layer and its own USB task.
- Language: C++17. The `components/protocol` component (COBS, CRC, parsing, validation) **does not depend on IDF** and compiles with g++ on the host (§11).

### 5.2 USB device (composite)

- VID/PID: `0x303A` / an Espressif test PID for the prototype; the target is a PID from [espressif/usb-pids](https://github.com/espressif/usb-pids). Product `open_hands`, serial = MAC (hex).
- **Every change of the descriptors raises `bcdDevice`**, because Windows caches the device configuration.
- Interfaces: **CDC-ACM** (control) + **one HID interface** with report IDs (1 IN endpoint, an optional OUT for the LEDs; the number of endpoints is settled in S0).

| Report ID | Collection | Contents |
|---|---|---|
| 1 | Mouse (absolute) | X/Y **absolute** 16-bit, logical `0..32767`. **No buttons** (variant A). If Windows does not accept a collection without buttons, variant B: 5 buttons always `0` + padding. |
| 2 | Mouse (relative) | 5 buttons (bits) + 3 bits padding, X/Y int16 relative `-32767..32767`, wheel int8, AC Pan int8 |
| 3 | Keyboard | modifiers (8 bit), reserved, 6× usage (6KRO); LED output report (Num/Caps/Scroll/Compose/Kana) with ID 3 |
| 4 | Consumer Control | one 16-bit usage array, logical and usage `0..0x3FF`; `0` = nothing pressed |

- **Why buttons are only in ID 2:** Windows exposes each Mouse collection as a separate device and counts button edges separately for each of them. Buttons reported in both collections would give a double `down`/`up` (e.g. a false double-click). The abs report always carries a position, so changing the buttons through ID 1 after a relative move would move the cursor back to the old abs position. So a click = `MOVE_ABS` (ID 1), then the buttons in report ID 2 with `dx=dy=0`.
- The exact descriptor bytes come from S0 and are stored in `testvectors/hid_descriptor.hex`. The firmware has a test that its descriptor is identical to them.
- The keyboard LED state from the output report goes into `STATUS` and `EVT_KBD_LEDS`. S0 checks whether Windows sends the LED state right after enumeration. The firmware sets bit 7 in `kbd_leds` once an LED report has arrived since mount (a USB disconnect clears it); bits 0-4 are the LEDs. Until the firmware has received an LED report, the Caps state is unknown and `esp_type` returns `caps_state_unknown` (hint: ask the user to press Caps Lock twice). `GetKeyState` is not a fallback, because in the leader's background thread it can be stale.
- A composite device with report IDs does not work in boot protocol mode (BIOS/UEFI/some KVMs). This is a deliberate limitation.

### 5.3 Transport

- **CDC** only. UART0 is only the log (`ESP_LOG`) and flashing.
- The protocol (session in the header, §6.1) is ready for a second transport. Then a `HELLO` from the other transport takes over the session atomically (cancel + neutral + new session).

### 5.4 Execution model (FreeRTOS)

- **rx_task:** CDC bytes → COBS decoder (260 B buffer; on overflow, bytes are dropped up to the next `0x00`) → validation (version, length, CRC, session; a CRC, version or frame length error → the frame is silently dropped) → dispatch.
  - **Immediate** commands in rx_task: `HELLO`, `PING`, `STATUS`, `ABORT`, `RELEASE_ALL`. They do not touch the action slot. `HELLO` answers only after the neutral is confirmed (like `ABORT`), so an action of the new session cannot get ahead of releasing the old session's state.
  - **Action** commands → the slot rules (§6.2). An action accepted for execution wakes `exec_task`.
- **exec_task: the only owner of the HID state and the only sender of reports.**
  - Before each report it checks `cancel_gen` and waits for `tud_hid_ready()` for at most 20 ms, checking `cancel_gen` meanwhile.
  - The intervals are `xTaskNotifyWait` with a timeout, not `vTaskDelay`, so a cancel wakes the executor immediately.
  - After a cancel it sends the **neutral sequence**: report 2 with `buttons=0, dx=dy=wheel=pan=0`, an empty report 3, report 4 with usage `0`. Then it ends the action with the status `ABORTED` and a reason.
  - The result of an action goes into the slot only when the action's `session` is still the current one. An executor that finishes an action of an old session after a new `HELLO` does not overwrite the empty slot of the new session.
  - `OK` for an action means that the last report of the action got `tud_hid_report_complete_cb`, i.e. the USB host received it. It does not mean that the OS or the application processed it.
- **safety_task** (10 ms tick): watchdog, max hold, BOOT (30 ms debounce), LED, USB state. **It never sends HID.** It increments `cancel_gen` with a reason and wakes `exec_task`.
- **`release_all`** = `cancel_gen++` + a request for the neutral sequence. `ABORT` and `RELEASE_ALL` answer only after `exec_task` confirms that the neutral was sent, or after 100 ms with the status `FAULT`.
- **Neutral failure:** when the neutral sequence cannot be sent within 100 ms while USB is mounted, the device disarms and sends `EVT_FAULT`, and the LED blinks red.
- **USB mount/resume:** the first report sent is always the neutral sequence.
- **TWDT** (1 s) covers `exec_task`, `safety_task` and `rx_task`. Panic → reset → USB re-enumeration, on which Windows releases all buttons and keys of the device.

### 5.5 Safety semantics (firmware)

| Mechanism | Behaviour |
|---|---|
| **Session** | `HELLO` creates a new session (`session_id` u16, random start after boot, then +1), cancels the action, clears the slot and does `release_all`. Frames with another session get `STALE_SESSION` and **do not refresh the watchdog**. |
| **Watchdog** | No valid frame of the current session for `wd_ms` (range 500-10000, default 1500, set in `HELLO`) while something is held **or** an action is in progress → cancel + `release_all` + `EVT_WATCHDOG`. The host pings also during an action. |
| **Max hold** | State left by `BUTTONS`/`KEYS`/`DRAG` held for ≥ `max_hold_ms` (default 30 s, counted from the oldest held input) → `release_all`, `EVT_MAX_HOLD`. It also works during another action: that action ends with `ABORTED` (reason 4). Compound actions (`CLICK`, `DRAG`, `TAP`, `TYPE`) have their own bounded times (§5.6). |
| **Emergency stop (BOOT)** | A short press → cancel + `release_all` + **disarm**. While disarmed, every action gets `DISARMED`. Arming is **only physical**: hold BOOT for 2 s. The host cannot arm the device. |
| **State after start** | `esp_reset_reason()` = `POWERON`/`EXT` (RESET button)/`SW`/`USB` → armed (Kconfig `OPEN_HANDS_ARMED_ON_POWERON`, default yes). Any other reason (`PANIC`, `INT_WDT`, `TASK_WDT`, `WDT`, `BROWNOUT`, ...) → **disarmed**, LED red, `reset_reason` in `HELLO`/`STATUS`. |
| **USB suspend/reset/unmount** | the action in progress is cancelled; its result (`ABORTED`, reason 5, with `done` for `TYPE`) **stays in the slot**, so a retransmission after resume gets this result with `DUPLICATE` instead of running the action again. After resume/mount, the neutral comes first. |
| **DTR drops (CDC port closed)** | like the watchdog, immediately; the session is invalidated (a new `HELLO` is needed). |
| **Ordering** | one action at a time (stop-and-wait); `ABORT` interrupts the current one. |
| **Firmware hang** | TWDT → reset → re-enumeration. The last line of defence is pulling the cable (README). |

LED: green = armed + session active, yellow = armed without a session, red = disarmed, blinking red = `FAULT`, blue flash = action, purple flash = watchdog/max hold.

### 5.6 Action execution (firmware)

| Action | Reports | Limits (out of range → `BAD_ARGS`) |
|---|---|---|
| `MOVE_ABS(x,y)` | one ID 1 report; **(0,0) is sent as (1,0)**, because Windows ignores an abs report of exactly (0,0) (measured in S0) | `x,y ≤ 32767` |
| `MOVE_REL(dx,dy)` int16 | ID 2 reports with the current buttons, `rel_chunk` (127) counts at a time, every `report_interval_ms` (8 ms) | `abs(dx), abs(dy) ≤ 32767` |
| `BUTTONS(mask)` | ID 2 report, `dx=dy=0` | `mask ≤ 0x1F`; subject to max hold |
| `CLICK(btn,count,hold,gap)` | ID 2 down/up | `count 1..3`, `hold_ms 1..2000` (default 40), `gap_ms 1..2000` (default 80) |
| `DRAG(btn,x0,y0,x1,y1,steps,dur,pre,post)` | ID 1 start, ID 2 down, `pre`, `steps`× ID 1, `post`. **The button stays pressed**; the host releases it with `BUTTONS` after verifying the position (§8). | `steps 1..1000`, `duration_ms ≤ 10000`, `pre/post ≤ 2000`; after it ends, subject to max hold |
| `WHEEL(v,h,count,interval)` | `count` ID 2 reports | `count 1..50`, `interval_ms 1..1000` |
| `KEYS(mods,keys[6])` | ID 3 | subject to max hold |
| `TAP(mods,key,hold)` | ID 3 down/up | `hold_ms 1..2000` |
| `TYPE(per_key_ms, n×(mods,key))` | each pair: down → `per_key/2` → up → `per_key/2`; a repeated key always has an "up" in between | `n 1..48`, `per_key_ms 2..200` |
| `CONSUMER(usage,count,hold)` | `count`× (ID 4 usage → `hold` → ID 4 `0` → `hold`); always ends with the key released | `usage 1..0x3FF`, `count 1..50`, `hold_ms 1..2000` |

`TYPE` returns `done` (how many pairs were executed), also with `ABORTED`.

**Conflicts with held state (→ `BAD_ARGS`, nothing is sent):** `CLICK` or `DRAG` with a button that is already in `buttons_held`; `TAP` or `TYPE` while the keyboard has state set by `KEYS`. A click with another button while one is held (e.g. left held, right click) is allowed.

---

## 6. Host ↔ firmware frame protocol

### 6.1 Framing

- Frame: **COBS** + a `0x00` byte. Max decoded size: 256 B. Max encoded size: 259 B + `0x00` = 260 B.
- Decoded layout (little-endian):

```
off  size  field
0    1     ver      = 0x02
1    1     type     (cmd for requests; 0x80|cmd for replies; 0xE0.. events)
2    2     session  u16 (0 in a HELLO request; otherwise the current session from the HELLO reply)
4    2     seq      u16 (host: 1..65535, +1 per request, wraps around skipping 0; events: 0)
6    n     payload
6+n  2     crc16    CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF) over bytes 0..6+n-1
```

- Bad CRC, unknown `ver`, frame shorter than 8 B → **silent drop** (no reply, because `seq` and `session` cannot be trusted). The host detects this by timeout and retransmits.
- Unknown `type` → `UNKNOWN_CMD`. A payload length other than the required one (§6.3; `TYPE`: `3 + 2n`) → `BAD_ARGS`.
- **Action `seq`:** when it assigns a number to a new action, the host skips the `seq` of the last action of this session (the counter wraps after ~65 thousand `PING`s in a long session), so a new action never lands in an old slot.
- **Ordering:** the transport (CDC) delivers bytes in order. The host retransmits an action only until it has a reply to it. A late copy of action A therefore arrives before action B and lands in A's slot (`DUPLICATE`; the host discards the reply).

### 6.2 Reply and action slot

`type = 0x80|cmd`, payload: `status u8, flags u8` (b0 = `DUPLICATE`) + the command's data.

| status | name | meaning |
|---|---|---|
| 0x00 | OK | done (for actions: the last report was received by the USB host) |
| 0x02 | IN_PROGRESS | retransmission of an action that is still running; the result comes in a separate reply |
| 0x10 | BUSY | another action (another `seq`) is running |
| 0x11 | DISARMED | emergency stop active |
| 0x12 | ABORTED | interrupted; data: `reason u8` (1 ABORT, 2 BOOT, 3 watchdog, 4 max hold, 5 USB, 6 new session/DTR) |
| 0x13 | BAD_ARGS | parameters or length out of range |
| 0x14 | UNKNOWN_CMD | |
| 0x16 | USB_NOT_READY | HID not mounted or suspended |
| 0x18 | STALE_SESSION | `session` ≠ the current one |
| 0x19 | SEQ_REUSE | same `seq` as the last action, but a different payload CRC |
| 0x1A | FAULT | the neutral sequence could not be sent; the device is disarmed |

**Slot rules** (one action per session; `crc_p` = CRC16 of the payload):

| Incoming action | Slot empty / finished with another `seq` | Slot: same `seq`, same `crc_p` | Slot: same `seq`, different `crc_p` |
|---|---|---|---|
| an action is running | `BUSY` (when another `seq`) | `IN_PROGRESS` | `SEQ_REUSE` |
| no action running | execute, store `{seq, crc_p}` | stored result + `DUPLICATE` | `SEQ_REUSE` |

**Only** a new `HELLO` (a new session) clears the slot. Every other interruption (ABORT, BOOT, watchdog, max hold, USB) stores an `ABORTED` result with the reason in the slot. Invalidating the session (DTR, a new `HELLO`) makes frames of the old session get `STALE_SESSION`. Immediate commands do not change the slot, so `PING` cannot push a result out. Without a new `HELLO`, an action with a given `seq` therefore runs at most once.

### 6.3 Commands

| cmd | name | request payload (B) | reply data (after `status, flags`) |
|---|---|---|---|
| 0x01 | HELLO | `proto_min u8, proto_max u8, wd_ms u16, flags u8` (5) | `proto u8, fw u8×3, caps u32, mac[6], max_payload u16, armed u8, boot_id u32, session u16, reset_reason u8` |
| 0x02 | PING | - (0) | `uptime_ms u32` |
| 0x03 | STATUS | - (0) | `armed u8, buttons u8, mods u8, keys[6], kbd_leds u8 (b0-4 LEDs, b7 LED report received), usb u8 (b0 mounted, b1 suspended), slot_seq u16, slot_state u8 (0 empty, 1 running, 2 finished), slot_status u8, last_evt u8, uptime_ms u32, boot_id u32, reset_reason u8` |
| 0x04 | ABORT | - (0) | - |
| 0x05 | RELEASE_ALL | - (0) | - |
| 0x10 | MOVE_ABS | `x u16, y u16` (4) | - |
| 0x11 | MOVE_REL | `dx i16, dy i16` (4) | - |
| 0x12 | BUTTONS | `mask u8` (1) | - |
| 0x13 | CLICK | `button u8, count u8, hold_ms u16, gap_ms u16` (6) | - |
| 0x14 | WHEEL | `v i8, h i8, count u8, interval_ms u16` (5) | - |
| 0x15 | DRAG | `button u8, x0 u16, y0 u16, x1 u16, y1 u16, steps u16, duration_ms u16, pre_ms u16, post_ms u16` (17) | - |
| 0x20 | KEYS | `mods u8, keys[6]` (7) | - |
| 0x21 | TAP | `mods u8, key u8, hold_ms u16` (4) | - |
| 0x22 | TYPE | `per_key_ms u16, n u8, n×(mods u8, key u8)` (3+2n) | `done u8` |
| 0x23 | CONSUMER | `usage u16, count u8, hold_ms u16` (5) | - |
| 0x30-0x34 | OTA_BEGIN, OTA_DATA, OTA_END, OTA_COMMIT, OTA_ABORT | see §16 M12 | see §16 M12 |

`button`: 1 L, 2 R, 3 M, 4 back, 5 fwd. `caps` (bitmask): b0 abs mouse, b1 rel mouse, b2 keyboard, b3 consumer control, b4 h-wheel, b5 BOOT stop, b8 update over USB (§16 M12); bits 6 and 7 are reserved. Firmware without a capability rejects its command as `UNKNOWN_CMD`, so the host checks the bit before sending it (b3 before `CONSUMER`, b8 before `OTA_BEGIN`).

### 6.4 Events (firmware → host, `seq=0`, `session` = the current one)

| type | name | payload |
|---|---|---|
| 0xE0 | EVT_KILL | `armed u8` (0 disarmed, 1 armed physically) |
| 0xE1 | EVT_WATCHDOG | `held_buttons u8, held_mods u8` |
| 0xE2 | EVT_MAX_HOLD | same as above |
| 0xE3 | EVT_USB | `mounted u8, suspended u8` |
| 0xE4 | EVT_KBD_LEDS | `leds u8` |
| 0xE5 | EVT_FAULT | `code u8` |

### 6.5 Timing and uncertainty

- `PING` every `wd_ms/4` (default 375 ms) for the whole time the link is up, also during an action.
- Immediate command: timeout 300 ms. Three failed `PING`s in a row → link lost → reconnect.
- Action: timeout = `estimated_time + 500 ms`. After a timeout, **retransmission with the same `seq`** (max 2). `IN_PROGRESS` extends the wait by 500 ms, in total at most `2×estimated_time + 2 s`. Then `RELEASE_ALL` and a receipt with `outcome: uncertain`, error `device_timeout`.
- **Reconnect:** a new `HELLO`. An action that was running before the link was lost gets `outcome: uncertain` (a different `boot_id` = the firmware restarted; the same `boot_id` = the action may have run). **The host never retries it automatically.**
- `device_generation` grows with every successful `HELLO`. Calibration is bound to it and is verified at the first positional action.

---

## 7. PC application (Rust)

### 7.1 Repository layout

```
open_hands/
├─ SPEC.md, ARCHITECTURE.md, README.md, ROADMAP.md, CONTRIBUTING.md, SECURITY.md, AGENTS.md
├─ firmware/              ESP-IDF project: build.ps1, partitions.csv (two OTA app partitions), sdkconfig.defaults
│  ├─ main/
│  │  ├─ main.cpp            app_main
│  │  ├─ usb_hid.cpp/.h      USB descriptors (CDC-ACM + HID with report IDs 1-4), TinyUSB callbacks
│  │  ├─ engine.cpp/.h       rx, exec and safety tasks: sessions, action slot, execution, safety
│  │  ├─ led.cpp/.h          status LED (§5.5)
│  │  ├─ ota.cpp/.h          firmware updates over USB (§16 M12)
│  │  └─ Kconfig.projbuild   OPEN_HANDS_* options
│  └─ components/protocol/   COBS, CRC, frames, validation (no IDF)
│     ├─ include/open_hands/protocol.h
│     ├─ src/protocol.cpp
│     └─ test/               protocol tests on the PC (g++ with ASan/UBSan)
├─ host/
│  ├─ Cargo.toml          workspace
│  ├─ proto/              crate open-hands-proto: CRC, COBS, frames, commands (no I/O)
│  │  ├─ src/device.rs       firmware simulator
│  │  └─ tests/vectors.rs    test vectors (testvectors/); robustness.rs: arbitrary input
│  └─ open-hands/         crate open-hands, binary oh
│     └─ src/
│        ├─ main.rs          CLI (below)
│        ├─ device.rs        serial link (reader and ping threads), HELLO, PING, retransmission, reconnect, replies by seq
│        ├─ leader.rs        named pipe, leader election, SID check
│        ├─ dispatch.rs      lease, request_id, receipts, guards
│        ├─ dispatch_tests.rs   dispatcher tests on the simulator
│        ├─ sim.rs           firmware simulator as a serial port (tests only)
│        ├─ mcp.rs           oh mcp: rmcp, tool definitions
│        ├─ screen.rs        calibration math
│        ├─ shot.rs          screenshots (GDI) and the screenshot space, in the MCP front
│        ├─ clip.rs          clipboard for esp_paste
│        ├─ config.rs        config.toml + OPEN_HANDS_*
│        ├─ win.rs           cursor, monitor geometry, foreground window, desktop, WinEvent hooks, Raw Input
│        ├─ keymap.rs        VkKeyScanExW/ToUnicodeEx, scancode→HID usage, key names
│        ├─ audit.rs         JSONL + rotation
│        └─ install.rs       oh install / uninstall: copy to bin, register in MCP clients
├─ testvectors/           frames.json, frames_vectors.h (generated by host/proto/tests/vectors.rs)
├─ tools/                 HIL tests on the hil_target.py window (hil_m3, hil_m4, hil_m5, hil_guards,
│                         hil_uac_probe, hil_ota), leader_e2e.py, mcp_e2e.py, demo.py, ci.ps1,
│                         release.ps1 + release-notes.md, esptool_wrapper.py (build helper)
├─ site/                  project page with the browser flasher
└─ .github/workflows/     ci, release, pages
```

CLI (`main.rs`; arguments are parsed by hand):

```
oh mcp                        MCP server (stdio)
oh ports                      COM ports, the board marked
oh status                     device state (through the leader or as a temporary leader)
oh release [--force]          release everything; --force also ends another client's lease
oh calibrate                  measure the mapping (moves the cursor)
oh selftest [--long|--boot]   firmware test; takes the leader lock, so only when no MCP server holds the board
oh update-firmware [path]     update the board over USB (§16 M12); default: the image next to oh.exe
oh install [--dry-run]        copy to %LOCALAPPDATA%\open_hands\bin and register in MCP clients
oh uninstall [--dry-run]      remove the open_hands entries from the clients (the file stays)
oh --version
```

Every command takes `--port COMx`; without it, `port` from the configuration, else autodetection.

### 7.2 Dependencies

`open-hands` (binary `oh`):

- `open-hands-proto` (path): the frame protocol.
- `serialport` (blocking, no default features): the COM port; a reader thread decodes frames and a ping thread keeps the firmware watchdog fed.
- `tokio` (rt-multi-thread, macros, io-std, io-util, net, sync, time): the runtime of the MCP server, stdio, and the leader's named pipe (`tokio::net::windows::named_pipe`).
- `tokio-util`: `CancellationToken`, the type rmcp hands to tool calls (MCP cancellation).
- **`rmcp`** pinned to an exact version (`=3.12.0`; features `macros`, `server`, `transport-io`: server over stdio only).
- `schemars`: the tools' input schemas from Rust types.
- `serde` / `serde_json` (`preserve_order`: the installer keeps the key order of client configs).
- `windows-sys`: Win32 - cursor, monitors and DPI, input desktop, integrity level, WinEvent hooks, Raw Input, keyboard layouts, GDI screenshots, the clipboard (`esp_paste`, no `arboard`), the pipe's DACL and SID check, SHA-256 for the audit log (`BCryptHash`).
- `png`, `jpeg-encoder`: encoding screenshots.
- `base64`: the screenshot in the MCP `image` content.
- `toml`: `config.toml`, and the Codex CLI config in the installer.

`open-hands-proto` has no dependencies.

### 7.3 Process, IPC, lease, guards

**Leader election (instead of a daemon):**
- An `oh mcp` process elects at its first tool call that needs the leader (e.g. `esp_control begin`), not at start: it tries to open `%LOCALAPPDATA%\open_hands\leader.lock` exclusively (`CreateFile`, share mode 0). The system releases the lock when the process dies. Other users have no access to the profile, so they cannot take it.
  - Success → **leader**: it creates the pipe `\\.\pipe\open_hands-<128 random bits>` with `first_pipe_instance(true)`, `reject_remote_clients(true)` and a DACL for the user's SID only. It writes the name atomically (write to a temporary file + rename) to `%LOCALAPPDATA%\open_hands\leader.json` together with its PID and starts the dispatcher; it opens the COM port exclusively, sets DTR and sends `HELLO` when the device is first needed. It serves its own stdio client in-process through the same path.
  - Lock taken → **client**: it reads `leader.json`, connects to the pipe (waiting up to 2 s when the leader is still starting) and checks that the server belongs to the same user (`GetNamedPipeServerProcessId` → process token → SID). A different SID → error `ipc_untrusted_server`.
  - A random name known only from the user's profile means that another user cannot take the pipe in advance. The SID check stays as a second line of defence.
- **Leader exit** (its MCP host closes it): the pipe and the COM port close, DTR drops and the firmware does `release_all`. The clients see the pipe break: running actions → `uncertain`, leases are lost (`control_lost`), a new election after a random delay of 0-250 ms.
- Lease state and the `request_id` cache live in the leader's memory. Calibration is in the file `%LOCALAPPDATA%\open_hands\calibration.json`.
- The CLI commands `status`, `calibrate` and `release` connect to the leader or become a temporary leader themselves. `selftest` needs the device to itself (§7.1).
- Requirement: MCP hosts keep the stdio server process for the whole session. Claude Code does; Claude Desktop and Cursor are expected to (ROADMAP M8 tests Claude Desktop).

**Device:** autodetection by VID/PID + product `open_hands`, or `--port COMx`. Incompatible protocol → `firmware_incompatible`. Reconnect every 1 s.

**Lease:**
- Every input tool requires a `control_id` from `esp_control begin(task_id)`. Missing → `control_required` (hint: call `esp_control begin`).
- The lease belongs to the pair (connection, `control_id`). Another connection or another `control_id` → `control_busy` with `owner: {client, task_id, since, idle_s}`. Do not retry in a loop.
- It expires `lease_idle_s` (default 300 s) after the end of the last action. **Never during an action.** The owner disconnecting → `release_all` + the lease is released.
- `esp_release_all` is allowed **always** and for everyone: `ABORT` + `RELEASE_ALL`. The owner's running action ends `aborted` (`abort_reason: released_by_other`), but **the lease stays with the owner**, so nobody can take it over this way.
- **Lost hold:** the leader remembers input held by the lease owner (`esp_button down`, keys from `KEYS`). When someone other than the owner releases it (another client's `esp_release_all`, `EVT_WATCHDOG`, `EVT_MAX_HOLD`, BOOT, reconnect), the owner's next call gets a one-time error `held_input_released` with the list of released buttons/keys and does not run. This way a drag does not continue without the button pressed.
- Taking away someone else's lease: only the CLI `oh release --force`.
- An unknown `control_id` when there is no lease → `control_lost` (the lease expired or the leader changed). The lease is checked again when the action's turn in the queue comes. `esp_control end` waits for a running action and releases the buttons held by `esp_button`.
- Interrupting an action (a guard, MCP cancellation, `esp_release_all`, the owner disconnecting): the host waits for the reply to its `ABORT` and sends `RELEASE_ALL` before the next action can start. A report that went out just before the `ABORT` is therefore not left held, and a late `ABORT` does not hit the next action.

**Guards (Windows), active in the leader:**
- **Secure desktop:** before every action and between `TYPE` frames: `OpenInputDesktop`. An error (e.g. `ACCESS_DENIED` on the Winlogon/UAC desktop) or a name ≠ `Default` → `secure_desktop`. In addition, an `EVENT_SYSTEM_DESKTOPSWITCH` hook → immediate `ABORT` of the running action. `allow_secure_desktop=false` by default.
- **Foreground window change:** during `esp_type` and between the steps of an `esp_keys` sequence (from the second step on), a change of the foreground window (`EVENT_SYSTEM_FOREGROUND`) → `ABORT`, error `focus_changed` with `steps_done`. For `esp_keys` this can be switched off (`allow_focus_change: true`, e.g. for `alt+tab` in a sequence).
- **Foreground window with a higher integrity level:** when the process of the foreground window has a higher integrity level than the leader (or the level cannot be read, because `OpenProcessToken` returns an access error), the leader refuses input actions: `elevated_foreground` (configurable, `allow_elevated_foreground=false` by default). Reasons: UIPI then hides the key state from the leader (`GetAsyncKeyState` returns 0) and part of Raw Input, so the guards below are blind; and an agent driving an administrator window is a high risk anyway. The check runs before the action and during it: the `EVENT_SYSTEM_FOREGROUND` hook checks every new foreground window, and a switch to an elevated window (e.g. during a long drag) gives `ABORT`. With the option on, the receipt has `guards_degraded: true`.
- **User input before an action:** before every input action the leader compares `GetAsyncKeyState` (Shift, Ctrl, Alt, Win, mouse buttons) with the firmware state from `STATUS`. A modifier or button that is pressed in the OS but not held by the firmware means another device. The leader waits up to 500 ms for it to be released, then returns `user_input_active` without running. This protects e.g. against `esp_type` while Ctrl is physically held. Reliable only when the foreground window is not elevated (previous point).
- **User takeover:** Raw Input (`RIDEV_INPUTSINK`, mouse and keyboard) on a hidden window. Input from a device other than open_hands (by the device name with VID/PID; `hDevice ≠ 0`) during an action → `ABORT`, error `user_interrupt` (hint: the user took over control, ask before resuming). The same input **between calls, while the owner holds a button** (`esp_button down`) → `release_all`, and the owner's next call gets `user_interrupt`. The lease stays. Synthetic input (`hDevice = 0`) is ignored.

**Audit log:** `%LOCALAPPDATA%\open_hands\audit.jsonl`, one line per action: time, client, tool, arguments (the `esp_type` text replaced by its length and SHA-256 with `redact_text=true`), outcome, duration. Rotation 10 MB × 3 (size checked before each write, rename to `.1`/`.2`).

### 7.4 Coordinates and calibration

- **Screen space** = physical pixels of the virtual desktop (negative coordinates with several monitors). The process declares `PER_MONITOR_AWARE_V2`, so that `GetCursorPos` and the monitor geometry are in physical pixels. This does not affect the HID mapping.
- We **do not assume** how abs HID maps to the screen (the primary monitor or the whole virtual desktop; checked in S0). We measure it:
  1. The leader checks `geometry_hash` (monitor rectangles and DPI from `EnumDisplayMonitors`) before every positional action and on `WM_DISPLAYCHANGE`. A change, or no calibration for `(mac, geometry_hash)` → calibration as part of the current action (it needs the lease, because it moves the cursor).
  2. `MOVE_ABS` to a 3×3 grid (10/50/90%) + the points `0` and `32767` on both axes. After each move the leader polls `GetCursorPos` until it settles (2 identical readings 5 ms apart, max 50 ms).
  3. Per-axis fit `px = a·hid + b` (least squares), `reachable_rect = [map(0), map(32767)]` clipped to the virtual desktop. Grid residual > 1 px → `calibration_failed` with the measurements (e.g. an active `ClipCursor`).
  4. At the end of calibration the cursor returns to where it was before.
- **Move to (x, y):**
  1. Inside `reachable_rect`: `hid = round((px - b)/a)`, `MOVE_ABS`, read the cursor; an error → correction `hid += round(err/a)`, max 2.
  2. Out of reach → `out_of_bounds`; nothing moves. A relative fallback is planned for monitors that absolute reports do not cover (ROADMAP M9): abs to the nearest point on the edge of `reachable_rect`, then a P controller, `step = round(err/g)` counts per axis sent as `MOVE_REL` (the firmware splits it into reports of ≤127 counts every 8 ms), `g` (px/count) starting at 1 and updated from the last step (Δpx/Δcount, range 0.2-5), at most 8 iterations.
  3. Result: `residual`, `positioning: absolute`.
- **0 px is the target of the HIL tests, not a guarantee.** The receipt always reports the `residual` reached.

### 7.5 Screenshots

- `esp_screenshot(monitor | region{x,y,w,h in screen px}, max_width=1568, format=jpeg|png, quality=80, cursor=false)` → MCP `image` + `{screenshot_id, origin_x, origin_y, scale, width, height, display_generation}`.
  - `origin_*` = the top-left corner of the captured area in screen px, `scale = width / area_width_px` (the same on both axes).
  - A region must lie on one monitor, otherwise `bad_args`.
- Positional tools take `coords: "screen" | "screenshot"` + `screenshot_id`. Mapping: image pixel `i` covers the screen `[i/scale, (i+1)/scale)`, and the target is its centre: `screen = origin + floor((img + 0.5) / scale)`. A change of the monitor layout since the screenshot → `stale_screenshot` (`display_generation` = a hash of the monitor list). The last 16 screenshots are remembered; an older one → `unknown_screenshot`.
- Screenshots and coordinate translation live in the MCP front process, not in the leader: the image does not go through the pipe, `screenshot_id` is private to the client, and the leader rejects `coords: "screenshot"` (`bad_args`), because it already receives screen pixels. Default screenshot: the primary monitor. The `cursor` parameter is not implemented (the cursor is not drawn).
- A screenshot does not need the lease.

### 7.6 Text and shortcuts

- **`esp_type(text ≤ 10 000, per_key_ms=12)`**, through keys only:
  1. Layout = `GetKeyboardLayout` of the foreground window's thread (the full HKL, not just the language).
  2. Character → `VkKeyScanExW(ch, hkl)` → `(vk, shift_state)`. `-1` → unmappable character (e.g. it needs a dead key).
  3. Modifiers: Shift → LShift; Ctrl+Alt (the AltGr level) → LCtrl + RAlt (the way Windows itself generates AltGr).
  4. Verification: `ToUnicodeEx(vk, scancode, state with the modifiers and the current Caps Lock, flags=0x4)` must give exactly that character. When it does not, we try with Shift inverted (Caps Lock compensation). When it still does not → unmappable. Flag `0x4` does not change the kernel keyboard state (Windows 10 1607+).
  5. `vk` → scancode (`MapVirtualKeyExW(..., MAPVK_VK_TO_VSC_EX, hkl)`) → HID usage from a static table (~110 entries, independent of the layout).
  6. Any unmappable character → error `unmappable_text` with the list of characters, **before** anything is typed.
  7. `\n` → Enter, `\r\n` → one Enter, `\t` → Tab.
  8. Caps Lock state: from the firmware LED state (§5.2), refreshed with `STATUS` just before typing. **The host never toggles Caps Lock.**
  9. Split into `TYPE` frames of ≤48 pairs. Between frames, the secure desktop and foreground guards run, plus a check that the HKL of the foreground window has not changed (a change → `ABORT`, `layout_changed`). Interruption → `steps_done`.
- `per_key_ms`: 2..200, default 12. The tool description recommends ≥30 for RDP/VM/Electron. No adaptation.
- IME (CJK) and characters composed through dead keys (e.g. `ê` as `^` + `e`) are not supported, and the documentation says so. Exception: a character that is a dead key's own character (e.g. `~` on Polish programmer's) is sent as that key + Space.
- **`esp_keys(combo | sequence[], hold_ms)`:** notation `"ctrl+shift+esc"`, `"win+r"`, `"alt+f4"`, sequences `["ctrl+a","delete"]`. Special key names → HID usage (`keymap.rs`). Letters and digits in shortcuts are mapped through the layout (`VkKeyScanExW`), so `ctrl+z` hits the key with the letter Z on every layout.

### 7.7 Clipboard (`esp_paste`, M5)

- **`esp_paste(text ≤ 100 000 characters, combo = "ctrl+v")`** pastes text through the Windows clipboard. Any Unicode character goes through the clipboard (emoji, CJK, dead-key characters), and long text takes as long as one shortcut. **Opt-in:** it requires `paste_enabled = true` (§9) and returns `paste_disabled` by default, because the clipboard is shared by the whole user session and pasting overwrites it.
  1. Guards as before every input action (§7.3). The foreground window is fixed at the start (as in `esp_type`): a change before the shortcut is pressed → `focus_changed`, nothing pasted.
  2. Text: `\r\n` and a lone `\n` → `\r\n` (the `CF_UNICODETEXT` convention). A NUL character → `bad_args`.
  3. The leader opens the clipboard with its own message-only window (`OpenClipboard`; held by another program → retries every 20 ms up to 500 ms, then `clipboard_busy`), calls `EmptyClipboard`, `SetClipboardData(CF_UNICODETEXT)` with the data ready (no delayed rendering), and sets the formats that keep the text out of clipboard history and sync: `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory` = 0 and `CanUploadToCloudClipboard` = 0 (DWORD). Then `CloseClipboard` and the window is destroyed: the leader owns the clipboard no longer than the write takes, so it does not block other programs. A failed clipboard API call → also `clipboard_busy` (the message names the call).
  4. Just before the shortcut: the foreground window and the desktop are unchanged, then the **content check**: `GetClipboardSequenceNumber()`, read `CF_UNICODETEXT` (`OpenClipboard(NULL)`), compare it with the text being pasted, the sequence number again. Different content, or a number that changed meanwhile (another program, e.g. a clipboard manager, replaced the clipboard after the write) → `clipboard_changed`, nothing pasted. The number stored after `CloseClipboard` alone is not enough, because between the close and reading the number another program may already have written its content. Right after the check, the `combo` shortcut in `esp_keys` notation (the letter through the layout of the foreground window) goes as one `TAP` command. The window between the check and the target reading the clipboard (milliseconds) cannot be removed, as in R10.
  5. The clipboard **is not restored**: the text stays on the clipboard (receipt `clipboard: "replaced"`, a hint). Rationale in R12.
  6. Audit: the text as in `esp_type` (length + SHA-256 with `redact_text`).
- Receipt: `characters`, `combo`, `clipboard: "replaced"`, `effect_confirmed: false`. `request_id` as in the other action tools.

### 7.8 Media keys (`esp_media`, M5)

- **`esp_media(key, count = 1)`**: `key` ∈ `mute` (usage 0xE2), `volume_up` (0xE9), `volume_down` (0xEA), `play_pause` (0xCD), `next_track` (0xB5), `previous_track` (0xB6), `stop` (0xB7); `count` 1..50. One command `CONSUMER(usage, count, hold_ms = 30)`.
- Firmware without `caps` bit b3 → `firmware_incompatible` with a hint to flash the current firmware; nothing is sent.
- Guards as for the other input actions (lease, desktop, elevated window, user input). The foreground window does not matter: Windows handles these keys globally.

---
## 8. MCP tools

Prefix `esp_`. Input schemas are generated from Rust types (`schemars`); every required field is marked `required`. Replies: `structuredContent` + text. Errors: `isError: true` + `{error, message, retryable, hint?}`.

| Tool | Description | Parameters (required in **bold**) | Lease |
|---|---|---|---|
| `esp_status` | Leader, device (fw, caps, armed, usb, boot_id, generation, reset_reason), calibration, lease, recent safety events | - | no |
| `esp_control` | `begin` / `end` / `status` | **`operation`**, `task_id` (begin), `control_id` (end) | - |
| `esp_move` | Move the cursor | **`x`, `y`**, `coords`, `screenshot_id`, `tolerance_px` (1), **`control_id`**, `request_id` | yes |
| `esp_click` | Click; with `x,y` it first moves and verifies | `x`, `y` (both or neither), `button` (left), `count` (1..3), `modifiers`, `coords`, `screenshot_id`, `tolerance_px`, **`control_id`**, `request_id` | yes |
| `esp_drag` | Drag (start and end verified, §8) | **`from_x`, `from_y`, `to_x`, `to_y`**, `button`, `duration_ms` (300), `modifiers`, `coords`, `screenshot_id`, `tolerance_px`, **`control_id`**, `request_id` | yes |
| `esp_scroll` | Scroll | **`direction`** (up/down/left/right), `amount` (1..20, 3), `x`, `y`, `coords`, `screenshot_id`, **`control_id`**, `request_id` | yes |
| `esp_button` | Hold/release a button (subject to max hold) | **`button`, `state`** (down/up), **`control_id`** | yes |
| `esp_keys` | Shortcut or sequence | **`combo`** or **`sequence`**, `hold_ms`, `allow_focus_change`, **`control_id`**, `request_id` | yes |
| `esp_type` | Type text | **`text`**, `per_key_ms`, **`control_id`**, `request_id` | yes |
| `esp_screenshot` | Screenshot (§7.5) | `monitor` or `region`, `max_width`, `format`, `quality`, `cursor` | no |
| `esp_input_status` | Cursor, foreground window (pid, exe, title, rect), buttons/keys (OS + firmware), Caps Lock, layout, desktop type | - | no |
| `esp_calibrate` | Force a calibration; return the mapping, `reachable_rect` and residuals | **`control_id`** | yes |
| `esp_release_all` | Release everything at once | - | no (always allowed) |
| `esp_paste` | Paste text through the clipboard (§7.7, opt-in) | **`text`**, `combo` (ctrl+v), **`control_id`**, `request_id` | yes |
| `esp_media` | Media key (§7.8) | **`key`**, `count` (1..50, 1), **`control_id`**, `request_id` | yes |

- `esp_click` with `x,y`: move → when `|residual| > tolerance_px`, it **does not click** and returns `position_mismatch` with `cursor_after`.
- `esp_drag`:
  1. Move to the start and verify as in `esp_click`. `residual > tolerance_px` → `position_mismatch`, the button **is not pressed**.
  2. Both ends must be in `reachable_rect` (otherwise `out_of_bounds` before anything is pressed): the `DRAG` command (it ends with the button still pressed).
  3. Verify the end position with the button still pressed; on a mismatch, corrections with `MOVE_ABS` (at most 2). Then `BUTTONS` up.
  4. When the mismatch remains (e.g. `ClipCursor` turned on after calibration), the button is released anyway, and the receipt has `outcome: failed`, `position_mismatch` and `cursor_after`. Such a result also marks the calibration as suspect, and the leader calibrates again at the next positional action.
- `esp_scroll` with `x,y`: move and verify as in `esp_click`. `residual > tolerance_px` → `position_mismatch`, `WHEEL` is not sent. Without `x,y` it scrolls at the current cursor position.
- Tools that use a button refuse a button held by `esp_button` (`button_held`, hint: `esp_button up` first). The firmware has the same rule (§5.6).
- `esp_click` and `esp_drag` take `modifiers` (`["ctrl"]`, `["shift"]`, ...). The host sends `KEYS(mods)` → action → `KEYS(0)` within one call. The keyboard is never left held between tool calls.
- **MCP cancellation:** `notifications/cancelled` for a running `tools/call` → `ABORT`, receipt `aborted` (`abort_reason: cancelled`). As MCP requires, no reply is sent to a cancelled request (rmcp drops it); the receipt goes only to the `request_id` cache. A cancelled `esp_control begin` that has not started yet does not grant a lease.
- **`request_id`:** the leader remembers `request_id → receipt` for 5 min per connection. A repeat returns the same receipt (also `uncertain`) without running the action again. Only actions that started are remembered (success, or an error with an `outcome`), so a guard refusal (e.g. `user_input_active`) can be retried with the same `request_id`. Tools: `esp_move`, `esp_click`, `esp_drag`, `esp_scroll`, `esp_keys`, `esp_type`, `esp_paste`, `esp_media`.

**Action receipt:**

```json
{
  "outcome": "completed | aborted | failed | uncertain",
  "abort_reason": null,
  "action": "click",
  "steps_done": 1, "steps_total": 1,
  "target": {"x": 960, "y": 540, "coords": "screen"},
  "cursor_before": {"x": 12, "y": 800},
  "cursor_after": {"x": 960, "y": 540},
  "residual": {"dx": 0, "dy": 0},
  "positioning": "absolute",
  "reachable_rect": {"x": 0, "y": 0, "w": 3840, "h": 2160},
  "foreground_before": {"pid": 1234, "exe": "chrome.exe", "title": "..."},
  "window_under_cursor": {"pid": 1234, "exe": "chrome.exe"},
  "device": {"boot_id": "9f3a12c4", "session": 17, "seq": 4711, "generation": 3, "fw_status": "OK", "duplicate": false, "duration_ms": 182},
  "request_id": "...",
  "effect_confirmed": false,
  "hint": "The receipt does not confirm the effect on screen; verify it before the next step."
}
```

`uncertain` means the action may have run fully, partly or not at all. Hint: "The action may have run fully, partly or not at all. Check the screen before retrying."

Tool descriptions must tell the model clearly: coordinates are in screen pixels or in screenshot space (with `screenshot_id`), a receipt does not confirm the effect, `control_busy` is not retried in a loop, and after `uncertain`/`user_interrupt` the agent first takes a screenshot or asks the user.

---

## 9. Configuration

`%APPDATA%\open_hands\config.toml` (+ `OPEN_HANDS_<KEY>` variables, e.g. `OPEN_HANDS_LEASE_IDLE_S=60`; they override the file, and `--port` overrides both). An unknown key, a wrong type or a value out of range → the whole configuration is rejected, the defaults apply, and `esp_status` shows `config_error` (a typo must not turn a guard off). `paste_enabled` (bool, default `false`) turns on `esp_paste`. Ranges: `watchdog_ms` 500..10000, `lease_idle_s` 10..86400, `type_per_key_ms` 2..200, `tolerance_px` 0..50, `screenshot_max_width` 100..3840. With any `allow_*` on, the receipt has `guards_degraded: true`.

```toml
port = "auto"            # or "COM7"
watchdog_ms = 1500
lease_idle_s = 300
allow_secure_desktop = false
allow_elevated_foreground = false
redact_text = true
type_per_key_ms = 12
tolerance_px = 1
screenshot_max_width = 1568
paste_enabled = false    # esp_paste (§7.7)
allow_xwayland_input = false  # Linux: input into X11 windows when their PIDs cannot be trusted (§16 M13)
```

### 9.1 Client installer (M5)

- **`oh install [--dry-run]`:**
  1. Copies its own file to `%LOCALAPPDATA%\open_hands\bin\oh.exe`, unless it already runs from there. An existing file is renamed to `oh.exe.old` (a previous `.old` is deleted). The rename works even while an old leader still runs; new processes start from the new file.
  2. Registers the server `open_hands` = `{command: <this file>, args: ["mcp"]}` in the clients it finds:
     - **Claude Code** (`claude` in `PATH`): when `claude mcp get open_hands` shows scope `User` and the same command with `mcp` → no change (an entry in another scope, e.g. a project, does not count); otherwise `claude mcp remove open_hands -s user` and `claude mcp add -s user open_hands -- <file> mcp`. `~/.claude.json` is not edited directly, because running Claude Code sessions keep overwriting it.
     - **Claude Desktop** and **Cursor**: the key `mcpServers.open_hands` in `claude_desktop_config.json` or `mcp.json`. Claude Desktop: each of `%APPDATA%\Claude\claude_desktop_config.json` and `%LOCALAPPDATA%\Packages\Claude_*\LocalCache\Roaming\Claude\claude_desktop_config.json` that exists (the Store version, MSIX, may read a private copy); when neither exists but the folder `%APPDATA%\Claude\` does, the file is created there. Cursor: `%USERPROFILE%\.cursor\mcp.json`, when the `.cursor` folder exists. Other keys and their order are kept, a `.bak` copy is made before writing, and the write is atomic (temporary file + rename). Just before the swap the file is read again: content different from the first read (the client wrote it meanwhile) → `failed` without writing, asking the user to close the client and retry. A file that is not valid JSON is not touched (`failed`).
     - **Codex CLI** (`%USERPROFILE%\.codex\config.toml` exists): no `[mcp_servers.open_hands]` table → the table is appended at the end of the file (the rest of the file, comments included, stays unchanged); a table with another command → `manual` with a ready snippet to paste (the TOML is not rewritten).
  3. Result per client: `added`, `updated`, `unchanged`, `manual`, `not_found` or `failed` with a reason. The client must be restarted.
- **`oh uninstall [--dry-run]`** removes from the same clients only the `open_hands` entries that point at the installer's file with the argument `mcp` (Codex: the `[mcp_servers.open_hands]` table up to the next table header, when it has that command). An entry with another command or other arguments (set by hand) stays and gets `manual`. The file in `bin` stays, because a running leader may hold it; the output gives its path.
- `--dry-run` prints what would change, without writing anything.

Manual installation in an MCP client (README):

```json
{ "mcpServers": { "open_hands": { "command": "C:\\Tools\\oh.exe", "args": ["mcp"] } } }
```

---

## 10. Error codes

| Code | retryable | Hint for the model |
|---|---|---|
| `device_not_found` | yes | connect the device / check the port |
| `device_busy` | no | the COM port is held by another program |
| `firmware_incompatible` | no | update the firmware |
| `device_timeout` | no | receipt `uncertain`; check the screen |
| `disarmed` | no | the user pressed stop; do not retry, ask the user |
| `usb_not_mounted` | yes | |
| `control_required` | yes | call `esp_control begin` |
| `control_busy` | no (not in a loop) | another agent has control |
| `control_lost` | yes | the lease is gone (leader change/expiry); `begin` again and check the screen |
| `control_token_invalid` | no | |
| `secure_desktop` | no | lock screen/UAC; ask the user |
| `elevated_foreground` | no | an administrator window is in the foreground; ask the user |
| `caps_state_unknown` | yes | Caps Lock state unknown; ask the user to press Caps Lock twice |
| `focus_changed` | no | the window changed during the action; check the screen |
| `layout_changed` | no | the keyboard layout changed while typing; check the text |
| `layout_not_applied` | yes | GNOME has not applied a just-changed keyboard layout yet; nothing was typed (§16 M13) |
| `user_interrupt` | no | the user took over; ask |
| `user_input_active` | yes | the user holds a key/button; wait or ask |
| `held_input_released` | yes | a held button/key was released from outside; check the state and start the sequence again |
| `position_mismatch` | yes | the cursor missed; see `cursor_after` |
| `button_held` | no | a button is held by `esp_button`; `esp_button up` first |
| `out_of_bounds` | no | |
| `calibration_failed` | yes | |
| `unknown_screenshot` / `stale_screenshot` | no | take a new screenshot |
| `unmappable_text` | no | the list of characters that cannot be mapped in the current layout |
| `ipc_untrusted_server` | no | the pipe belongs to another user |
| `bad_args` | no | |
| `aborted` | no | see `abort_reason` |
| `paste_disabled` | no | `esp_paste` is off; ask the user for `paste_enabled = true` in config.toml or use `esp_type` |
| `clipboard_busy` | yes | another program holds the clipboard; retry shortly |
| `clipboard_changed` | yes | another program changed the clipboard before the paste; nothing was pasted |
| `firmware_updating` | yes | a firmware update is in progress; input tools wait until it ends (§16 M12) |
| `boot_held` | yes | `oh update-firmware`: `BOOT` was held when the transfer ended; release it and run again |
| `transfer_dropped` | yes | `oh update-firmware`: the board dropped the transfer (`BOOT` pressed while sending, or 5 s without data) |
| `update_check_failed` | no | the new firmware failed the host's check after the restart; press `RESET` to go back to the previous one |
| `ota_failed` | no | the board refused or could not complete the update; `code` is the `OTA_FAILED` error (§16 M12) |
| `unsupported_platform` | no | the host runs on Windows only for now; on other systems it only lists its tools (§16 M13) |
| `shell_surface` | yes | the input would reach a GNOME Shell surface (top bar, overview, a menu, a notification) instead of an application window (§16 M13) |

---

## 11. Tests

1. **Vectors** (`testvectors/frames.json` + `frames_vectors.h`, generated by the test `host/proto/tests/vectors.rs`; `hid_descriptor.hex` to follow) are tested in Rust (`proto`) **and** C++ (`firmware/components/protocol/test`, MSVC or g++ with ASan/UBSan). Robustness of the decoder and parser: random bytes and frame mutations (Rust: `host/proto/tests/robustness.rs`, a short run in `cargo test`, a long one with `--ignored`; C++: a random loop in the test under ASan). cargo-fuzz/libFuzzer only if this proves too weak.
2. **Firmware simulator** (`host/proto/src/device.rs`; the host's `Device` and dispatcher run against it through `host/open-hands/src/sim.rs`, tests in `host/open-hands/src/dispatch_tests.rs`): sessions, slot rules (`IN_PROGRESS`, `DUPLICATE`, `SEQ_REUSE`, `BUSY`), watchdog, DTR, a `boot_id` change → `uncertain`, `seq` wraparound that skips the slot, a late retransmission, `HELLO` during an action (order: cancel → neutral → `HELLO` reply → the new action accepted), `ABORT` right after the last report of an action, USB suspend during an action + a lost reply (the retransmission gets `ABORTED` + `DUPLICATE`, without running again), an executor of an old session finishing after a new `HELLO` (the new session's slot untouched), `CLICK`/`DRAG`/`TAP`/`TYPE` conflicting with held state. Tests: retransmission, timeout, reconnect, lease (expiry, release by another client, `held_input_released`), `request_id`, MCP cancellation. **Leader election** (two and three processes, simultaneous client connections, the leader killed during an action, a stale `leader.json`) is tested with several `oh mcp` processes in `tools/leader_e2e.py`.
3. **Unit (Windows CI):** keymap through `LoadKeyboardLayout("00000409"/"00000415", KLF_NOTELLSHELL)` - every character of `ąćęłńóśźż ĄĆĘŁŃÓŚŹŻ` plus printable ASCII, with Caps Lock on and off; the scancode→usage table; screenshot-to-screen mapping; calibration fit with noise.
4. **HIL / acceptance** (`tools/hil_*.py`, `tools/leader_e2e.py`, `tools/mcp_e2e.py` and `oh selftest`; the scripts click and type only into their own window, `tools/hil_target.py`, which reports every mouse, key and text event as a JSON line):
   - absolute move to a 1 px target: 1 and 2 monitors, different DPI, negative coordinates,
   - **exactly one button down and one button up per click** (counted from the events of the target window), double-click < `GetDoubleClickTime`,
   - absolute drag, vertical and horizontal scroll,
   - `esp_type` in Polish and US layouts, comparing the value of the text field, with Caps Lock,
   - `ABORT` exactly between `down` and `up`; `BOOT` during a drag; the cable pulled while something is held; the port closed (DTR); the leader killed; watchdog ≤ `wd_ms` + 50 ms,
   - firmware panic (a debug command only in the test build) → starts disarmed,
   - a focus change and a layout change during `esp_type`; the physical mouse moved during a drag → `user_interrupt`; Ctrl physically held before `esp_type` → `user_input_active`,
   - the text actually typed in Polish (programmer's) and US (with AltGr and Caps Lock) is identical to the `ToUnicodeEx` prediction,
   - UAC prompt: refusal before an action, and `ABORT` when the desktop switches during one,
   - an administrator window in the foreground → `elevated_foreground`; with `allow_elevated_foreground=true` the receipt has `guards_degraded`.
5. **CI:** GitHub Actions: `cargo test` + `clippy` on `windows-latest`; `proto` + the C++ tests + the firmware build (container `espressif/idf`) on `ubuntu-latest`.

---

## 12. Threat model (binding; it fixes how far hardening goes)

**Trusted:** the user and their physical access; **all processes of the same user** (they can read the user's files, open the COM port, and have `SendInput` anyway); the OS and the PC's USB stack; the open_hands firmware and host.

**Untrusted:** tool arguments from the model (validated: ranges, lengths, types); content on screen (prompt injection is the agent's problem, not open_hands', but the focus and desktop guards limit the damage); other users of the same Windows (protection: the leader lock and the pipe name in the user's profile, a random pipe name, a DACL, verification of the server's SID, `reject_remote_clients`).

**Out of scope:** a malicious process of the same user; an attacker with physical access; malicious firmware; attacks at the USB level; bot detection.

**Residual risk (README):**
- A plugged-in open_hands board gives code of the same user input that Windows treats as physical, also on the secure desktop. A process with access to the COM port can therefore click "Yes" in a UAC prompt in consent mode. The host's `secure_desktop` policy protects only against an agent that uses open_hands. Recommendation: on administrator accounts, set UAC to "prompt for credentials" or unplug the device when it is not in use.
- HID keyboard: the device plugged into someone else's machine is BadUSB by definition.

**Rule:** the frame parser in the firmware must withstand arbitrary bytes (bounded buffer, no UB, fuzzing). Host authentication is not added, because the host is trusted. Findings outside this section without a real trigger in the threat model are rejected by reference to it.

---

## 13. Roadmap

This specification describes the system as built. What comes next, and what is not planned, is in `ROADMAP.md`.

---

## 14. Resolved questions

- **Q1 (absolute mapping in Windows):** not known in advance; measured in S0 (§16: 0, centre, 32767 on both axes; 1-2 monitors, different DPI, primary monitor not on the left). The calibration handles both cases. The abs + rel fallback is kept. A digitizer only if S0 shows that the absolute mouse covers only the primary monitor and rel on the other monitors is too imprecise.
- **Q2 (one HID interface with report IDs):** kept. The problem of shared button state is solved by D5 (buttons only in ID 2), not by the number of interfaces. BIOS/KVM support is not a requirement.
- **Q3 (relative fallback, planned, §7.4):** a P controller that reads the cursor after every step, step ≤ 127, at most 8 iterations, `residual` in the receipt. The uMouse curve only if HIL shows that P is not enough.
- **Q4 (MCP):** `rmcp`, pinned to an exact version.
- **Q5 (Caps Lock):** Shift compensation only after `ToUnicodeEx` verification for the current layout. Caps Lock is never toggled. A character that cannot be verified → `unmappable_text`.
- **Q6 (HMAC):** no frame authentication. With one local transport and a trusted user it adds nothing (§12). It is reconsidered only together with a remote transport (`ROADMAP.md`).
- **Q7 (implicit lease):** there is none. Every input action needs an explicit `begin`.
- **Q8 (`per_key_ms`):** 12 ms by default, parameter range 2..200, ≥ 30 recommended for RDP, VMs and Electron, no adaptation.
- **Q9 (daemon auto-start):** does not apply. There is no background daemon; leader election (D8) replaces it.

---

## 15. Decision register

This register binds reviewers: a point rejected here is not raised again without new facts.

| ID | Finding | Decision | Rationale |
|---|---|---|---|
| R1 | Separate states `accepted/executed/usb_transfer_completed/observed_cursor` | modified | With stop-and-wait the reply comes after execution, and "accepted, in progress" is expressed by `IN_PROGRESS`. The receipt has `outcome` (4 values), `steps_done`, the observed `cursor_after` and a defined meaning of `OK` (§5.4). More flags give the model no new information. |
| R2 | Verifying the IPC server's identity as protection against a local process | modified | Processes of the same user are trusted (§12). Against another user (a shared pipe namespace on multi-user hosts) the protection is a random pipe name known only from the user's profile, with SID verification as a second line. |
| R3 | Start disarmed after every reset | modified | Disarmed only after a crash reset. After power-on the device is armed; otherwise every cold start of the PC would need physical arming. There is no separate hardware HID cut-off: pulling the cable is that cut-off. |
| R4 | Task Scheduler for the daemon (Q9) | superseded | Leader election (D8) removes the background process, and with it the Job Objects/MSIX problem. The leader exits together with its MCP host, and that is the intended behaviour. |
| R5 | Dedupe on `(session, seq, hash)` with a history | simplified | Stop-and-wait limits dedupe to one slot with the payload CRC (§6.2). |
| R6 | Opt-in paste with a clipboard check | accepted (§7.7) | `esp_type` types only with keys and returns `unmappable_text` for a character the layout cannot type. Pasting through the clipboard is the separate `esp_paste`: opt-in (`paste_enabled`, off by default), with a check of the clipboard content just before the shortcut. |
| R7 | An emergency release invalidates the lease | modified | `esp_release_all` aborts the action, but the lease stays with its owner. Invalidating it would let another agent take control through release + begin, which is exactly the interleaving the lease exists to prevent. |
| R8 | The full descriptor bytes in the spec | modified | The spec describes the descriptor field by field. The bytes come from S0 (§16) and are a test artifact (`hid_descriptor.hex`), not spec text. |
| R9 | The simulator does not model the down/up phases inside `CLICK`/`TAP`/`TYPE` in `STATUS` | rejected (documented) | The host reads `STATUS` before an action, not during it; an interruption always ends with the neutral sequence, so the result for the host is the same. The phases inside an action are checked by the firmware HIL tests (§11.4). The limit is described in the header of `host/proto/src/device.rs`. |
| R10 | An MCP cancellation that rmcp processes after the 50 ms window, but before the reply to `esp_button down` is sent, leaves the button pressed without the client knowing | rejected (documented) | The window is microseconds in rmcp's event loop between the handler returning and the reply being sent; the server cannot see whether rmcp sent the reply, and closing the window needs changes in rmcp. The effect is limited: max hold releases the button after 30 s (§5.5), a user movement releases it at once (Raw Input, §7.3), and the owner's next action gets `button_held`. Cancellation during an action and up to 50 ms after it is handled. A `ponytail:` comment in `mcp.rs` marks it. |
| R11 | Between the last check of the monitor layout (after positioning) and `CLICK`/`DRAG` there is one more `KEYS` round trip with the modifiers (1-2 ms); a resolution change exactly then clicks with the coordinates of the old screenshot | rejected (documented) | Same class as R10: every further check leaves a window until the next HID report, so the window cannot be closed. The layout is checked before the move, against the calibration used, and after positioning. A display mode change takes hundreds of ms and rebuilds the screen content, so a click in this window lands on a screen that is being switched. The cursor was already on the target of the old layout anyway. |
| R12 | Restoring the previous clipboard content after `esp_paste` | deferred | Restoring needs a copy of every format (some are GDI handles or data that another program renders later) and certainty that the target has already read the text. Windows does not signal the read for data written up front, and restoring before the read would paste the user's previous clipboard content into the target (e.g. a copied password). So the text stays on the clipboard, the receipt says so, and the feature is opt-in. |
| R13 | The simulator does not model the time limits of the `BOOT` gesture (500 ms, 1 s, debounce) | rejected (documented) | `safety_task` evaluates the gesture from the real GPIO; the simulator replaces it with a ready event, as for the other button events. The limits are checked by HIL on the board (a hold does not confirm, `BOOT` at `OTA_END` → `BUSY`, a single press cancels). |
| R14 | HIL does not check `BOOT` held at the moment of `OTA_END`, the LED colours, or the flash operation times from the UART log | rejected (documented) | The window between the last `OTA_DATA` and `OTA_END` is a few ms, and a press during the transfer abandons it earlier: a person cannot hit it, so code review checks it (the raw GPIO read in `handle_ota`). The log goes to UART0, which the board does not bring out to USB; flash times are measured by `Timed` when working with UART connected. The LED colours are judged by the person at the board in `tools/hil_ota.py`; every attempt without a gesture checks the 60 s limit. |
| R15 | No host tests for losing the port before `EVT_OTA 1` and for a mismatched version after the restart | deferred | Both paths start with a reconnection, and `Esp` in the tests has no port factory: `device()` would look for the real board (which is connected while tests run on the development machine). HIL covers them: the double press in `tools/hil_ota.py` goes through the restart and the reconnection, and `--rollback` through a failed check. The test comes with a port factory, once one is needed elsewhere. |
| R16 | `OTA_ABORT` without a reply and a failed `set_dtr(false)` while the device is held by another call: the host clears `firmware_updating`, although the board could still be waiting for the gesture | rejected (documented) | A failed DTR drop means the port handle does not work, usually because USB is disconnected, and then the firmware ends the wait by itself (`ota::abort` when USB is not ready). Should the board still be waiting, nothing changes without a physical double press of `BOOT`, and an image installed that way takes no input until `OTA_COMMIT` (`OTA_FAILED 8`) and goes back to the previous image after a reset. Holding the lock until the end of the session is confirmed would add a state with a timeout for a path that has no effect on safety. |
| R17 | The pasted text may stay in a Linux clipboard manager | accepted (documented) | GNOME has no clipboard history of its own; clipboard managers (extensions, apps) keep entries by their own rules and there is no common way to exclude one, unlike `ExcludeClipboardContentFromMonitorProcessing` on Windows. `esp_paste` stays opt-in (`paste_enabled`), and the README says so for Linux. |
| R18 | `last-device-changed` reports changes of Mutter's last input device, not every event, and coalesces changes within one main-loop iteration | accepted if the per-event filter cannot see window events (decided by HIL) | GNOME gives extensions no other per-event view of input that goes to Wayland clients without privileges the host must not have (reading `/dev/input` needs the `input` group, which is a keylogger). A takeover is sustained input: a move or typing spans many frames, and each frame that ends on the user's device is reported. What can be missed is a single event immediately followed by a board event in the same iteration. The HIL measures the detection rate for single key presses, taps and alternating input and the result is recorded here; the README says that on GNOME a single isolated key press during an action may not stop it. |

---

## 16. Milestones

### S0 - hardware measurements

Measured on Windows 11 with one 5120x1440 monitor at 96 DPI and an ESP32-S3 with native USB, firmware with descriptor variant A. What was measured and what the design takes from it:

- The composite device (CDC + HID with the mouse and keyboard collections) enumerates without driver problems.
- Windows accepts an absolute mouse collection without buttons as an absolute mouse, so the descriptor is variant A (§5.2): buttons live only in the relative collection.
- The absolute mapping is linear over the whole screen (residual at most 0.38 px). With a single monitor, "primary monitor" and "virtual desktop" cannot be told apart, so the host assumes neither and calibrates the mapping on every machine (§7.4).
- Windows ignores an absolute report of exactly (0, 0): the cursor does not move, from any position, also when it is the first report after enumeration. (1, 0) and (0, 1) land on pixel (0, 0). The firmware therefore sends (0, 0) as (1, 0) (§5.6).
- Latency from an absolute report to cursor movement: median 1.3 ms, max 2.2 ms.
- Throughput: about 1000 reports/s at bInterval 1 ms (one report per 1 ms poll), and `tud_hid_report_complete_cb` arrives for every report, so `OK` of an action keeps the meaning given in §5.4.
- Buttons: a click gives exactly one press and one release, a double click exactly two of each. Right, middle, back/forward and vertical and horizontal scroll work. A drag with relative, absolute, and absolute-then-relative movement does not jump on release (0 px). The first relative report after an absolute one moves from the absolute position.
- Windows accelerates relative movement (a relative move of 200 counts moved the cursor 314 px, gain about 1.57), so relative positioning needs a closed loop; absolute positioning does not.
- Keyboard: report ID 3 gives exactly one key-down and one key-up (F24). Caps Lock pressed twice gives two LED reports. Windows sends an LED report right after enumeration, so `caps_state_unknown` is rare in practice.
- Secure desktop: a UAC prompt opened during a drag raised `EVENT_SYSTEM_DESKTOPSWITCH` in 10 of 10 trials (165-268 ms after the prompt was requested), and the button release went out 2.8-3.0 ms after the event, with the prompt open. The secure desktop guard therefore uses this hook during an action, not polling (§7.3).

### M1 - protocol (no hardware)

- `proto` (Rust, `host/proto`): COBS encode/decode (fixed buffer), CRC16, `Frame`, a command enum with exact lengths, validation of the limits of §5.6. `no_std`-friendly.
- `firmware/components/protocol` (C++): the same, without allocation. Shared `testvectors/frames.json`, generated from Rust and tested in both.
- A device simulator in Rust (`host/proto/src/device.rs`): session, slot, watchdog, events. The C++ firmware implements the same slot logic.
- Criterion: vectors green in both languages, 10 min of fuzzing without a crash.
- **Status:** done, no hardware needed: `cargo test` (unit tests, vectors, a 10-minute robustness run without a panic), the C++ protocol tests under ASan, and an xtensa-esp32s3 build without warnings.

### M2 - firmware

- `rx_task`, `exec_task`, `safety_task`, `cancel_gen`, neutral sequence, reset reason, TWDT, LED.
- Criterion: the safety HIL of §11.4 (`ABORT` between down and up, `BOOT` during a drag, DTR, cable, panic, watchdog ≤ `wd_ms` + 50 ms).
- **Status:** done, tested on Windows 11 with the board: `oh selftest` (slot rules, `ABORT` mid-action, watchdog, new `HELLO`, DTR drop; `--long` adds max hold) and `oh selftest --boot` (the `BOOT` stop and re-arming, with a person).

### M3 - host core

- `device.rs` (serial thread, oneshot per `seq`, retransmission, `PING`, reconnect, `uncertain`).
- `leader.rs` (pipe + DACL + election + SID verification), `dispatch.rs` (lease, `request_id`, receipt, secure desktop), `mcp.rs` (rmcp, pinned to an exact version).
- Calibration and movement (§7.4), the mouse tools, `esp_keys` and `esp_release_all`.
- A minimal `keymap.rs` for `esp_keys`: key names → usage, letters and digits through `VkKeyScanExW`, a scancode → usage table. `esp_type` (M4) adds only the `ToUnicodeEx` verification, Caps Lock and the split into frames.
- **All guards (§7.3) from the first input tool on:** secure desktop, foreground window, `user_input_active`, Raw Input `user_interrupt`, `held_input_released`.
- Criterion: simulator and election tests; HIL of move, click, drag, scroll and of the guards; a manual test with Claude Code and Claude Desktop (two hosts at once, `control_busy`, killing the leader). The pipe server SID check verified on Windows 10 and 11 (two accounts).
- **Status:** done, tested on Windows 11 with the board: `tools/hil_m3.py --long`, `tools/leader_e2e.py`, `tools/mcp_e2e.py`, `oh selftest`; with a person `tools/hil_guards.py` and `tools/hil_uac_probe.py`.
  - Tools of `oh mcp`: `esp_status`, `esp_control`, `esp_move`, `esp_click`, `esp_drag`, `esp_scroll`, `esp_button`, `esp_keys` (minimal `keymap.rs`), `esp_calibrate`, `esp_release_all`.
  - Leader election (`leader.rs`): `leader.lock`, a pipe with a random name and a DACL for the user's SID, `reject_remote_clients`, verification of the server's SID on the client side. Election happens at the first tool call that needs the leader. After the leader dies, a client gets `uncertain` for the action in progress and elects a new leader after 0-250 ms (the lease is lost: `control_lost`). A closed connection releases its lease only after its own actions have finished and after `RELEASE_ALL`.
  - Guards (§7.3): the name of the input desktop before an action plus a hook on `EVENT_SYSTEM_DESKTOPSWITCH`; the integrity level of the foreground window before an action plus a hook on `EVENT_SYSTEM_FOREGROUND`; `user_input_active` (`GetAsyncKeyState` compared with `STATUS`, waits up to 500 ms); Raw Input (`RIDEV_INPUTSINK` on a message-only window, filtered by VID/PID in the device name): during an action → `ABORT`, between calls while a button is held → `RELEASE_ALL` and a one-time `user_interrupt`; `held_input_released` after the watchdog, max hold, `BOOT`, USB, reconnect, a timeout and a release by another client. Guard trace: `OPEN_HANDS_GUARD_LOG=1`.
  - MCP cancellation → `ABORT`. A cancellation that arrives up to 50 ms after a call ended undoes `begin` and `esp_button down` (later ones: R10). `esp_keys` reads the keyboard layout for each step. `request_id` is kept 5 min. Calibration is stored in `%LOCALAPPDATA%\open_hands\calibration.json` and verified by the first move: a first report that misses by more than 1 px triggers a new measurement, because corrections would hide a stale mapping. A device timeout → `RELEASE_ALL` and `uncertain`.
  - With a real agent (Claude Code): the session's MCP server became the leader, `esp_move` took 43 ms with 0 px residual using the saved calibration, and a second MCP host (a separate process) connected as a client through the pipe and got `control_busy` with the agent's task.
  - Hardware tests: `tools/hil_m3.py --long` (clicks with event counting, drag, vertical and horizontal scroll, `esp_button`, `esp_keys`, `user_input_active`, cancellation also after the call completed, max hold, `request_id`, the calibration file); `tools/leader_e2e.py` (four processes, the lease across processes, release by another client, cancellation through the pipe, a client killed mid-sequence, the leader killed mid-action, re-election); `oh selftest`; `tools/mcp_e2e.py` (an MCP client end to end, 0 px residual). With a person (`tools/hil_guards.py`, `tools/hil_uac_probe.py`): the physical mouse during an action and during a drag → `user_interrupt`; with a button held → immediate release; a UAC prompt → `secure_desktop` during and before an action (the input desktop is unavailable from about 0.3 s after the prompt is requested until it closes); an administrator window → `elevated_foreground`. All test clicks go into the `tools/hil_target.py` window, which the test checks with `WindowFromPoint` before the first click.
  - Not tested yet: Claude Desktop as the second host, the SID check with two accounts and on Windows 10.
  - Known limitation: the relative fallback outside the absolute reach (§7.4) is not implemented; such a point gives `out_of_bounds`.
  - Observations: rmcp does not answer a cancelled request (as MCP specifies). `ShellExecuteW("runas")` blocks until the UAC prompt is answered (a trap in tests). A key held through HID gets the system's autorepeat. Once, after a long idle period, Windows ignored the first 3 absolute reports of a session; calibration detects this as `calibration_failed`.

### M4 - text, screenshots, release

- `keymap.rs` + `esp_type` (with an HKL check between frames), screenshots in `shot.rs` + screenshot space, `esp_input_status`.
- LED and Caps Lock test: Caps Lock toggled on a physical keyboard reaches open_hands; the LED state after enumeration; `caps_state_unknown` when no LED report has arrived yet (§5.2).
- Release.
- Criterion: the full HIL list of §11.4 green on Windows 10 and 11.
- **Status:** done, tested on Windows 11 with the board: `tools/hil_m4.py`, `tools/hil_m3.py --long`, `tools/leader_e2e.py`, `tools/mcp_e2e.py`, `cargo test` (dispatcher tests on the simulator, `esp_type` unit tests). With Caps Lock turned on from a physical keyboard, `esp_status` shows `caps_lock: true` and `tools/hil_m4.py` passes (upper- and lowercase text, Polish letters included, typed exactly thanks to the Shift compensation).
  - **Simulator as a port** (`host/open-hands/src/sim.rs`, §11.2): `Device::with_port` takes any port, and the dispatcher tests (`dispatch_tests.rs`) run on the firmware simulator in real time: lease per connection, `request_id`, release by another client, `held_input_released`, cancelling one call, the owner disconnecting, `esp_type` frames (48), an interruption in the middle of a frame with `steps_done`, `display_check`. They do not test positioning (the simulator does not move the cursor). The guards read the real desktop.
  - **`esp_type`** (§7.6): mapping and `ToUnicodeEx` verification of the whole text before typing, Caps Lock compensated with Shift, AltGr as LCtrl+RAlt, `\r\n` → one Enter, the character of a dead key as that key plus Space. The window and the layout are fixed before mapping and checked before every frame; a foreground window change during a frame aborts it through the hook (`Ctl.fg`). `steps_done` is correct also after a late `ABORT`. `caps_state_unknown` with firmware ≥ 0.2.0 when there has been no LED report. Unit tests run on the installed layouts, Polish (programmer's) and US, with Caps Lock on and off (no layout is loaded, so none is added to the language bar).
  - **`esp_screenshot`, screenshot space, `esp_input_status`** (§7.5, §8): GDI + HALFTONE `StretchBlt`, JPEG (`jpeg-encoder`) or PNG (`png`), in the MCP front process, inside `spawn_blocking`. The scale is kept per axis (the height is rounded, so the vertical scale differs slightly). The monitor layout is checked in the leader before the move, against the calibration in use, and after positioning (R11); a calibration is rejected when the layout changes during the measurement. On the board (`tools/hil_m4.py`, as a client): RGB pixels, scale, move and click in screenshot coordinates, `unknown_screenshot`, a pixel outside the image.
  - **`config.toml`, audit, CLI:** as in §9 and §7.3. An unknown `OPEN_HANDS_*` variable rejects the configuration. Audit rotation loses no entries. `oh release --force` runs in one action section. The CLI `status` and `release` checked on the board through a running leader; `oh selftest` refuses when a leader holds the device.
  - **Caps Lock state:** bit 7 of `kbd_leds` (§5.2). After enumeration Windows sends an LED report at once, so `caps_lock` is known (`false`), not `null`.
  - **Release:** `tools/release.ps1` → `dist\open_hands-<version>\` (exe, README, the firmware parts with an ESP Web Tools manifest and an `esptool` line) plus a zip. `README.md` in the repository.
  - Receipts have `foreground_before` and `window_under_cursor` (§8).
  - Not implemented: the screenshot `cursor` parameter (§7.5, issue #3).
  - Not tested yet: Windows 10.
  - Observation: after many hours idle, the first move once missed by 1 px despite 2 corrections (tolerance 0); the next 28 moves hit with 0 px. The same effect as Windows ignoring the first absolute reports (M3).

### M5 - clipboard, media keys, installer

- `esp_paste` (§7.7), `esp_media` (report ID 4, `CONSUMER`, caps b3, `bcdDevice` raised as on every descriptor change; §5.2, §5.6, §6.3), `oh install` and `oh uninstall` (§9.1).
- Tests: proto and C++ (`CONSUMER` vectors, limits), simulator (`esp_media` sends `CONSUMER`, firmware without caps b3 → `firmware_incompatible`, `esp_paste` without opt-in → `paste_disabled`), unit tests (`\n` → `\r\n`, NUL; client JSON: add, update, unchanged, bad JSON left untouched, key order; Codex CLI configuration: append, a detected table, removal). The unit tests do not touch the real clipboard (it is shared with the user).
- HIL `tools/hil_m5.py`:
  - pasting text with Polish letters, emoji and CJK into the field of `tools/hil_target.py`, the exclusion formats present on the clipboard, `paste_disabled` without opt-in. The clipboard part runs only when the user's clipboard is empty or holds only text (otherwise it is skipped, because a copy of the text alone would destroy the other formats); the text is saved before the test and restored after it;
  - Consumer Control seen through Raw Input (page 0x0C, the script's own window): `esp_media mute` twice gives the reports `0xE2`, `0`, `0xE2`, `0` (mute returns to its initial state); `esp_release_all` during `esp_media mute` with `count` 50 ends with a `0` report (the neutral after the interruption), and an odd number of presses is evened out with one more `mute`. `BOOT` and USB suspend go through the same neutral sequence (§5.4);
  - `oh install --dry-run` and `oh uninstall --dry-run` on a real profile.
- Criterion: unit tests, simulator and HIL green on Windows 11.
- **Status:** done, tested on Windows 11 with the board: `cargo test` (host, proto, vectors), the C++ protocol tests, clippy without warnings, `tools/hil_m5.py`, regression `tools/hil_m4.py`, `tools/hil_m3.py`, `oh selftest`; `oh install --dry-run` and `oh uninstall --dry-run` on a real profile.
  - Implementation details: the clipboard content is checked before the paste shortcut; the clipboard blocks are prepared before `EmptyClipboard`; writing a client's configuration checks for a conflicting write; `oh uninstall` removes only its own entries; the Claude Desktop MSIX paths are covered; `claude mcp get` must show a `User`-scope entry; the new binary is copied to `.new` first; the HIL test protects the user's clipboard and mute state.
  - Observation: Windows turns Consumer Control keys into keyboard input with `hDevice = 0`, so the Raw Input guard does not take them for the user.

### M12 - firmware update over USB (OTA) and status LED, firmware 0.4.0

**Goal:** the firmware updates itself through the same CDC port the host uses to control the board, without download mode (`BOOT` + `RESET`, a change of port). A person at the board approves the change. Also the status LED of §5.5 (`firmware/main/led.cpp`).

**Partitions (2 MB flash, `firmware/partitions.csv`):** `nvs` 0x9000/0x4000, `otadata` 0xD000/0x2000, `phy_init` 0xF000/0x1000, `ota_0` 0x10000/0xF0000, `ota_1` 0x100000/0xF0000 (the firmware is about 0x41000). `CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE=y`. A board with firmware older than 0.4.0 needs one flashing in download mode or through the browser flasher (new partition table and `ota_data_initial.bin`); later versions install over OTA.

**Protocol (§6.3):** immediate commands, handled in `rx_task`, outside the action slot.

| cmd | name | request payload (B) | reply data |
|---|---|---|---|
| 0x30 | OTA_BEGIN | `size u32, digest[32]` (36) | `slot_size u32` |
| 0x31 | OTA_DATA | `offset u32, data[1..240]` (5..244) | - |
| 0x32 | OTA_END | - (0) | - |
| 0x33 | OTA_COMMIT | `digest[32]` (32) | `digest[32]` of the running image |
| 0x34 | OTA_ABORT | - (0) | - |

- **Image digest (`digest`):** the SHA-256 that ESP-IDF appends to the end of every app image (the last 32 bytes of the `.bin` file, computed over the rest of the file). `esp_ota_end` checks it against the content, and `esp_partition_get_sha256` of an app partition returns exactly this value. Before sending, the host computes the SHA-256 of the file without its last 32 bytes and compares it with them, and on `OTA_END` the firmware compares the `digest` from `OTA_BEGIN` with the last 32 bytes received. It is not a hash of the whole file.
- Status 0x1B `OTA_FAILED`, data `err u8`: 1 cannot start writing, 2 write error, 3 `digest` mismatch (or `size` bytes did not arrive), 4 image rejected by `esp_ota_end`, 6 nothing to commit (the running image is not waiting for a commit), 7 the running image has a different `digest` than the one in `OTA_COMMIT` (not committed; a reset rolls it back), 8 action refused because the running image is waiting for a commit.
- Event 0xE6 `EVT_OTA`: `result u8` (0 = update abandoned: cancelled, timed out or interrupted; 1 = confirmed, restarting; 2 = the gesture came, but `esp_ota_set_boot_partition` failed, update abandoned).
- `caps` bit 8 (0x100): OTA (firmware 0.4.0+). Older firmware refuses 0x30-0x34 as `UNKNOWN_CMD`.
- **States:** none → transfer (`OTA_BEGIN`) → waiting for confirmation (`OTA_END`) → confirmed (double press of `BOOT`, irreversible) → restart. From the start of the transfer until the restart, actions get `BUSY`.
- `OTA_BEGIN`: only in the current session, with the board armed (otherwise `DISARMED`), when no action is running and nothing is held (otherwise `BUSY`); `size` from 32 (an image has at least its `digest`) to `slot_size` (otherwise `BAD_ARGS`). It abandons a previous transfer or wait. Writing goes through `esp_ota_begin(..., OTA_WITH_SEQUENTIAL_WRITES)`: sectors are erased as they are written, not the whole partition at the start.
- `OTA_DATA`: `offset` equal to the number of bytes written → write and incremental SHA-256. A repeat of the last chunk (the same `offset` and the same bytes, compared with a kept copy of the chunk, e.g. a retransmission) → `OK` with `DUPLICATE`, nothing written. Another `offset`, other data at the same `offset`, or no transfer → `BAD_ARGS`.
- `OTA_END`: bytes written == `size`, the SHA-256 matches, `esp_ota_end` accepts the image → "waiting for confirmation" and `OK`. Otherwise `OTA_FAILED` and the transfer is abandoned. A repeated `OTA_END` (the same session and `seq`, e.g. after a lost reply) in the state "waiting" or "confirmed" → `OK` with `DUPLICATE`.
- `OTA_ABORT`: abandons the transfer or the wait (`EVT_OTA 0` when it was waiting); in the state "confirmed" it no longer changes anything. With no update → `OK`.
- **Timeouts:** a transfer without `OTA_DATA` progress for 5 s → abandoned. The wait for confirmation lasts 60 s, then `EVT_OTA 0`. A new `HELLO`, a DTR drop and a USB disconnect abandon the transfer and the wait (`EVT_OTA 0`), but not the state "confirmed".
- **Confirmation at the board:** a gesture the board uses for nothing else: **two short presses of `BOOT`** (each released before 500 ms, the second started within 1 s of releasing the first). `OTA_END` checks the raw GPIO state of `BOOT`: pressed → `BUSY` (release the button first). Only presses that start after `safety_task` has seen the button released (after debounce) following `OTA_END` count. Gesture → `esp_ota_set_boot_partition` (if it fails: `EVT_OTA 2`, update abandoned), state "confirmed", `EVT_OTA 1`, neutral sequence, `esp_restart()` after 200 ms (a software reset, so the board starts armed). The first press of the gesture interrupts and disarms, as any press does; one press without a second within 1 s, a hold longer than 500 ms (e.g. arming) or no gesture for 60 s → cancel, `EVT_OTA 0`. Pressing `BOOT` during a transfer abandons the transfer. While waiting, the LED blinks white.
- **Commit of the new image and rollback:** the new image starts as `PENDING_VERIFY`. Until it is committed, it accepts only the no-effect actions the host's check uses (relative move (0, 0), `BUTTONS 0`, `KEYS` with no modifiers and no keys); any other action → `OTA_FAILED 8`, also after a leader restart or when the check failed and nobody has pressed `RESET` yet. It is committed (`esp_ota_mark_app_valid_cancel_rollback`) only on `OTA_COMMIT` from the host, which first checked the new firmware: `HELLO` with a new `boot_id` and the version from the image, `STATUS` decoded correctly (25 B, board armed, USB mounted), then reports with no effect on the desktop: relative move (0, 0), `BUTTONS 0`, `KEYS` with empty keys (each answered `OK`; they exercise the HID path of the mouse and the keyboard without sending anything to windows). `OTA_COMMIT` carries the `digest` of the image the host sent. The firmware computes `esp_partition_get_sha256` of the running partition and commits the image only when the two match (otherwise `OTA_FAILED 7`; the image stays `PENDING_VERIFY`, so a reset rolls it back); the reply carries the `digest` of the running image. Outside `PENDING_VERIFY` → `OTA_FAILED 6`, also when the board rolled back to the old image of the same version. A repeated `OTA_COMMIT` (the same session and `seq`, after a lost reply) → the stored reply with `DUPLICATE`. A reset before `OTA_COMMIT` (crash, watchdog, `RESET`, power loss) → the bootloader goes back to the previous image. A complete next OTA cannot be checked before the commit (ESP-IDF refuses `esp_ota_begin` in `PENDING_VERIFY`), so the release test runs two OTA cycles in a row.
- **Flash timings and the TWDT:** `esp_ota_begin`, writing a chunk (with a possible sector erase), `esp_ota_end` and `esp_ota_mark_app_valid_cancel_rollback` run in `rx_task`; `esp_ota_set_boot_partition` (which verifies the image again and writes `otadata`) runs in `safety_task`. The firmware logs the time of each, and the HIL checks the longest; requirement: under 500 ms with a 1 s TWDT. During a flash operation, tasks with code in flash wait (the cache is disabled), so OTA runs only when no action is running.
- **Threat model (§12):** without a physical double press of `BOOT` after the transfer has ended, a gesture used for nothing else, no process, including one of another account with access to the COM port, can change the firmware. The image is not signed: the trust is the same as when flashing from the release bundle (the SHA-256 only checks that the transfer is complete).

**Host:**
- `oh update-firmware [path]`: by default `firmware\open_hands.bin` next to `oh.exe`, i.e. from the unpacked release bundle. `oh install` copies the bundle's `firmware` folder to `%LOCALAPPDATA%\open_hands\bin\firmware`, so the installed `oh` always has the firmware of its own version. The path may point to a `.bin` file or to a folder with `firmware\open_hands.bin` or `open_hands.bin`.
- It checks the image before sending (byte 0xE9, the version from `esp_app_desc_t` at 0x30) and shows "firmware X -> Y".
- It goes through the leader like `oh release` (tools `cli_update_firmware` and `cli_update_wait`, not available to agents over MCP). It refuses when someone holds the lease (`control_busy`) or the firmware lacks `caps` b8 (`firmware_incompatible`, with the hint: flash 0.4.0 once through the flasher). During the update the input tools get `firmware_updating`.
- The update belongs to the CLI connection that started it: when that connection drops or the call is cancelled before the confirmation, the host sends `OTA_ABORT`, also during `cli_update_wait` (the wait checks for cancellation every 200 ms and does not wait for the call to end).
- `EVT_OTA` carries no transfer id: the host empties the event queue before `OTA_BEGIN`, and after `EVT_OTA 0` it still sends `OTA_ABORT` before it lifts the `firmware_updating` block (if `OTA_ABORT` gets no `OK`, the host explicitly drops DTR, because another call may still hold the port, and closes the connection; a DTR drop or the `HELLO` of the next connection ends the board's wait), so a late event of a previous update cannot leave the board waiting for the gesture. When the port disappears before `EVT_OTA 1` (restart), the host reconnects at once; after the restart the version in `HELLO` must match the version of the image (otherwise `update_check_failed`).
- `OTA_DATA` answered `BAD_ARGS` means the board dropped the transfer (`BOOT` pressed while sending, or 5 s without data): `transfer_dropped`.
- When the board cancels (`EVT_OTA 0`), the result says why from the `EVT_KILL 0` events that every press of `BOOT` sends during the wait: no press (60 s passed), one press, or two presses too far apart, with the press times in `boot_presses_ms`.
- Chunks of 240 B, progress on stderr (a 283 KB image transfers in about 7 s). After `OTA_END` the message "press BOOT twice quickly within 60 s (once = cancel)", then a wait for `EVT_OTA` or for the loss of the port (the event can be lost in the USB restart). Then the leader reconnects to the board (up to 20 s) and decides the result from the board, not from the event: a new `boot_id` and the version from the image, the no-effect check (see "Commit of the new image"), `OTA_COMMIT` with the file's `digest`. The same `boot_id` → there was no restart (cancelled, timed out, or `EVT_OTA 2` if it arrived). `OTA_FAILED 6` → the board does not run the new image; `OTA_FAILED 7` → another image runs, nothing was committed. When the check fails: the message "press RESET, the board will go back to the previous firmware". The leader sends the check itself as part of the update (the `firmware_updating` block applies to the agents' tools, not to the leader). Result: the new firmware version or the reason for the failure.

**Tests:**
- Protocol (Rust and C++): vectors for `OTA_BEGIN`/`OTA_DATA`/`OTA_END`/`OTA_COMMIT`/`OTA_ABORT` and `EVT_OTA`, limits (`size` 0, data of 0 and 241 B). Host: a test of reading the `digest` from an image file (the SHA-256 of the content equals the last 32 bytes; a file with altered content is rejected).
- The simulator (`host/proto/src/device.rs`) handles OTA, with test hooks for the gesture (the double press as a ready-made event: the gesture's timing limits and debounce are checked by the HIL on the board, register R13), a single press and a reset (rollback of an image in `PENDING_VERIFY`, also after `OTA_FAILED 7`). Dispatcher tests: a full transfer, a duplicate chunk, other data at the same `offset`, a wrong SHA-256, lost `OTA_END` and `OTA_COMMIT` replies, a lost `EVT_OTA` (the result comes from the reconnection), `firmware_updating` for actions meanwhile, no `caps` b8, a dropped CLI connection → `OTA_ABORT`.
- Bundle: `manifest.json` and `flash.txt` contain `ota_data_initial.bin` at the address from `flasher_args.json` (checked by `tools/release.ps1`).
- Board: flashing 0.4.0 in download mode; the LED colours; the flash operation times from the log (< 500 ms); `oh update-firmware` with the same image: cancel by one press, a hold (arming) does not confirm, `BOOT` held at the moment of `OTA_END` → `BUSY`, the 60 s timeout, confirmation (restart, version, `OTA_COMMIT` with the right SHA-256); two OTA cycles in a row (the release gate); rollback: a test image that answers `HELLO` but refuses `KEYS` (a build flag) is confirmed → the host does not send `OTA_COMMIT`, `RESET` → the board goes back to the previous image, and `OTA_COMMIT` gives `OTA_FAILED 6`; regression `hil_m3`, `hil_m4`, `hil_m5`, `oh selftest`.
- Coverage gaps and their reasons: register R13-R16 (§15).

**Status:** done, tested on Windows 11 with the board: `tools/ci.ps1` (host tests, proto, vectors, C++), `tools/hil_ota.py`, regression `tools/hil_m3.py`, `tools/hil_m4.py`, `tools/hil_m5.py`, `oh selftest`.

### M13 - Linux host

**Goal:** the host runs on a Linux desktop, with the same tools, receipts and guards as on Windows. Two steps.

**Step 1 - the host builds on Linux and lists its tools:**
- `win`, `clip`, `keymap` and `leader` are the Windows implementations. On other systems `src/stub/` replaces them with the same API, and every value they return makes the guards refuse (no input desktop, an elevated foreground window, no layout, no IPC). `shot.rs` is shared: the capture itself is `win::grab`. SHA-256 for the audit and the firmware image comes from the `sha2` crate; `windows-sys` is a Windows-only dependency.
- On other systems `oh mcp` answers `initialize` and `tools/list` exactly as on Windows, and every tool call returns `unsupported_platform` (not retryable, with a hint to run the host on the Windows PC with the board). The other CLI commands exit with the same message. MCP registries can start the server in a Linux container and read its tools.
- The dispatcher tests and the screenshot tests read the Windows desktop, so they run on Windows only. CI builds the host on Linux with `clippy -D warnings` and runs the remaining tests there.
- Tests: the stubs compile against the same callers (`cargo clippy --target x86_64-unknown-linux-gnu`); in a Linux container `oh mcp` answers `initialize`, lists every tool and refuses a call with `unsupported_platform`.

**Step 2 - GNOME on Wayland:**

Current desktop Linux (Ubuntu 25.10+, Fedora) runs GNOME on Wayland only; there is no X11 session to fall back to. A Wayland client cannot read the global pointer position, other clients' windows, the screen or other devices' input, so the host cannot do its readback and guards by itself. Only the compositor (GNOME Shell) can. open_hands therefore ships a **GNOME Shell extension** that gives the host a narrow D-Bus interface; the input itself still goes through the board as real USB HID. Other compositors (KDE, wlroots) and X11 are later steps.

- **The extension** (`linux/gnome-extension/`, uuid `open_hands@sychpl.github.io`, ESM, `shell-version` 45-51, `session-modes` `["user", "unlock-dialog"]` so that it stays loaded on the lock screen and reports it) exports `io.github.SychPL.OpenHands1` at `/io/github/SychPL/OpenHands` on the session bus:

| Member | Returns | Host use (Windows counterpart) |
|---|---|---|
| `Identity()` | `(session s, version s)`: the logind session id of this Shell, the extension version | which desktop the host talks to |
| `SetBoard(serial s)` | - | the board in use (its USB serial, the MAC from `HELLO`): its input devices do not count as the user's |
| `GetPointer()` | `(x i, y i, mods u)`: stage coordinates and the button and modifier mask of the seat | `win::cursor`, `win::os_held` |
| `GetMonitors()` | `a(iiiid)`: x, y, w, h in stage coordinates, scale | `win::monitors`, `win::virtual_screen` |
| `GetFocus()` | `a{sv}`: `id` (the window's stable sequence), `generation` (counts focus changes), `pid`, `users` (true when the process runs entirely as the user, see `elevated_foreground`), `client` (`wayland` or `x11`), `title`, `wm_class`, `rect` | `win::foreground`, `win::foreground_info`, `win::foreground_elevated` |
| `WindowAt(x i, y i)` | `a{sv}`: the same keys for the window whose actor is topmost at the point, or `shell: true` when the topmost reactive actor is Shell chrome (top bar, dash, notification, popup), or empty | `win::window_at` |
| `GetGuardState()` | `(locked b, system_modal b, shell_grab b, shell_key_focus b, active b, generation u, input_count u, focus_generation u, elevated_focus_count u, x11_focus_count u, layout_generation u)`: the lock screen; a Shell system modal dialog (polkit authentication, keyring, end session); a Shell grab or modal (overview, a menu, quick settings, a popup) that takes the input; the stage's key focus is a Shell actor rather than a window; the Shell's logind session is the seat's active one (`Active`; false when the seat shows a text console or another session, or when it cannot be read: the board's input follows the active session); a counter of changes of these states; the number of `UserInput` events so far; the focus generation; how many times the focus has moved to an elevated window (the full predicate of `elevated_foreground` below) and to an X11 window (counted by the extension at the moment of the change, so a brief transition is never missed); a counter of changes of the input source, the XKB model, the XKB options, of every keymap apply (its start and end) and of Mutter's keymap and layout group | `win::input_desktop`, the heartbeat |
| `Screenshot(x i, y i, w i, h i)` | `ay`: PNG of that stage area at full resolution (`Shell.Screenshot.screenshot_area`); an error instead when the guard generation changed while the capture ran, or when the lock screen or a system modal is up | `win::grab` |
| `GetLayout()` | `(type s, model s, layouts s, variants s, options s, group u, applied b)`: the type of the active input source (`xkb` or `ibus`) and the whole keymap GNOME applied, which holds a group of layouts (comma-separated `layouts` and `variants`, as GNOME passes them to XKB) with `group` the active one; with the XKB model and options from the GNOME settings (`xkb-model`, `pc105` when empty; `xkb-options`); the reported model, layout, variant and options are the ones GNOME's keyboard manager has applied, not the requested ones; GNOME applies a keymap asynchronously (`set_keymap_async`), so `applied` is true only when no apply is in flight (the extension counts calls of the keyboard manager's apply), the last apply did not fail (a failed one leaves the manager's keymap ahead of Mutter's), Mutter's keymap description is the one the manager applied (the manager's own `isExternal()` check, for a keymap replaced from outside), Mutter's active layout group is the applied source's group, the applied source is the current one and the applied model and options equal the settings, which also holds after several quick switches | `keymap::foreground_layout` |
| `SetClipboard(text s)`, `ClipboardHolds(text s)` | -, `b`: sets the `CLIPBOARD` selection; tells whether it still holds exactly this text. There is no general read. | `clip::put`, `clip::holds` |
| signal `UserInput()` | an event of any kind from the seat (key, button, motion, scroll, touch, gesture, tablet or pad) whose source device is not the board; an event without a source device counts. Counted per event by a Clutter event filter if the HIL shows that the filter sees events delivered to windows; otherwise per change of Mutter's last input device (`last-device-changed`), with the limit in register R18 | Raw Input guard (`user_interrupt`) |
| signals `FocusChanged(generation u)`, `GuardChanged(generation u)`, `LayoutChanged()` | the focus window changed; the lock, modal, grab or stage key-focus state changed (every change increments the guard generation); the input source changed | the WinEvent hooks |
| `TestStall(ms u)`, `TestCounts()`, `TestFailNextApply()` | test only: block the Shell's main loop; how many user events each source saw (R18); make the next keymap apply fail. They refuse unless `~/.config/open_hands/extension-test` exists. | HIL |

- **Fail closed:** the host watches the extension's bus name, its signals and every call. While an action runs, and also between calls while anything is held (a button from `esp_button down`, keys from `esp_keys`), a heartbeat thread on its own bus connection calls `GetGuardState` every 100 ms, independently of the action's steps; a reply later than 200 ms, any change of the guard `generation` or a `GuardChanged` signal (even when the flags are clear again by the next reply), an `input_count` higher than at the start of the action or hold, a `focus_generation` other than the action's baseline, the name disappearing, a failed call, an `Identity` session other than the host's or a version mismatch give the running action `ABORT` and `RELEASE_ALL` at once, with the reason of the cause (`user_interrupt` for input, `focus_changed` for focus, `secure_desktop` for the lock, a modal, a Shell grab or key focus, and the loss of the extension), held input is released the same way (the owner's next call gets `held_input_released`, §7.3), as a desktop switch does on Windows, and new actions refuse with `unsupported_platform` naming the cause. An action that may change the focus (`esp_keys` with `allow_focus_change`, §8) accepts focus changes as on Windows: while one of its steps runs, the heartbeat does not abort it merely because the focus changed (the other causes still abort), but it aborts and releases when `elevated_focus_count` grew during the step (or `x11_focus_count`, when X11 windows count as elevated) or `shell_key_focus` is set, so a brief move to an elevated window and back during a long `hold_ms` is caught as well; after the step the latest `focus_generation` becomes its baseline, and before the next step the guards check the new focus window (`elevated_foreground`, `shell_key_focus`, `shell_surface`). Within one step the counter cannot tell the intended change from an unrelated one, as on Windows; the check of the resulting window before the next step is what protects. Without `allow_focus_change` any focus change aborts. Before the first HID frame of every action the host makes the same checks once and waits for them: a fresh `GetGuardState` and a fresh read of logind's `Active` (below), both within their deadlines; anything but a clear result refuses the action before any frame. The heartbeat also reads logind's `Active` property of the host's session itself, fresh on every beat (`org.freedesktop.DBus.Properties.Get` on the system bus, 200 ms deadline, no cached proxy value), and a false, failed or late read aborts and releases (`secure_desktop`), so a switch to a text console or another session is caught even when the Shell's copy is stale. The counters make the heartbeat sufficient on its own: the signals only shorten the reaction time, and a dead signal subscription cannot hide a takeover or a focus change for longer than one heartbeat. Calls in the action path have a 200 ms deadline; `Screenshot` has its own deadline of 3 s and does not stop the heartbeat. The board's watchdog (§5.5) stays the last line when the host itself stops.
- **Who may call the extension, and what that protects:** the session bus belongs to the user, and §12 trusts the user's own processes: such a process can start `oh` itself, or edit the extension in the user's home. The extension's check does not change that boundary and the docs say so plainly. What it does: on every method call it reads the sender's credentials from the bus (`GetConnectionCredentials`: `UnixUserID` must be the Shell's uid, `ProcessID` must be a process whose `/proc/<pid>/exe` is the installed `oh`, `~/.local/bin/oh`, or a path listed in `~/.config/open_hands/extension-callers` for development), so other programs, and sandboxed apps that the bus proxy lets through, cannot use it as a screenshot or clipboard service; anyone else gets `org.freedesktop.DBus.Error.AccessDenied`. The top bar shows an open_hands indicator from the first accepted call until that caller's connection closes, and it flashes on every screenshot.
- **Shell surfaces:** input that would reach the Shell instead of an application window is refused with a new error `shell_surface` (retryable): every pointer action that presses or scrolls (`esp_click`, `esp_drag` at both ends, `esp_button down`, `esp_scroll`) at its target point, or at the current point when it has none, where `WindowAt` says `shell`; a release is never refused: `esp_button up` over a Shell surface sends `RELEASE_ALL` (the press happened elsewhere, so the release cannot activate a Shell control) and its receipt says `shell_surface: true`; every pointer and keyboard action while `shell_grab` is set; every keyboard action (`esp_keys`, `esp_type`, `esp_paste`) while `shell_key_focus` is set. Agents work in application windows; Shell surfaces include the notifications where other programs ask for approval (ROADMAP M10).
- **Guards on GNOME:**
  - `secure_desktop`: `locked`, `system_modal` (polkit, keyring, end session) or not `active` (a text console or another session on the seat), GNOME's counterpart of the UAC secure desktop; also the fail-closed cases above.
  - `elevated_foreground`: the focus window, or the window at the target point, belongs to a process with more privileges than the Shell itself, read from `/proc/<pid>/status`: any of the four `Uid:` fields (real, effective, saved, filesystem) or the four `Gid:` fields differs from the Shell's, its `Groups:` include a group the Shell does not have, or its permitted capabilities (`CapPrm:`) are not empty; also a window whose status cannot be read or that has no PID. This covers setuid and setgid programs and programs with file capabilities. Mutter gives Wayland clients' PIDs from the socket credentials. For Xwayland clients Mutter's `get_pid()` must be shown to come from the X server's client credentials (XRes), not from the client-set `_NET_WM_PID`: a HIL test sets a false `_NET_WM_PID` on an X11 window and checks the PID Mutter reports. If Mutter reports the false one, every X11 window counts as elevated unless the user sets the configuration key `allow_xwayland_input` (bool, default `false`, §9; read on every system and used on Linux only), documented as weaker; with it on, a receipt for input into an X11 window carries `x11_pid_unverified: true`. The HIL target then runs as a native Wayland (GTK 4) window, and the HIL runs both settings.
  - `user_input_active`: buttons or modifiers held according to `GetPointer`, as `GetAsyncKeyState` on Windows.
  - `user_interrupt`: the `UserInput` signal. The extension tells the board's devices apart by the USB serial from `SetBoard` (resolved through the device node's sysfs parents), not by VID and PID alone, so a second board or a clone counts as the user.
  - The foreground check compares `id` and `generation`, so two windows with the same PID and title are still different windows.
- **Typing:** the host compiles the keymap with xkbcommon from the rules `evdev` and the model, layouts, variants and options of `GetLayout`, locks the state to its `group`, maps each character to a keycode and modifiers (reverse lookup over the levels of that group), and, as `ToUnicodeEx` does on Windows, verifies every candidate by feeding it to an xkbcommon state and comparing the produced text before sending any frame. Dead keys, compose sequences and `ibus` input methods are refused with `unmappable_text` before the first frame. While `applied` is false the host waits up to 500 ms for it before mapping, and otherwise refuses with the retryable `layout_not_applied` (§10; nothing was typed), so it never verifies against a keymap Mutter has not applied yet. Caps Lock compensation as on Windows (the LED state from `STATUS`). A `LayoutChanged` or `FocusChanged` during typing, or a `layout_generation` other than the one the action started with (so a lost signal cannot hide it), aborts the action, as a layout or focus change does on Windows.
- **Screenshots and coordinates:** stage coordinates (logical pixels) are the screen space on GNOME. The host decodes the PNG from `Screenshot`, scales it to the requested size itself and derives both axis ratios from the PNG's real width and height, not from the requested area. `Monitor.dpi` carries the scale as 96 x scale, so a scale change changes the display generation and stale screenshots are refused. The calibration (§7.4) measures how Mutter maps the absolute HID report, as on Windows.
- **One graphical session:** the host determines its session (`XDG_SESSION_ID`, otherwise the uid's only active graphical session in logind) and refuses with `unsupported_platform` when the uid has more than one active graphical session. The leader's lock and socket live in `$XDG_RUNTIME_DIR/open_hands/<session>/` (folder 0700); the client checks the server's uid with `SO_PEERCRED` and the session in the leader's reply.
- **Clipboard:** `esp_paste` stays opt-in (`paste_enabled`, §7.7). GNOME has no clipboard history of its own, but a clipboard manager (an extension or an app) may keep the pasted text, and there is no common way to exclude one entry; the docs say so (register R17).
- **Host pieces (`src/linux/`, replacing the stubs on Linux):** `win.rs` and `clip.rs` over D-Bus (`zbus`, blocking API, 200 ms timeouts), `keymap.rs` over `xkbcommon`, `leader.rs` as above, the board's port from sysfs (`/sys/class/tty/ttyACM*/device/../idVendor`, `idProduct`, `serial`), paths `$XDG_CONFIG_HOME/open_hands/config.toml` and `$XDG_STATE_HOME/open_hands/`.
- **Installer on Linux:** `oh install` copies the binary to `~/.local/bin/oh` and the extension to `~/.local/share/gnome-shell/extensions/open_hands@sychpl.github.io/` and enables it, registers the server in Claude Code (`claude mcp add-json`, user scope), Codex (`~/.codex/config.toml`) and Cursor (`~/.cursor/mcp.json`), and opens the board's actual port to check access. Without access it prints `sudo usermod -aG dialout $USER` and does not change groups itself; it says that a new login is needed for the extension and for a new group membership.
- **Tests:**
  - Unit: the keymap mapping and verification (`pl`, `us`, `de` with AltGr, a layout with options, a dead key refused), the sysfs port lookup, the leader's socket and session checks, the caller check of the extension (another executable and another uid refused), the PNG scaling and both axis ratios.
  - HIL on a laptop with Ubuntu 26.10 (GNOME 51, Wayland) and the board: `oh selftest`; `tools/hil_m3.py --long`, `hil_m4.py`, `hil_m5.py` against the test window; locking the screen during a long `esp_type` and during a drag (`ABORT`, everything released); disabling the extension during an action (the same); a polkit dialog (`pkexec true`) and a keyring prompt refuse with `secure_desktop`; the overview, quick settings and a notification refuse with `shell_surface`; an X11 window with a false `_NET_WM_PID` and a window of another uid; `esp_button down` and `esp_scroll` over the top bar and a notification refuse with `shell_surface`; `esp_button down` over an application, a move to the top bar, then `esp_button up` releases the button; locking the screen and disabling the extension while `esp_button` holds a button release it; a brief Shell key-focus change during `esp_type` (a search entry opened and closed within 50 ms) stops it; with the signal subscription dropped (a test-only host setting), a touchpad move, a focus change, an input source change (Super+Space) and a change of the XKB model or options during a long `esp_type` still stop it within one heartbeat; typing with a custom XKB model and with options (e.g. `compose:ralt`) produces the expected text; with two input sources (`pl`, `de`) and a group-switching option, typing in the second source produces the expected text; switching to a text console (Ctrl+Alt+F3) during a long `esp_type` and while `esp_button` holds a button stops and releases, also with the extension's `active` forced to true (a test-only host setting ignores it), through the host's own logind read; an action started after switching to a text console (with the extension's `active` ignored) is refused before its first frame; `esp_type` started right after Super+Space types in the new layout, also after two or three quick switches, and after a failed apply (forced by the test-only `TestFailNextApply`, which the test checks took effect) `esp_type` is refused with `layout_not_applied` and sends no frame; `esp_keys` with `allow_focus_change` (Alt+Tab, then typing) completes, the same sequence ending on an elevated or Shell window stops before the next step, a focus change to an elevated window during a long `hold_ms` step stops it at once, and so does a brief one (to the elevated window and back within 20 ms); a window of a setuid program (effective uid 0), of a setgid program and of a program with a file capability counts as elevated; takeover detection: 20 trials each of a single key press, a single touchpad tap and a continuous touchpad move during `esp_type`, and of user and board input alternating within one frame, must all give `user_interrupt` (if the per-event filter does not see window events, the measured detection rate of the fallback goes to R18); without `allow_focus_change` the same focus change stops it; a stalled extension during a long `esp_type` (a test-only setting makes it block the Shell's main loop for 1 s) gives `ABORT`; locking the screen while a screenshot is being captured returns an error, not the image; a full-screen screenshot on the mixed-scale setup stays under its 3 s deadline (measured); scrolling, a touchpad gesture and a key on the laptop's own keyboard during an action give `user_interrupt`; focus moving between two windows with the same title stops `esp_type`; a clipboard paste and its replacement; mixed fractional scales (an external monitor at 100 % next to the laptop panel at 125 %); a screenshot through the extension from a process that is not `oh` is refused.

**Status:** step 1 done; step 2 specified and reviewed (GNOME on Wayland; the first version of the extension in `linux/gnome-extension/`), the host pieces next (ROADMAP M13, issue #4).

### Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Windows maps absolute coordinates only to the primary monitor | the rest of the desktop through relative movement (slower, less precise) | calibration measures the mapping (§7.4); relative fallback (§7.4, not implemented); possibly a digitizer |
| An absolute collection without buttons is not accepted | no absolute mode | variant B (buttons always 0); S0: accepted on Windows 11 |
| `rmcp` changes its API | work on every upgrade | an exact version; a thin `mcp.rs` |
| The MCP host restarts the server process between calls | frequent leader changes, lost lease | check with the clients (M3); if it happens, a detached leader process as a v2 option |
| Raw Input treats synthetic input from other tools as the user | false `user_interrupt` | input with `hDevice = 0` is ignored; a configuration switch to turn the guard off is not implemented |
