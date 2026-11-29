# espmouse — sprzętowa mysz i klawiatura dla agentów AI na ESP32-S3

**Status:** draft v0.1 do review · **Autor:** Mateusz + Claude · **Data:** 2026-11-29
**Wzorzec:** [SonicloudTech/mouse-mcp](https://github.com/SonicloudTech/mouse-mcp) (uMouse MCP, shared-v2)

---

## 1. Cel

Serwer MCP, który daje agentowi AI **prawdziwe urządzenie wejściowe USB HID** (mysz + klawiaturę), zbudowane z taniej płytki ESP32-S3, z aplikacją po stronie PC w Rust. Ma robić to samo co uMouse, czyli ruch, klik, scroll, drag, klawiaturę, wyłączność zadań i współdzielenie jednego urządzenia przez wielu hostów MCP. Ma przy tym usunąć jego główne słabości.

### 1.1 Non-goals (v1)

- Dyktowanie głosowe (u uMouse: mikrofon w myszy → ASR). W v1 go nie ma. Hook na przyszłość opisuje §13.
- BLE HID (klasyczny ESP32 bez natywnego USB). Wspierany jest tylko ESP32-S3 (opcjonalnie S2).
- Weryfikacja efektu w aplikacji. Tak jak w uMouse, receipt potwierdza dostarczenie wejścia, a nie skutek biznesowy. Do weryfikacji dajemy agentowi narzędzie zrzutu ekranu.
- Omijanie zabezpieczeń (anti-cheat, proctoring, CAPTCHA). Nie jest to cel projektu i nie dodajemy funkcji „humanizacji” ruchu pod wykrywanie botów.

---

## 2. Jak działa uMouse i co poprawiamy

### 2.1 Architektura uMouse (shared-v2, ze źródeł)

```
model → host MCP (stdio) → connector → shared daemon (Node, :47192, Streamable HTTP + bearer)
      → worker C++ (sdk-host, zamknięte DLL uMouse SDK) → USB HID raport wendora 0xF0/0xF1
      → firmware myszy → standardowy raport HID myszy/klawiatury → Windows
```

- **Komendy do urządzenia:** 12-bajtowe ramki `03 F0` (mysz: `buttons, dx, dy, wheel`, int8) i `03 F1` (klawiatura boot: `modifiers, 6×usage`). Rolling seq 0x01–0xFF. ACK ramką `0A 17 81 <len> <flag> <seq> <status>`, ale SDK nie paruje ACK, robi to host.
- **Tylko ruch względny.** Kursor trafia w cel przez pętlę zamkniętą: wyślij dx/dy → `GetCursorPos` → popraw. Windows „Enhance Pointer Precision” zmienia wzmocnienie w zależności od prędkości (0.65–2.4 px/count). Stąd 11-kubełkowa krzywa gain uczona online, seed z `SPI_GETMOUSE`/`SPI_GETMOUSESPEED`, decay po 60 s, tryb `precision: high` (≤1 px) i nominalnie 2 ramki (~356 ms) na ruch.
- **Firmware ignoruje ruchy ≤2 counts** („czarna dziura”), dlatego minimalna korekta to 3 counts plus timeout `position_below_device_resolution`.
- **Weryfikacja przycisków:** Raw Input / `GetAsyncKeyState` liczą zbocza down/up i wykrywają przedwczesne puszczenie albo zbocza obce.
- **Wyłączność:** `umouse_control begin/end` daje `control_id`, który dołącza się do każdej akcji. Lease jest per połączenie, sprzątany przy rozłączeniu.
- **Bezpieczeństwo:** na zablokowanym ekranie / UAC / secure desktop akcje są odrzucane. Zaciśnięte klawisze to odpowiedzialność hosta, bo w nagłówku SDK stoi: „firmware watchdog: do potwierdzenia”. `effectConfirmed=false` zawsze.
- **Narzędzia:** `umouse_status`, `umouse_list_devices`, `umouse_input_status`, `umouse_control`, `umouse_mouse_action`, `umouse_input_sequence`, `umouse_voice_*`.
- **Roadmapa uMouse (niezrobione):** mikro-korekty 1–2 counts w firmware, ACK scrolla, **tryb pozycjonowania absolutnego**.

### 2.2 Co robimy lepiej

| Obszar | uMouse | espmouse |
|---|---|---|
| Pozycjonowanie | względne + uczona krzywa balistyczna, 2+ ramek | **absolutne HID (0..32767)**: jedna ramka, akceleracja Windows nie działa; kalibracja liniowa + weryfikacja; względne tylko jako fallback |
| Precyzja | ≤4 px standard, ≤1 px high | cel: **0 px** (rozdzielczość ~5 jednostek HID/px przy 6000 px szer.) |
| Zawieszone klawisze | odpowiedzialność hosta, watchdog „do potwierdzenia” | **watchdog w firmware** (brak heartbeat → release all) + limit czasu przytrzymania |
| Przerwanie awaryjne | brak sprzętowego | **fizyczny kill switch** (przycisk BOOT) + LED stanu |
| Timing klik/double-click/drag | host przez USB, jitter | **wykonywane w firmware** (deterministyczne odstępy) |
| ACK | rolling seq 8-bit, host paruje | seq 16-bit, CRC16, ACK/NACK z kodem błędu, dedupe retransmisji |
| Scroll | brak ACK, tylko pion | ACK, pion + poziom (AC Pan), hi-res opcjonalnie |
| Klawiatura | surowe ramki HID | `type_text` z mapą layoutu (PL programisty, AltGr) + fallback przez schowek; skróty po nazwach (`ctrl+shift+t`) |
| Klawisze multimedialne | brak | Consumer Control (głośność, play, …) |
| Weryfikacja | „patrz samemu” | **narzędzie `screenshot`** z mapowaniem współrzędnych zrzut↔ekran |
| Kod | MIT + zamknięte DLL | 100% otwarte (firmware + host) |
| Hardware | dedykowana mysz uMouse | ESP32-S3 DevKitC-1 (~30 zł) |
| Zdalne sterowanie | ta sama maszyna | **dwa porty USB** w DevKitC: HID na maszynie A, sterowanie z maszyny B (UART) |
| Platforma hosta | Windows x64 | Windows (pełne), Linux X11/macOS (best-effort) |
| Runtime | Node 22 + VC runtime | jeden statyczny plik `.exe` |

---

## 3. Sprzęt

- **Płytka referencyjna:** ESP32-S3-DevKitC-1 (N8R2 lub podobna). Ma dwa złącza USB-C:
  - `USB` (natywne OTG, GPIO19/20) → **komputer sterowany**: HID + CDC,
  - `UART` (mostek CP210x/CH343 na UART0) → **komputer sterujący** (opcjonalnie inny niż sterowany).
- **Kill switch:** przycisk `BOOT` (GPIO0, aktywny niski, wewnętrzny pull-up). Opcjonalnie zewnętrzny przycisk grzybkowy na konfigurowalnym GPIO.
- **LED:** WS2812 na GPIO48 (DevKitC-1 v1.0; w v1.1 GPIO38, konfigurowalne w `config.h`).
- Inne płytki S3/S2 z natywnym USB działają bez UART-bridge'a, wtedy tylko z transportem CDC.

---

## 4. Architektura

```
┌──────────── PC sterujący (może = PC sterowany) ─────────────┐
│ Claude Desktop / Claude Code / Cursor / Codex               │
│        │ stdio (MCP JSON-RPC)                                │
│  espmouse mcp ──TCP 127.0.0.1:47291 + token──┐              │
│  espmouse mcp ───────────────────────────────┤              │
│                                    espmouse daemon           │
│        (1 instancja/użytkownik; serial, heartbeat, lease,    │
│         kalibracja, screenshot, audit log)                   │
└──────────────────────────────────────┬──────────────────────┘
                     USB CDC (ten sam PC) │ lub UART (inny PC)
                                ┌─────────▼─────────┐
                                │   ESP32-S3 fw      │
                                │ parser → executor  │
                                │ watchdog, killsw.  │
                                └─────────┬─────────┘
                          USB HID composite │ (natywny port)
                                ┌─────────▼─────────┐
                                │  PC sterowany (OS) │
                                └───────────────────┘
```

**Funkcje readback** (kursor, zrzut ekranu, okno na pierwszym planie, layout) zawsze wykonuje daemon na **PC sterowanym**. W trybie zdalnym (A≠B) daemon działa na B i nie ma tych danych. Wtedy w v1 dostępne są tylko akcje „na ślepo” plus kalibracja ręczna. Pełny tryb zdalny (lekki agent readback na A) to v2, patrz §13.

---

## 5. Firmware (ESP32-S3)

### 5.1 Stack

- Arduino-ESP32 core ≥ 3.0 (ESP-IDF 5.x, TinyUSB), budowanie przez **PlatformIO** (`pioarduino`) i/lub `arduino-cli`.
- Język: C++17. Moduł `protocol.{h,cpp}` (COBS, CRC, parsowanie) **nie zależy od Arduino**, żeby dało się go skompilować na hoście i testować wektorami wspólnymi z Rustem (§11).

### 5.2 Urządzenie USB (composite)

- VID/PID: `0x303A` (Espressif) / PID z puli testowej Espressif dla prototypu; dla dystrybucji PID z [espressif/usb-pids](https://github.com/espressif/usb-pids). Product string `espmouse`, serial = MAC (hex).
- Interfejsy: **CDC-ACM** (kanał sterowania) + **jeden interfejs HID** z report ID:

| Report ID | Kolekcja | Zawartość |
|---|---|---|
| 1 | Mouse (absolutna) | 5 przycisków (bit), X/Y **absolute** 16-bit `0..32767`, wheel int8 (relative), AC Pan int8 (relative) |
| 2 | Mouse (względna) | 5 przycisków, X/Y int16 `-32767..32767` relative, wheel, AC Pan |
| 3 | Keyboard | modifiers (8 bit), reserved, 6× usage (6KRO); output report LED (Num/Caps/Scroll) |
| 4 | Consumer Control | 1× usage 16-bit |

- **Stan przycisków jest wspólny** dla raportów 1 i 2. Firmware trzyma jeden `buttons_held` i wysyła go w każdym raporcie myszy, niezależnie od trybu.
- Odczyt LED klawiatury (Caps Lock!) z output reportu jest zwracany w `STATUS`, żeby host wiedział, że `type_text` nie wyjdzie WIELKIMI LITERAMI.
- Uwaga: composite z report ID nie działa w trybie boot protocol (BIOS/UEFI). To świadome ograniczenie v1.

### 5.3 Transporty

- CDC (natywne USB) i UART0 (115200–921600 8N1, domyślnie 921600). **Oba czytane równocześnie** tym samym parserem. Odpowiedź idzie tym transportem, z którego przyszło żądanie. Zdarzenia asynchroniczne idą do transportu, który ostatnio wysłał `HELLO`.
- Do konfiguracji (`config.h`): możliwość wyłączenia transportu UART albo CDC.

### 5.4 Model wykonania (FreeRTOS)

- **rx_task** (na transport): bajty → dekoder COBS → `Frame` → walidacja CRC/wersji.
  - Komendy **natychmiastowe** obsługuje bezpośrednio w rx_task, poza kolejką: `HELLO`, `PING/HEARTBEAT`, `STATUS`, `ABORT`, `RELEASE_ALL`.
  - Komendy **akcji** trafiają do kolejki `action_q` (głębokość 8). Pełna kolejka → natychmiastowe `NACK BUSY`.
- **exec_task:** zdejmuje akcję, wykonuje ją (z `vTaskDelay` dla timingu) i między krokami sprawdza `abort_flag` oraz `armed`. Po zakończeniu wysyła `RESP` (OK / ABORTED / DISARMED / ERR).
- **safety_task** (10 ms tick): watchdog, limit przytrzymania, kill switch (debounce 30 ms), LED.
- Każda ścieżka zwalniająca wejście (abort, watchdog, kill, USB suspend/reset) woła jedno `hid_release_all()`: wyzerowanie przycisków myszy, raport klawiatury pusty, consumer 0.

### 5.5 Semantyka bezpieczeństwa (firmware)

| Mechanizm | Zachowanie |
|---|---|
| **Watchdog** | Gdy host nie wysłał żadnej poprawnej ramki od `wd_ms` (domyślnie 1500 ms, ustawiane w `HELLO`, zakres 300–10000) **i** coś jest przytrzymane → `release_all`, zdarzenie `EVT_WATCHDOG`. Gdy nic nie jest przytrzymane, watchdog nic nie robi. Kolejka akcji jest czyszczona. |
| **Max hold** | Każdy przycisk/klawisz trzymany ≥ `max_hold_ms` (domyślnie 30 s) → `release_all`, `EVT_MAX_HOLD`. |
| **Kill switch** | Krótkie wciśnięcie BOOT → `ABORT` + `release_all` + **disarm**. W stanie disarmed każda komenda akcji dostaje `NACK DISARMED`. **Ponowne uzbrojenie wyłącznie fizycznie:** przytrzymanie BOOT przez 2 s. Host nie może się sam uzbroić. Po zasileniu: armed (konfigurowalne `BOOT_ARMED`). |
| **USB suspend / reset hosta** | `release_all`, kolejka czyszczona. |
| **Utrata hosta CDC (DTR spada)** | traktowane jak watchdog natychmiast. |
| **Kolejność** | Akcje wykonują się ściśle FIFO; `ABORT` przerywa bieżącą i czyści kolejkę. |

LED: zielony = armed + host połączony, żółty = armed bez hosta, czerwony = disarmed, niebieski błysk = wykonywanie akcji, fioletowy błysk = watchdog/max hold.

### 5.6 Wykonanie akcji (firmware)

- `MOVE_ABS(x,y)`: jeden raport ID1 z bieżącymi przyciskami.
- `MOVE_REL(dx,dy)` (int16): wysyłane jako raport ID2. Jeśli |d| > `rel_chunk` (domyślnie 127, żeby było zgodnie z balistyką), dzielone na ramki co `report_interval_ms` (domyślnie 8 ms = 125 Hz).
- `CLICK(btn, count, hold_ms, gap_ms)`: down/up z odstępami liczonymi w firmware. Domyślnie hold 40 ms, gap 80 ms. `count` 1..3.
- `DRAG(btn, x0,y0, x1,y1, steps, duration_ms, pre_ms, post_ms)`: abs do startu, down, `pre_ms`, liniowa interpolacja `steps` kroków (abs), `post_ms`, up. Abort w trakcie → `release_all`.
- `WHEEL(v, h, count, interval_ms)`: `count` raportów z `v`/`h` (int8), dzięki czemu „5 ząbków” nie skleja się w jeden raport.
- `KEYS(mods, keys[0..6])`: ustawia stan klawiatury (dla zaawansowanych; podlega max hold).
- `TAP(mods, key, hold_ms)`: down → hold → up.
- `TYPE(per_key_ms, n × (mods,key))`: do 48 par na ramkę. Każda para: raport down → `per_key_ms/2` → up → `per_key_ms/2`. Powtórzenie tego samego klawisza wymaga raportu „up” między nimi i firmware to gwarantuje. Host dzieli dłuższy tekst na wiele ramek.
- `CONSUMER(usage, hold_ms)`.

---

## 6. Protokół ramek host ↔ firmware

### 6.1 Ramkowanie

- Każda ramka: **COBS**-kodowana, zakończona bajtem `0x00`. Maks. rozmiar zdekodowany: 256 B.
- Zdekodowany układ (little-endian):

```
off  size  pole
0    1     ver      = 0x01
1    1     type     (cmd dla żądań; 0x80|cmd dla odpowiedzi; 0xE0.. zdarzenia)
2    2     seq      u16 (host: 1..65535 rosnąco, zawija się z pominięciem 0; zdarzenia: 0)
4    n     payload
4+n  2     crc16    CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF) po bajtach 0..4+n-1
```

- Błędna CRC / nieznana wersja / zła długość: firmware odpowiada `NACK` z `seq` (jeśli da się odczytać), albo cicho odrzuca ramkę. Host liczy to jako błąd transportu.

### 6.2 Odpowiedź

`type = 0x80|cmd`, payload: `status u8` + dane specyficzne dla komendy.

| status | nazwa | znaczenie |
|---|---|---|
| 0x00 | OK | wykonano |
| 0x01 | QUEUED | (opcjonalnie) przyjęto do kolejki, wynik przyjdzie osobno; v1 nie używa |
| 0x10 | BUSY | kolejka pełna |
| 0x11 | DISARMED | kill switch aktywny |
| 0x12 | ABORTED | przerwane (ABORT/kill/watchdog) |
| 0x13 | BAD_ARGS | parametry poza zakresem |
| 0x14 | UNKNOWN_CMD | |
| 0x15 | BAD_FRAME | CRC/długość |
| 0x16 | USB_NOT_READY | interfejs HID niezamontowany przez hosta |
| 0x17 | DUPLICATE | seq już wykonany; zwracany jest zapamiętany wynik (dedupe ostatnich 32 seq) |

**Idempotencja:** firmware pamięta wynik ostatnich 32 `seq` per transport. Retransmisja z tym samym `seq` **nie wykonuje akcji ponownie** i odpowiada zapamiętanym statusem z flagą DUPLICATE. To rozwiązuje problem uMouse („nie ponawiaj ruchu, bo się zsumuje”).

### 6.3 Komendy

| cmd | nazwa | payload żądania | payload odpowiedzi (po status) | kolejka |
|---|---|---|---|---|
| 0x01 | HELLO | `proto_min u8, proto_max u8, wd_ms u16, flags u8` | `proto u8, fw_major/minor/patch u8×3, caps u32, mac[6], max_payload u16, armed u8` | nie |
| 0x02 | PING | – (pełni też rolę heartbeat) | `uptime_ms u32` | nie |
| 0x03 | STATUS | – | `armed u8, buttons u8, mods u8, keys[6], kbd_leds u8, usb_mounted u8, queue_depth u8, last_evt u8, uptime_ms u32` | nie |
| 0x04 | ABORT | – | – | nie |
| 0x05 | RELEASE_ALL | – | – | nie (czyści też kolejkę) |
| 0x10 | MOVE_ABS | `x u16, y u16` (0..32767) | – | tak |
| 0x11 | MOVE_REL | `dx i16, dy i16` | – | tak |
| 0x12 | BUTTONS | `mask u8` (b0 L, b1 R, b2 M, b3 back, b4 fwd) | – | tak |
| 0x13 | CLICK | `button u8, count u8, hold_ms u16, gap_ms u16` | – | tak |
| 0x14 | WHEEL | `v i8, h i8, count u8, interval_ms u16` | – | tak |
| 0x15 | DRAG | `button u8, x0 u16, y0 u16, x1 u16, y1 u16, steps u16, duration_ms u16, pre_ms u16, post_ms u16` | – | tak |
| 0x20 | KEYS | `mods u8, keys[6]` | – | tak |
| 0x21 | TAP | `mods u8, key u8, hold_ms u16` | – | tak |
| 0x22 | TYPE | `per_key_ms u16, n u8, n×(mods u8, key u8)` | `done u8` (ile par wykonano) | tak |
| 0x23 | CONSUMER | `usage u16, hold_ms u16` | – | tak |

`caps` (bitmask): b0 abs mouse, b1 rel mouse, b2 keyboard, b3 consumer, b4 h-wheel, b5 kill switch, b6 UART transport, b7 CDC transport.

### 6.4 Zdarzenia (firmware → host, seq=0)

| type | nazwa | payload |
|---|---|---|
| 0xE0 | EVT_KILL | `armed u8` (0 = rozbrojono, 1 = uzbrojono fizycznie) |
| 0xE1 | EVT_WATCHDOG | `held_buttons u8, held_mods u8` |
| 0xE2 | EVT_MAX_HOLD | jw. |
| 0xE3 | EVT_USB | `mounted u8, suspended u8` |
| 0xE4 | EVT_KBD_LEDS | `leds u8` |

### 6.5 Czasy

- Host wysyła `PING` co 400 ms, gdy jest połączony (niezależnie od akcji).
- Timeout odpowiedzi na akcję: `szacowany_czas_akcji + 500 ms`. Po timeoucie host **retransmituje z tym samym seq** maks. 2 razy (bezpieczne dzięki dedupe), potem `RELEASE_ALL` i błąd `device_timeout`.

---

## 7. Aplikacja PC (Rust)

### 7.1 Układ repo

```
espmouse/
├─ firmware/            PlatformIO + Arduino (src/, include/protocol.h, test/)
├─ host/
│  ├─ Cargo.toml        workspace
│  ├─ proto/            crate: COBS, CRC, ramki, typy komend (no_std-friendly, bez I/O)
│  ├─ espmouse/         bin: daemon + mcp + CLI
│  │  ├─ src/main.rs        clap: `mcp`, `daemon`, `ports`, `status`, `calibrate`, `selftest`
│  │  ├─ src/device.rs      serial (serialport crate), wątek RX, heartbeat, reconnect, mapowanie seq→oneshot
│  │  ├─ src/daemon.rs      IPC server, lease, dispatch narzędzi, idle-exit
│  │  ├─ src/mcp.rs         stdio JSON-RPC (ręcznie, bez SDK), proxy do daemona
│  │  ├─ src/tools/*.rs     implementacje narzędzi
│  │  ├─ src/screen/        geometria pulpitu, kalibracja, zrzuty (xcap), mapowanie współrzędnych
│  │  ├─ src/platform/      windows.rs / linux.rs / macos.rs (kursor, okno fg, secure desktop, schowek)
│  │  ├─ src/keymap/        layouty: us.rs, pl_programmer.rs; parser skrótów
│  │  └─ src/audit.rs       JSONL audit log
│  └─ tests/            testy integracyjne z symulatorem firmware (mock serial)
├─ testvectors/         wspólne wektory protokołu (JSON) dla Rust i C++
└─ lab/                 strona HTML do testów akceptacyjnych (jak acceptance lab uMouse)
```

### 7.2 Zależności (propozycja)

`serialport`, `serde`/`serde_json`, `tokio` (rt-multi-thread, net, sync, time, io-std), `clap`, `xcap` (zrzuty), `image` (skalowanie, JPEG/PNG), `base64`, `arboard` (schowek), `windows` (Win32: `GetCursorPos`, `SetProcessDpiAwarenessContext`, `GetForegroundWindow`, `OpenInputDesktop`, `GetSystemMetrics`, `GetKeyboardLayout`, `GetAsyncKeyState`), `tracing`, `directories`. MCP: **własna implementacja** (stdio JSON-RPC 2.0, protokół `2025-06-18`): `initialize`, `notifications/initialized`, `tools/list`, `tools/call`, `ping`. Mało kodu i brak churnu API SDK. Do rozważenia `rmcp`, jeśli będzie stabilne (pytanie do review).

### 7.3 Daemon

- **Jedna instancja na użytkownika.** Lock: plik `%LOCALAPPDATA%\espmouse\daemon.lock` (exclusive) + nasłuch `127.0.0.1:47291` (port konfigurowalny).
- **Autoryzacja IPC:** losowy 32-bajtowy token w `%LOCALAPPDATA%\espmouse\token` (ACL tylko bieżący użytkownik). Pierwsza linia połączenia: `{"hello":{"token":…, "client":"claude-desktop", "pid":…}}`.
- **IPC:** NDJSON (`{"id","method","params"}` ↔ `{"id","result"|"error"}`), metody 1:1 z narzędziami MCP plus `subscribe_events`.
- **Auto-start:** `espmouse mcp` przy braku daemona uruchamia `espmouse daemon` jako proces odłączony (Windows: `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB`, fallback bez breakaway) i czeka do 3 s na port.
- **Idle exit:** brak klientów przez 5 min → `RELEASE_ALL`, zamknięcie portu, wyjście.
- **Urządzenie:** autodetekcja po USB VID/PID + product `espmouse`, albo `--port COMx`. Po otwarciu `HELLO`; niezgodna wersja protokołu → błąd `firmware_incompatible`. Reconnect co 1 s po utracie. Każde ponowne połączenie zwiększa `device_generation`, a lease i kalibracja są do niej przypięte.
- **Lease (wyłączność):**
  - `esp_control begin(task_id)` → `control_id` (UUID), lease należy do połączenia IPC.
  - **Lease niejawny:** akcja bez `control_id` jest dozwolona, gdy nikt nie trzyma lease. Daemon zakłada wtedy krótki lease (30 s od ostatniej akcji) dla danego połączenia. Upraszcza to proste użycie i nadal chroni przed przeplataniem dwóch agentów.
  - Gdy lease należy do innego połączenia → `control_busy` z `owner: {client, since}`.
  - Rozłączenie właściciela → `RELEASE_ALL` + zwolnienie.
  - `force_release` dostępne **tylko z CLI** (`espmouse release --force`), nie przez MCP.
- **Secure desktop (Windows):** przed każdą akcją `OpenInputDesktop` + nazwa pulpitu ≠ `Default` → odmowa `secure_desktop` (konfigurowalne `allow_secure_desktop=false` domyślnie). Uwaga: sprzętowe HID fizycznie **działa** na UAC/ekranie blokady, więc ta blokada jest polityką hosta, nie ograniczeniem technicznym. Tryb zdalny jej nie egzekwuje (patrz §12).
- **Audit log:** `%LOCALAPPDATA%\espmouse\audit.jsonl`, jedna linia na akcję: czas, klient, narzędzie, argumenty (tekst z `type_text` skrócony/zahashowany przy `redact_text=true`), wynik, czas trwania. Rotacja 10 MB × 3.

### 7.4 Współrzędne i kalibracja (kluczowa różnica wobec uMouse)

- **Przestrzeń ekranu** = piksele fizyczne pulpitu wirtualnego (jak w uMouse, z ujemnymi współrzędnymi przy wielu monitorach). Proces deklaruje `PER_MONITOR_AWARE_V2`.
- Windows mapuje absolutną mysz HID na zakres, który **trzeba zmierzyć** (cały pulpit wirtualny albo monitor główny, zależnie od wersji i sterownika). Dlatego nie zakładamy mapowania, tylko je kalibrujemy:
  1. Wyślij `MOVE_ABS` na 4 punkty (np. 20%/80% × 20%/80% zakresu HID), po każdym odczekaj 30 ms i odczytaj `GetCursorPos`.
  2. Dopasuj per oś `px = a·hid + b` metodą najmniejszych kwadratów. Zapisz `a, b`, reachable rect `[map(0), map(32767)]`, residua.
  3. Sprawdzenie: punkt środkowy, błąd ≤1 px, inaczej `calibration_failed` z danymi.
  4. Wynik trzymany per `(device_mac, geometria_pulpitu_hash)` w `calibration.json`. Zmiana układu monitorów (`WM_DISPLAYCHANGE` / porównanie geometrii przed akcją) wymusza rekalibrację, automatyczną i przezroczystą (~150 ms).
- **Ruch do (x, y):**
  1. Gdy (x, y) leży w reachable rect: `hid = (px − b)/a` zaokrąglone, `MOVE_ABS`, odczyt kursora. Błąd > 0 px → jedna korekta `hid += round(err/a)` (maks. 2). Wynik: `residual`.
  2. Gdy poza zasięgiem (mapowanie tylko na monitor główny): abs do najbliższego punktu krawędzi, potem **względny closed-loop**. Prosty regulator proporcjonalny z gain uczonym per sesja; tu wystarczy, że ruchy będą małe i 1:1. Patrz pytanie otwarte Q3.
- **Linux/macOS:** ta sama kalibracja (X11 `XQueryPointer`, macOS `CGEventGetLocation`). Wayland: brak odczytu kursora, więc tylko kalibracja ręczna przez zrzut ekranu (best-effort, v2).

### 7.5 Zrzuty ekranu i przestrzeń „screenshot”

- `esp_screenshot(monitor|region, max_width=1568, format=jpeg|png, quality=80)` zwraca MCP `image` + metadane `{screenshot_id, origin_x, origin_y, scale, width, height}`.
- Narzędzia myszy przyjmują `coords: "screen" | "screenshot"` + `screenshot_id`. Mapowanie `screen = origin + shot/scale` liczy daemon. Agent nie musi przeliczać współrzędnych, co jest najczęstszym źródłem błędów. Daemon pamięta ostatnie 16 zrzutów (LRU).
- Opcja `cursor: true` dorysowuje znacznik kursora na zrzucie.

### 7.6 Tekst i skróty

- `esp_type(text, method=auto|keys|paste, per_key_ms=12)`:
  - `keys`: mapowanie znak → `(mods, usage)` wg **aktywnego layoutu OS** (Windows: `GetKeyboardLayout` dla wątku okna na pierwszym planie, rozpoznajemy `0x0415` PL programisty i `0x0409` US; inne → `paste`). Polskie znaki przez AltGr (= RightAlt, bo w layoucie PL Windows mapuje AltGr na Ctrl+Alt). `\n` → Enter, `\t` → Tab.
  - `paste`: zapisz poprzednią zawartość schowka → ustaw tekst → `TAP ctrl+v` → przywróć schowek po 300 ms.
  - `auto`: `keys`, jeśli wszystkie znaki są mapowalne i tekst ma ≤ 500 znaków, inaczej `paste`.
  - Przed `keys`: gdy STATUS pokazuje Caps Lock włączony → `TAP CapsLock` przed i po (albo kompensacja Shiftem; pytanie Q5).
- `esp_keys(combo|sequence)`: notacja `"ctrl+shift+esc"`, `"win+r"`, `"alt+f4"`, sekwencje `["ctrl+a","delete"]`, `hold_ms`. Tabela nazw → HID usage w `keymap/names.rs`.

---

## 8. Narzędzia MCP

Prefiks `esp_`. Wszystkie odpowiedzi to JSON (`structuredContent` + tekst), a błędy mają `isError: true` i `{error: "<kod>", message, retryable: bool}`.

| Narzędzie | Opis | Kluczowe parametry |
|---|---|---|
| `esp_status` | Daemon, urządzenie (fw, caps, armed, usb_mounted, generation), kalibracja, lease, ostatnie zdarzenia safety. | – |
| `esp_control` | `begin` / `end` / `status` lease. | `operation`, `task_id`, `control_id` |
| `esp_mouse` | Jedna akcja: `move`, `click`, `double_click`, `down`, `up`, `scroll`, `drag`. | `action`, `x`, `y`, `to_x`, `to_y`, `button` (left/right/middle/back/forward), `count`, `direction` (up/down/left/right), `amount` 1..20, `coords`, `screenshot_id`, `duration_ms`, `control_id`, `request_id` |
| `esp_keys` | Skrót lub sekwencja skrótów. | `combo` \| `sequence[]`, `hold_ms`, `control_id`, `request_id` |
| `esp_type` | Wpisz tekst. | `text` (≤ 10 000), `method`, `per_key_ms`, `control_id`, `request_id` |
| `esp_media` | Consumer: `volume_up/down`, `mute`, `play_pause`, `next`, `prev`. | `key` |
| `esp_screenshot` | Zrzut (§7.5). | `monitor`, `region`, `max_width`, `format`, `cursor` |
| `esp_input_status` | Pozycja kursora, okno fg (pid, exe, tytuł, rect), stan przycisków/klawiszy (OS + firmware), Caps Lock, typ pulpitu. Tylko odczyt. | – |
| `esp_calibrate` | Wymuś kalibrację, zwróć mapowanie i residua. | – |
| `esp_release_all` | Natychmiastowe zwolnienie wszystkiego (dozwolone **zawsze**, również bez lease). | – |

**Receipt akcji** (wspólny kształt):

```json
{
  "outcome": "completed | aborted | failed",
  "action": "click",
  "target": {"x": 960, "y": 540, "coords": "screen"},
  "cursor_before": {"x": 12, "y": 800},
  "cursor_after": {"x": 960, "y": 540},
  "residual": {"dx": 0, "dy": 0},
  "positioning": "absolute | absolute+relative",
  "foreground_before": {"pid": 1234, "exe": "chrome.exe", "title": "…"},
  "window_under_cursor": {"pid": 1234, "exe": "chrome.exe"},
  "firmware": {"status": "OK", "seq": 4711, "duration_ms": 182},
  "effect_confirmed": false,
  "hint": "Zweryfikuj efekt przez esp_screenshot."
}
```

**`request_id`** (opcjonalny): daemon przez 5 min pamięta `request_id → receipt` per klient. Powtórzone wywołanie zwraca ten sam receipt bez ponownego wykonania, czyli idempotencja end-to-end jak `client_request_id` w uMouse.

Opisy narzędzi (pole `description`) muszą jasno mówić modelowi: współrzędne są w pikselach ekranu albo w przestrzeni zrzutu; receipt nie potwierdza efektu; przy `control_busy` nie ponawiać w pętli.

---

## 9. Konfiguracja

`%APPDATA%\espmouse\config.toml` (+ zmienne `ESPMOUSE_*`):

```toml
port = "auto"            # albo "COM7" / "/dev/ttyACM0"
baud = 921600            # tylko UART
ipc_port = 47291
watchdog_ms = 1500
allow_secure_desktop = false
redact_text = true
idle_exit_s = 300
type_default_method = "auto"
screenshot_max_width = 1568
```

Instalacja w kliencie MCP:

```json
{ "mcpServers": { "espmouse": { "command": "C:\\Tools\\espmouse.exe", "args": ["mcp"] } } }
```

Plus `espmouse install --client claude-desktop|claude-code|cursor` dopisuje wpis (z backupem pliku).

---

## 10. Obsługa błędów — kody

`device_not_found`, `device_busy` (port zajęty przez inny proces), `firmware_incompatible`, `device_timeout`, `disarmed`, `usb_not_mounted`, `control_busy`, `control_token_invalid`, `secure_desktop`, `out_of_bounds`, `calibration_failed`, `unknown_screenshot`, `unmappable_text`, `bad_args`, `aborted`. Każdy ma `retryable` i, gdzie ma to sens, `hint` dla modelu (np. `disarmed` → „Użytkownik wcisnął kill switch. Nie ponawiaj, poproś użytkownika”).

---

## 11. Testy

1. **Wektory protokołu** (`testvectors/frames.json`): pary `{opis, struct, bytes_hex}`. Testowane w Rust (`proto` crate) **i** w C++ (`firmware/test`, kompilowane g++ na hoście, bez Arduino). Do tego fuzz dekodera COBS/parsera (cargo-fuzz; libFuzzer dla C++).
2. **Symulator firmware** w Rust (`host/espmouse/tests/sim.rs`): implementacja protokołu po stronie urządzenia (kolejka, dedupe, watchdog, disarm). Testy daemona: retransmisja, timeout, reconnect, lease, idempotencja `request_id`, idle-exit.
3. **Testy jednostkowe:** keymap PL/US (każdy znak `ąćęłńóśźż ĄĆĘŁŃÓŚŹŻ` + ASCII), parser skrótów, mapowanie zrzut↔ekran, kalibracja (dopasowanie z szumem).
4. **HIL / akceptacja** (`lab/index.html`, wzorowane na 32 przypadkach uMouse): ruch abs na 1 px celu (wielomonitor, ujemne współrzędne), klik L/R/M/back/forward, double-click < `GetDoubleClickTime`, scroll V/H z pomiarem `scrollTop/scrollLeft`, drag prostoliniowy, `type_text` PL z porównaniem wartości inputa, skróty, kill switch w trakcie dragu (brak zawieszonego przycisku), odłączenie hosta w trakcie trzymania (watchdog ≤ `wd_ms`+50 ms). Skrypt `espmouse selftest --lab` z raportem JSON.
5. **CI:** GitHub Actions: `cargo test` + `clippy` na `windows-latest`, `ubuntu-latest`, `macos-latest`. Build firmware przez PlatformIO, testy wektorów C++.

---

## 12. Model zagrożeń (skrót)

| Zagrożenie | Mitygacja |
|---|---|
| Agent robi coś szkodliwego | kill switch fizyczny + `esp_release_all`; audit log; lease; odmowa na secure desktop (domyślnie) |
| Inny lokalny proces steruje daemonem | token w pliku z ACL użytkownika; bind tylko 127.0.0.1 |
| Inny proces pisze bezpośrednio do COM | port otwierany na wyłączność przez daemon; **w trybie UART** każdy z dostępem do drugiego komputera ma kontrolę, co trzeba udokumentować. Opcja v2: HMAC ramek kluczem parowanym (Q6) |
| Zawieszony przycisk/klawisz | watchdog fw, max hold, release przy rozłączeniu, USB suspend |
| Urządzenie podszywające się / BadUSB | to jest z definicji urządzenie HID; w README ostrzeżenie, żeby nie zostawiać go wpiętego do cudzych maszyn |
| Wyciek wpisanego tekstu (hasła) w logach | `redact_text=true` domyślnie |
| Omijanie UAC przez agenta | domyślna polityka odmowy; tryb zdalny nie potrafi tego wykryć, co jest udokumentowane |

---

## 13. Roadmapa

- **M0:** protokół + wektory + symulator (bez sprzętu).
- **M1:** firmware: CDC + HID abs/rel/kbd, watchdog, kill switch, LED.
- **M2:** daemon + MCP: status, mouse (abs + kalibracja), keys, release_all, lease, audit.
- **M3:** screenshot + przestrzeń „screenshot”, `type_text` z layoutami, input_status, consumer.
- **M4:** lab + selftest, CI, instalator klientów, release `.exe` + `.bin` (flash przez `esptool` / web flasher ESP Web Tools).
- **v2:** lekki „readback agent” na PC sterowanym w trybie zdalnym, Wi-Fi/WebSocket z parowaniem, HMAC ramek, NKRO, dyktowanie (mikrofon I2S INMP441 na ESP32-S3 → host whisper.cpp → `type_text`; przycisk PTT na GPIO), pióro/digitizer (ciśnienie) dla aplikacji graficznych.

---

## 14. Pytania otwarte (dla reviewera)

- **Q1.** Czy Windows 10/11 mapuje HID mouse z osiami absolute na **cały pulpit wirtualny**, czy na monitor główny? Spec zakłada pomiar (kalibrację) zamiast założenia. Czy strategia fallback abs + rel jest wystarczająca, czy lepiej od razu digitizer (Usage Page 0x0D) z mapowaniem konfigurowalnym w OS?
- **Q2.** Jeden interfejs HID z report ID kontra osobne interfejsy na mysz/klawiaturę: kompatybilność (macOS, BIOS, KVM), limity endpointów TinyUSB na S3.
- **Q3.** Fallback względny poza zasięgiem abs: czy prosty regulator P wystarczy, czy przenieść krzywą balistyczną uMouse (11 kubełków)?
- **Q4.** Własna implementacja MCP stdio kontra `rmcp`: ryzyko rozjazdu ze specyfikacją MCP.
- **Q5.** Caps Lock przy `type_text`: przełączać (efekt uboczny widoczny dla użytkownika) czy kompensować Shiftem?
- **Q6.** Czy HMAC ramek na UART/CDC jest wart złożoności w v1?
- **Q7.** Lease niejawny dla akcji bez `control_id`: czy to nie osłabia ochrony przed przeplataniem w porównaniu z uMouse (który zawsze wymaga `begin`)?
- **Q8.** Odbiór `per_key_ms` w `TYPE`: czy 12 ms (≈ 40 zn./s) jest bezpieczne dla wolnych aplikacji (np. RDP, Electron)? Czy dodać adaptację?
- **Q9.** Detached daemon na Windows z hostów uruchamianych w Job Object (Claude Desktop / MSIX): czy `CREATE_BREAKAWAY_FROM_JOB` wystarczy, czy potrzebny jest Task Scheduler / WMI jak w uMouse?
