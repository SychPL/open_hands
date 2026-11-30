# open_hands (dawniej espmouse) - sprzętowa mysz i klawiatura dla agentów AI na ESP32-S3

**Status:** draft v0.2 (po review Codex r0) · **Autor:** Mateusz + Claude · **Data:** 2026-11-29
**Wzorzec:** [SonicloudTech/mouse-mcp](https://github.com/SonicloudTech/mouse-mcp) (uMouse MCP, shared-v2)
**Poprzednia wersja:** `.specs/review/SPEC-v0.1.md`, review: `.specs/review/codex-spec-r0.md`

---

## 0. Zmiany względem v0.1

| # | Decyzja v0.2 | Powód (znalezisko r0) |
|---|---|---|
| D1 | v1 ma jeden transport sterujący: **CDC na tym samym PC**. UART0 służy do flashowania i logów. Tryb zdalny (A≠B) przechodzi do v2 razem z agentem readback na A. | F1, F4 |
| D2 | Firmware ma **sesję**: `HELLO` tworzy nową, przerywa bieżącą akcję i zwalnia wejście. Ramki starej sesji dostają `STALE_SESSION` i nie odświeżają watchdoga. `boot_id` wykrywa restart firmware. | F1, F2 |
| D3 | **Stop-and-wait:** najwyżej jedna akcja w toku na sesję. Zamiast kolejki 8 akcji i cache 32 `seq` jest jeden slot `{seq, crc payloadu, stan, wynik}` ze stanem `IN_PROGRESS`. | F2, F15 |
| D4 | `exec_task` jest **jedynym właścicielem HID**. Wszystkie ścieżki anulowania tylko zwiększają `cancel_gen` i budzą wykonawcę. Gdy raportu neutralnego nie da się wysłać, urządzenie się rozbraja (`FAULT`). Dochodzi TWDT. | F3 |
| D5 | **Przyciski, wheel i pan tylko w raporcie względnym (ID 2).** Raport absolutny (ID 1) niesie wyłącznie X/Y. Usuwa to podwójne zbocza i „teleport” kursora. | F6 + nowe |
| D6 | **Jawny lease dla każdej akcji wejścia** (jak uMouse). Wygasa po 300 s bezczynności, nigdy w trakcie akcji. `esp_release_all` przerywa akcję, ale nie odbiera lease. | F9, Q7 |
| D7 | IPC przez **named pipe o losowej nazwie** (DACL tylko użytkownik, weryfikacja SID serwera) zamiast TCP i pliku tokena. Nazwę zna tylko profil użytkownika. Procesy tego samego użytkownika są zaufane (§12). | F11, r1 |
| D8 | **Brak daemona w tle.** Liderem zostaje proces `espmouse mcp`, który zdobędzie wyłączny plik blokady w profilu użytkownika (urządzenie + dispatcher w procesie), pozostałe są klientami. Odpadają Job Objects, MSIX i Task Scheduler. | F12, Q9, r1 |
| D9 | MCP przez **`rmcp`** (przypięta dokładna wersja) + `schemars` dla schematów narzędzi. Obsługa `notifications/cancelled` → `ABORT`. | F13, Q4 |
| D10 | Narzędzia rozbite na `esp_move/click/drag/scroll/button`, każde z wymaganymi polami. `screenshot_id` niesie `display_generation`, a nieaktualny zrzut jest odrzucany. Klik z `x,y` nie klika, gdy kursor nie trafił w tolerancję. | F14 |
| D11 | `esp_type` mapuje znaki przez **API layoutu Windows** (`VkKeyScanExW` + weryfikacja `ToUnicodeEx`) zamiast ręcznych tabel US/PL. Caps Lock jest kompensowany Shiftem tylko po weryfikacji. Paste przechodzi do v2. | F14, Q5 |
| D12 | Strażnicy w hoście: zmiana pulpitu (`EVENT_SYSTEM_DESKTOPSWITCH`), zmiana okna fg w trakcie `type`/sekwencji, fizyczne wejście użytkownika z innego urządzenia (Raw Input). Każdy z nich kończy się `ABORT`. | F4 + nowe |
| D13 | Kalibracja na siatce 3×3 + ekstrema. 0 px to cel HIL, nie gwarancja. Receipt zawsze podaje `residual` i `reachable_rect`. | F7 |
| D14 | Firmware na **ESP-IDF 5.x + `esp_tinyusb`** (przypięte wersje) zamiast Arduino. Przed protokołem jest **spike S0** na sprzęcie. | F8, F16 |
| D15 | BOOT to „stop awaryjny firmware”. Po resecie z powodu awarii (panic/WDT/brownout) urządzenie startuje rozbrojone, po power-on uzbrojone. | F5 |
| D16 | v1 = tylko Windows. Consumer Control, paste, Linux/macOS, instalator klientów i UART przechodzą do v2. | F16 |
| D17 | Receipt dostaje `outcome: uncertain`, `steps_done`, `device{boot_id, session, seq}`. Po utracie epoki host nigdy nie ponawia akcji automatycznie. | F10 |
| D18 | M5 (po v1) przenosi z v2 trzy rzeczy: wklejanie przez schowek (`esp_paste`, opt-in, bez przywracania schowka), klawisze multimedialne (`esp_media`, raport Consumer Control, firmware 0.3.0) i instalator klientów (`espmouse install`). Tryb zdalny, Linux/macOS i reszta v2 bez zmian. | M5 |

Odrzucone albo zmodyfikowane sugestie r0 opisuje rejestr w §15.

---

## 1. Cel

Serwer MCP, który daje agentowi AI **prawdziwe urządzenie wejściowe USB HID** (mysz + klawiaturę), zbudowane z taniej płytki ESP32-S3, z aplikacją po stronie PC w Rust. Ma robić to samo co uMouse, czyli ruch, klik, scroll, drag, klawiaturę, wyłączność zadań i współdzielenie jednego urządzenia przez wielu hostów MCP. Ma przy tym usunąć jego główne słabości.

**v1:** Windows 10/11 x64, płytka podłączona do tego samego PC, na którym działa agent.

### 1.1 Non-goals (v1)

- Dyktowanie głosowe. Hook na przyszłość opisuje §13.
- BLE HID. Wspierany jest tylko ESP32-S3.
- Weryfikacja efektu w aplikacji. Receipt potwierdza dostarczenie raportów HID do hosta USB, a nie skutek. Do weryfikacji służy `esp_screenshot`.
- Omijanie zabezpieczeń (anti-cheat, proctoring, CAPTCHA). Nie dodajemy też „humanizacji” ruchu.
- Tryb zdalny (sterowanie z innego PC przez UART) i Linux/macOS. To przechodzi do v2 (§13). Wklejanie przez schowek i klawisze multimedialne doszły w M5 (§7.7, §7.8).
- Gwarancja dokładnie jednego wykonania po restarcie firmware albo zmianie lidera. Taki przypadek kończy się `outcome: uncertain` (§6.5).

---

## 2. Jak działa uMouse i co poprawiamy

### 2.1 Architektura uMouse (shared-v2, ze źródeł)

```
model → host MCP (stdio) → connector → shared daemon (Node, :47192, Streamable HTTP + bearer)
      → worker C++ (sdk-host, zamknięte DLL uMouse SDK) → USB HID raport wendora 0xF0/0xF1
      → firmware myszy → standardowy raport HID myszy/klawiatury → Windows
```

- **Komendy do urządzenia:** 12-bajtowe ramki `03 F0` (mysz: `buttons, dx, dy, wheel`, int8) i `03 F1` (klawiatura boot: `modifiers, 6×usage`). Rolling seq 0x01–0xFF. ACK ramką `0A 17 81 <len> <flag> <seq> <status>`, ale SDK nie paruje ACK, robi to host.
- **Tylko ruch względny.** Kursor trafia w cel przez pętlę zamkniętą: wyślij dx/dy → `GetCursorPos` → popraw. 11-kubełkowa krzywa gain uczona online, seed z `SPI_GETMOUSE`/`SPI_GETMOUSESPEED`, decay po 60 s, tryb `precision: high` (≤1 px), nominalnie 2 ramki (~356 ms) na ruch.
- **Firmware ignoruje ruchy ≤2 counts**, dlatego minimalna korekta to 3 counts plus timeout `position_below_device_resolution`.
- **Weryfikacja przycisków:** Raw Input / `GetAsyncKeyState` liczą zbocza down/up.
- **Wyłączność:** `umouse_control begin/end` daje `control_id`, który dołącza się do każdej akcji. Lease jest per połączenie, sprzątany przy rozłączeniu.
- **Bezpieczeństwo:** na zablokowanym ekranie / UAC / secure desktop akcje są odrzucane. Zaciśnięte klawisze to odpowiedzialność hosta („firmware watchdog: do potwierdzenia”). `effectConfirmed=false` zawsze.
- **Roadmapa uMouse (niezrobione):** mikro-korekty 1–2 counts, ACK scrolla, tryb pozycjonowania absolutnego.

### 2.2 Co robimy lepiej

| Obszar | uMouse | espmouse v1 |
|---|---|---|
| Pozycjonowanie | względne + uczona krzywa, 2+ ramek | **absolutne HID (0..32767)**: jedna ramka, bez balistyki Windows; kalibracja + weryfikacja kursorem; względne tylko poza zasięgiem abs |
| Precyzja | ≤4 px standard, ≤1 px high | cel HIL: 0 px w zasięgu abs; receipt zawsze podaje osiągnięty `residual` |
| Zawieszone klawisze | odpowiedzialność hosta | **watchdog w firmware** + max hold + TWDT + raport neutralny po wznowieniu USB |
| Przerwanie awaryjne | brak sprzętowego | **stop awaryjny firmware** (BOOT) + LED; przerwanie przy fizycznym ruchu użytkownika |
| Timing klik/double-click/drag | host przez USB, jitter | wykonywane w firmware |
| ACK | rolling seq 8-bit, host paruje | sesja + seq 16-bit, CRC16, stop-and-wait, `IN_PROGRESS`, dedupe retransmisji |
| Scroll | brak ACK, tylko pion | ACK, pion + poziom (AC Pan) |
| Klawiatura | surowe ramki HID | `esp_type` przez API layoutu OS (dowolny layout bez dead keys), skróty po nazwach |
| Weryfikacja | „patrz samemu” | `esp_screenshot` z mapowaniem współrzędnych zrzut↔ekran |
| Kod | MIT + zamknięte DLL | 100% otwarte |
| Hardware | dedykowana mysz | ESP32-S3 DevKitC-1 (~30 zł) |
| Runtime | Node 22 + VC runtime + daemon | jeden plik `.exe`, bez procesu w tle |

---

## 3. Sprzęt

- **Płytka referencyjna:** ESP32-S3-DevKitC-1 (N8R2 lub podobna):
  - `USB` (natywne OTG, GPIO19/20) → **komputer sterowany**: HID + CDC (kanał sterowania),
  - `UART` (mostek CP210x/CH343 na UART0) → flashowanie i log debug. W v2 transport zdalny.
- TinyUSB przejmuje PHY natywnego portu, więc znika USB-Serial-JTAG. Flashowanie idzie przez port `UART` albo w trybie download (BOOT + RESET).
- **Stop awaryjny:** przycisk `BOOT` (GPIO0, aktywny niski, pull-up). To funkcja firmware, nie odcięcie sprzętowe. Sprzętowe odcięcie to wyjęcie kabla `USB` (README).
- **LED:** WS2812 na GPIO48 (DevKitC-1 v1.0; v1.1: GPIO38; `sdkconfig`/Kconfig).
- Inne płytki S3 z natywnym USB działają bez zmian, tylko bez logu UART.
- **ESP32-S3-Zero** (Waveshare i klony, ESP32-S3FH4R2): jedno USB-C podłączone do natywnego USB, przyciski BOOT i RESET, WS2812 na GPIO21. Pierwsze wgranie przez natywny port (USB-Serial-JTAG w ROM). Gdy firmware espmouse przejmie USB, kolejne wgranie wymaga trybu download: przytrzymać BOOT, wcisnąć RESET (albo podłączyć kabel z wciśniętym BOOT). Log tylko przez UART0 na pinach (TX = GPIO43) z zewnętrznym przejściówką USB-UART.

---

## 4. Architektura

```
┌──────────────────────────── PC (sterujący = sterowany) ─────────────────────────────┐
│ Claude Desktop        Claude Code         Cursor                                     │
│     │ stdio               │ stdio            │ stdio                                  │
│ espmouse mcp          espmouse mcp       espmouse mcp                                │
│ [LIDER: device,        [klient]           [klient]                                   │
│  dispatcher, lease,      │                   │                                       │
│  kalibracja, audit] ◄────┴─── named pipe ────┘   \\.\pipe\espmouse-<losowe 128 bit>  │
│     │                                                                                │
│     │ USB CDC (COMx, wyłącznie lider)                                                │
└─────┼────────────────────────────────────────────────────────────────────────────────┘
┌─────▼──────────┐
│ ESP32-S3 fw    │ rx_task → slot akcji → exec_task (jedyny właściciel HID)
│ sesja, watchdog│ safety_task: watchdog, max hold, BOOT, LED, TWDT
└─────┬──────────┘
      │ USB HID (ten sam kabel, composite)
      ▼ Windows
```

- Lider obsługuje własnego klienta stdio tą samą ścieżką co klientów z pipe'a (wspólny dispatcher).
- Readback (kursor, zrzuty, okno fg, layout, pulpit) wykonuje lider. W v1 to zawsze ten sam PC, do którego wpięty jest HID.

---

## 5. Firmware (ESP32-S3)

### 5.1 Stack

- **ESP-IDF 6.1** + komponent **`espressif/esp_tinyusb` 2.x** (API `TINYUSB_DEFAULT_CONFIG`, `tinyusb_cdcacm_init`). Dokładne wersje przypina `dependencies.lock` ze spike'a S0. Build lokalnie: CMake + Ninja z ESP-IDF zainstalowanego przez PlatformIO (`spike/build.ps1`). CI: obraz `espressif/idf:v6.1`.
- Uzasadnienie: spec opiera się na `tud_hid_ready()`, `tud_hid_report_complete_cb`, `tud_hid_set_report_cb`, callbackach suspend/resume/mount, TWDT i `esp_reset_reason()`. W IDF wszystko to jest natywne, bez warstwy Arduino i jej własnego taska USB.
- Język: C++17. Komponent `components/protocol` (COBS, CRC, parsowanie, walidacja) **nie zależy od IDF** i kompiluje się g++ na hoście (§11).

### 5.2 Urządzenie USB (composite)

- VID/PID: `0x303A` / PID testowy Espressif dla prototypu, docelowo PID z [espressif/usb-pids](https://github.com/espressif/usb-pids). Product `espmouse`, serial = MAC (hex).
- **Każda zmiana deskryptorów podnosi `bcdDevice`**, bo Windows cache'uje konfigurację urządzenia.
- Interfejsy: **CDC-ACM** (sterowanie) + **jeden interfejs HID** z report ID (1 endpoint IN, opcjonalny OUT dla LED; liczba endpointów do potwierdzenia w S0).

| Report ID | Kolekcja | Zawartość |
|---|---|---|
| 1 | Mouse (absolutna) | X/Y **absolute** 16-bit, logical `0..32767`. **Bez przycisków** (wariant A). Gdy Windows nie zaakceptuje kolekcji bez przycisków, wariant B: 5 przycisków zawsze `0` + padding. |
| 2 | Mouse (względna) | 5 przycisków (bit) + 3 bity padding, X/Y int16 relative `-32767..32767`, wheel int8, AC Pan int8 |
| 3 | Keyboard | modifiers (8 bit), reserved, 6× usage (6KRO); output report LED (Num/Caps/Scroll/Compose/Kana) z ID 3 |
| 4 | Consumer Control (od fw 0.3.0) | jedna 16-bitowa tablica usage, logical i usage `0..0x3FF`; `0` = nic wciśnięte |

- **Dlaczego przyciski tylko w ID 2:** Windows wystawia każdą kolekcję Mouse jako osobne urządzenie i liczy zbocza przycisków osobno dla każdego z nich. Przyciski raportowane w obu kolekcjach dałyby podwójne `down`/`up` (np. fałszywy double-click). Raport abs zawsze niesie pozycję, więc zmiana przycisków przez ID 1 po ruchu względnym przeniosłaby kursor z powrotem na starą pozycję abs. Dlatego klik = `MOVE_ABS` (ID 1), potem przyciski raportem ID 2 z `dx=dy=0`.
- Dokładne bajty deskryptora powstają w S0 i trafiają do `testvectors/hid_descriptor.hex`. Firmware ma test, że deskryptor jest z nimi identyczny.
- Stan LED klawiatury z output reportu trafia do `STATUS` i `EVT_KBD_LEDS`. Czy Windows wysyła stan LED zaraz po enumeracji, sprawdza S0. Firmware od 0.2.0 ustawia w `kbd_leds` bit 7, gdy od zamontowania przyszedł raport LED (odłączenie USB go czyści); bity 0-4 to diody. Dopóki firmware nie dostał żadnego raportu LED, stan Caps jest nieznany i `esp_type` zwraca `caps_state_unknown` (hint: poproś użytkownika o dwukrotne wciśnięcie Caps Lock). `GetKeyState` nie jest fallbackiem, bo w wątku lidera w tle bywa nieaktualny.
- Composite z report ID nie działa w trybie boot protocol (BIOS/UEFI/część KVM). To świadome ograniczenie v1.

### 5.3 Transport

- v1: tylko **CDC**. UART0 to wyłącznie log (`ESP_LOG`) i flashowanie.
- Protokół (sesja w nagłówku, §6.1) jest gotowy na drugi transport w v2. Wtedy `HELLO` z innego transportu przejmuje sesję atomowo (cancel + neutral + nowa sesja).

### 5.4 Model wykonania (FreeRTOS)

- **rx_task:** bajty CDC → dekoder COBS (bufor 260 B; przepełnienie → odrzucenie bajtów do najbliższego `0x00`) → walidacja (wersja, długość, CRC, sesja; błąd CRC/wersji/długości ramki → ramka po cichu odrzucona) → dispatch.
  - Komendy **natychmiastowe** w rx_task: `HELLO`, `PING`, `STATUS`, `ABORT`, `RELEASE_ALL`. Nie dotykają slotu akcji. `HELLO` odpowiada dopiero po potwierdzeniu neutralu (jak `ABORT`), więc akcja nowej sesji nie może wyprzedzić zwolnienia stanu starej.
  - Komendy **akcji** → reguły slotu (§6.2). Akcja przyjęta do wykonania budzi `exec_task`.
- **exec_task: jedyny właściciel stanu HID i jedyny nadawca raportów.**
  - Przed każdym raportem sprawdza `cancel_gen` i czeka na `tud_hid_ready()` maksymalnie 20 ms, sprawdzając w międzyczasie `cancel_gen`.
  - Odstępy czasowe to `xTaskNotifyWait` z timeoutem, nie `vTaskDelay`, więc anulowanie budzi wykonawcę natychmiast.
  - Po anulowaniu wysyła **sekwencję neutralną**: raport 2 z `buttons=0, dx=dy=wheel=pan=0`, raport 3 pusty, raport 4 z usage `0` (fw 0.3.0+). Potem kończy akcję statusem `ABORTED` z powodem.
  - Wynik akcji trafia do slotu tylko wtedy, gdy `session` akcji jest nadal bieżąca. Wykonawca kończący akcję starej sesji po nowym `HELLO` nie nadpisuje pustego slotu nowej sesji.
  - `OK` akcji oznacza, że ostatni raport akcji dostał `tud_hid_report_complete_cb`, czyli host USB go odebrał. Nie oznacza to, że OS albo aplikacja go przetworzyły.
- **safety_task** (tick 10 ms): watchdog, max hold, BOOT (debounce 30 ms), LED, stan USB. **Nigdy nie wysyła HID.** Zwiększa `cancel_gen` z powodem i budzi `exec_task`.
- **`release_all`** = `cancel_gen++` + żądanie sekwencji neutralnej. `ABORT` i `RELEASE_ALL` odpowiadają dopiero po potwierdzeniu wysłania neutralu przez `exec_task` albo po 100 ms ze statusem `FAULT`.
- **Błąd neutralu:** gdy przy zamontowanym USB sekwencji neutralnej nie da się wysłać w 100 ms, urządzenie się rozbraja i wysyła `EVT_FAULT`, a LED miga na czerwono.
- **USB mount/resume:** pierwszym wysłanym raportem jest zawsze sekwencja neutralna.
- **TWDT** (1 s) obejmuje `exec_task`, `safety_task` i `rx_task`. Panic → reset → ponowna enumeracja USB, przy której Windows zwalnia wszystkie przyciski i klawisze urządzenia.

### 5.5 Semantyka bezpieczeństwa (firmware)

| Mechanizm | Zachowanie |
|---|---|
| **Sesja** | `HELLO` tworzy nową sesję (`session_id` u16, losowy start po boocie, potem +1), anuluje akcję, czyści slot i robi `release_all`. Ramki z inną sesją dostają `STALE_SESSION` i **nie odświeżają watchdoga**. |
| **Watchdog** | Brak poprawnej ramki bieżącej sesji przez `wd_ms` (zakres 500–10000, domyślnie 1500, ustawiane w `HELLO`), gdy coś jest przytrzymane **albo** akcja jest w toku → anulowanie + `release_all` + `EVT_WATCHDOG`. Host pinguje także w trakcie akcji. |
| **Max hold** | Stan zostawiony przez `BUTTONS`/`KEYS`/`DRAG` utrzymany ≥ `max_hold_ms` (domyślnie 30 s, liczone od najstarszego trzymanego wejścia) → `release_all`, `EVT_MAX_HOLD`. Działa także w trakcie innej akcji: ta akcja kończy się `ABORTED` (reason 4). Akcje złożone (`CLICK`, `DRAG`, `TAP`, `TYPE`) mają własne, ograniczone czasy (§5.6). |
| **Stop awaryjny (BOOT)** | Krótkie wciśnięcie → anulowanie + `release_all` + **disarm**. W stanie disarmed każda akcja dostaje `DISARMED`. Uzbrojenie **wyłącznie fizycznie**: przytrzymanie BOOT 2 s. Host nie może uzbroić urządzenia. |
| **Stan po starcie** | `esp_reset_reason()` = `POWERON`/`EXT` (przycisk RESET)/`SW`/`USB` → armed (Kconfig `ARMED_ON_POWERON`, domyślnie tak). Każdy inny powód (`PANIC`, `INT_WDT`, `TASK_WDT`, `WDT`, `BROWNOUT`, …) → **disarmed**, LED czerwony, `reset_reason` w `HELLO`/`STATUS`. |
| **USB suspend/reset/unmount** | anulowanie akcji w toku; jej wynik (`ABORTED`, reason 5, z `done` dla `TYPE`) **zostaje w slocie**, więc retransmisja po wznowieniu dostaje ten wynik z `DUPLICATE` zamiast wykonać akcję ponownie. Po resume/mount najpierw neutral. |
| **DTR spada (port CDC zamknięty)** | jak watchdog, natychmiast; sesja unieważniona (potrzebne nowe `HELLO`). |
| **Kolejność** | jedna akcja naraz (stop-and-wait); `ABORT` przerywa bieżącą. |
| **Zawieszenie firmware** | TWDT → reset → re-enumeracja. Ostatnia linia obrony to wyjęcie kabla (README). |

LED: zielony = armed + sesja aktywna, żółty = armed bez sesji, czerwony = disarmed, czerwony migający = `FAULT`, niebieski błysk = akcja, fioletowy błysk = watchdog/max hold.

### 5.6 Wykonanie akcji (firmware)

| Akcja | Raporty | Limity (poza zakresem → `BAD_ARGS`) |
|---|---|---|
| `MOVE_ABS(x,y)` | jeden raport ID 1; **(0,0) wysyłane jako (1,0)**, bo Windows ignoruje raport abs dokładnie (0,0) (zmierzone w S0) | `x,y ≤ 32767` |
| `MOVE_REL(dx,dy)` int16 | raporty ID 2 z bieżącymi przyciskami, po `rel_chunk` (127) counts co `report_interval_ms` (8 ms) | `|d| ≤ 32767` |
| `BUTTONS(mask)` | raport ID 2, `dx=dy=0` | `mask ≤ 0x1F`; podlega max hold |
| `CLICK(btn,count,hold,gap)` | ID 2 down/up | `count 1..3`, `hold_ms 1..2000` (dom. 40), `gap_ms 1..2000` (dom. 80) |
| `DRAG(btn,x0,y0,x1,y1,steps,dur,pre,post)` | ID 1 start, ID 2 down, `pre`, `steps`× ID 1, `post`. **Przycisk zostaje wciśnięty**, puszcza go host przez `BUTTONS` po weryfikacji pozycji (§8). | `steps 1..1000`, `duration_ms ≤ 10000`, `pre/post ≤ 2000`; po zakończeniu podlega max hold |
| `WHEEL(v,h,count,interval)` | `count` raportów ID 2 | `count 1..50`, `interval_ms 1..1000` |
| `KEYS(mods,keys[6])` | ID 3 | podlega max hold |
| `TAP(mods,key,hold)` | ID 3 down/up | `hold_ms 1..2000` |
| `TYPE(per_key_ms, n×(mods,key))` | każda para: down → `per_key/2` → up → `per_key/2`; powtórzony klawisz zawsze z „up” pomiędzy | `n 1..48`, `per_key_ms 2..200` |
| `CONSUMER(usage,count,hold)` | `count`× (ID 4 usage → `hold` → ID 4 `0` → `hold`); kończy się zawsze puszczonym klawiszem | `usage 1..0x3FF`, `count 1..50`, `hold_ms 1..2000` |

`TYPE` zwraca `done` (ile par wykonano), także przy `ABORTED`.

**Konflikty ze stanem przytrzymanym (→ `BAD_ARGS`, nic nie jest wysyłane):** `CLICK` albo `DRAG` przyciskiem, który jest już w `buttons_held`; `TAP` albo `TYPE`, gdy klawiatura ma stan ustawiony przez `KEYS`. Klik innym przyciskiem przy przytrzymanym (np. trzymany lewy, klik prawym) jest dozwolony.

---

## 6. Protokół ramek host ↔ firmware

### 6.1 Ramkowanie

- Ramka: **COBS** + bajt `0x00`. Maks. zdekodowana: 256 B. Maks. zakodowana: 259 B + `0x00` = 260 B.
- Układ zdekodowany (little-endian):

```
off  size  pole
0    1     ver      = 0x02
1    1     type     (cmd dla żądań; 0x80|cmd dla odpowiedzi; 0xE0.. zdarzenia)
2    2     session  u16 (0 w żądaniu HELLO; inaczej bieżąca sesja z odpowiedzi HELLO)
4    2     seq      u16 (host: 1..65535, +1 na każde żądanie, zawija się z pominięciem 0; zdarzenia: 0)
6    n     payload
6+n  2     crc16    CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF) po bajtach 0..6+n-1
```

- Błędna CRC, nieznana `ver`, ramka krótsza niż 8 B → **ciche odrzucenie** (bez odpowiedzi, bo `seq` i `session` są niezaufane). Host wykrywa to timeoutem i retransmituje.
- Nieznany `type` → `UNKNOWN_CMD`. Długość payloadu różna od wymaganej (§6.3; `TYPE`: `3 + 2n`) → `BAD_ARGS`.
- **`seq` akcji:** przydzielając numer nowej akcji, host pomija `seq` ostatniej akcji tej sesji (zawinięcie licznika po ~65 tys. `PING` w długiej sesji), więc nowa akcja nigdy nie trafia w stary slot.
- **Kolejność:** transport (CDC, w v2 także UART) dostarcza bajty w kolejności. Host retransmituje akcję tylko, dopóki nie dostał na nią odpowiedzi. Spóźniona kopia akcji A dociera więc przed akcją B i trafia w slot A (`DUPLICATE`, odpowiedź odrzucana przez hosta).

### 6.2 Odpowiedź i slot akcji

`type = 0x80|cmd`, payload: `status u8, flags u8` (b0 = `DUPLICATE`) + dane komendy.

| status | nazwa | znaczenie |
|---|---|---|
| 0x00 | OK | wykonano (dla akcji: ostatni raport odebrany przez host USB) |
| 0x02 | IN_PROGRESS | retransmisja akcji, która jeszcze trwa; wynik przyjdzie osobną odpowiedzią |
| 0x10 | BUSY | inna akcja (inny `seq`) jest w toku |
| 0x11 | DISARMED | stop awaryjny aktywny |
| 0x12 | ABORTED | przerwane; dane: `reason u8` (1 ABORT, 2 BOOT, 3 watchdog, 4 max hold, 5 USB, 6 nowa sesja/DTR) |
| 0x13 | BAD_ARGS | parametry albo długość poza zakresem |
| 0x14 | UNKNOWN_CMD | |
| 0x16 | USB_NOT_READY | HID niezamontowany albo uśpiony |
| 0x18 | STALE_SESSION | `session` ≠ bieżącej |
| 0x19 | SEQ_REUSE | ten sam `seq` co ostatnia akcja, ale inny CRC payloadu |
| 0x1A | FAULT | nie udało się wysłać sekwencji neutralnej; urządzenie rozbrojone |

**Reguły slotu** (jedna akcja na sesję; `crc_p` = CRC16 payloadu):

| Nadchodzi akcja | Slot pusty / zakończony innym `seq` | Slot: ten sam `seq`, ten sam `crc_p` | Slot: ten sam `seq`, inny `crc_p` |
|---|---|---|---|
| akcja w toku | `BUSY` (gdy inny `seq`) | `IN_PROGRESS` | `SEQ_REUSE` |
| brak akcji w toku | wykonaj, zapisz `{seq, crc_p}` | zapamiętany wynik + `DUPLICATE` | `SEQ_REUSE` |

Slot czyści **wyłącznie** nowe `HELLO` (nowa sesja). Każde inne przerwanie (ABORT, BOOT, watchdog, max hold, USB) zapisuje w slocie wynik `ABORTED` z powodem. Unieważnienie sesji (DTR, nowe `HELLO`) sprawia, że ramki starej sesji dostają `STALE_SESSION`. Komendy natychmiastowe nie zmieniają slotu, więc `PING` nie może wyprzeć wyniku. Bez nowego `HELLO` akcja z danym `seq` wykonuje się więc najwyżej raz.

### 6.3 Komendy

| cmd | nazwa | payload żądania (B) | dane odpowiedzi (po `status, flags`) |
|---|---|---|---|
| 0x01 | HELLO | `proto_min u8, proto_max u8, wd_ms u16, flags u8` (5) | `proto u8, fw u8×3, caps u32, mac[6], max_payload u16, armed u8, boot_id u32, session u16, reset_reason u8` |
| 0x02 | PING | – (0) | `uptime_ms u32` |
| 0x03 | STATUS | – (0) | `armed u8, buttons u8, mods u8, keys[6], kbd_leds u8 (b0-4 diody, b7 raport LED odebrany, fw ≥ 0.2.0), usb u8 (b0 mounted, b1 suspended), slot_seq u16, slot_state u8 (0 pusty, 1 w toku, 2 zakończony), slot_status u8, last_evt u8, uptime_ms u32, boot_id u32, reset_reason u8` |
| 0x04 | ABORT | – (0) | – |
| 0x05 | RELEASE_ALL | – (0) | – |
| 0x10 | MOVE_ABS | `x u16, y u16` (4) | – |
| 0x11 | MOVE_REL | `dx i16, dy i16` (4) | – |
| 0x12 | BUTTONS | `mask u8` (1) | – |
| 0x13 | CLICK | `button u8, count u8, hold_ms u16, gap_ms u16` (6) | – |
| 0x14 | WHEEL | `v i8, h i8, count u8, interval_ms u16` (5) | – |
| 0x15 | DRAG | `button u8, x0 u16, y0 u16, x1 u16, y1 u16, steps u16, duration_ms u16, pre_ms u16, post_ms u16` (17) | – |
| 0x20 | KEYS | `mods u8, keys[6]` (7) | – |
| 0x21 | TAP | `mods u8, key u8, hold_ms u16` (4) | – |
| 0x22 | TYPE | `per_key_ms u16, n u8, n×(mods u8, key u8)` (3+2n) | `done u8` |
| 0x23 | CONSUMER | `usage u16, count u8, hold_ms u16` (5) | – |

`button`: 1 L, 2 R, 3 M, 4 back, 5 fwd. `caps` (bitmask): b0 abs mouse, b1 rel mouse, b2 keyboard, b3 consumer control (fw 0.3.0+), b4 h-wheel, b5 BOOT stop. Bity 6, 7 są zarezerwowane dla v2 (UART, drugi transport). Starszy firmware odrzuca `CONSUMER` jako `UNKNOWN_CMD`; host sprawdza b3 przed wysłaniem.

### 6.4 Zdarzenia (firmware → host, `seq=0`, `session` = bieżąca)

| type | nazwa | payload |
|---|---|---|
| 0xE0 | EVT_KILL | `armed u8` (0 rozbrojono, 1 uzbrojono fizycznie) |
| 0xE1 | EVT_WATCHDOG | `held_buttons u8, held_mods u8` |
| 0xE2 | EVT_MAX_HOLD | jw. |
| 0xE3 | EVT_USB | `mounted u8, suspended u8` |
| 0xE4 | EVT_KBD_LEDS | `leds u8` |
| 0xE5 | EVT_FAULT | `code u8` |

### 6.5 Czasy i niepewność

- `PING` co `wd_ms/4` (domyślnie 375 ms) przez cały czas połączenia, także w trakcie akcji.
- Komenda natychmiastowa: timeout 300 ms. Trzy kolejne nieudane `PING` → link zerwany → reconnect.
- Akcja: timeout = `szacowany_czas + 500 ms`. Po timeoucie **retransmisja z tym samym `seq`** (maks. 2). `IN_PROGRESS` przedłuża oczekiwanie o 500 ms, łącznie najwyżej `2×szacowany_czas + 2 s`. Potem `RELEASE_ALL` i receipt `outcome: uncertain`, błąd `device_timeout`.
- **Reconnect:** nowe `HELLO`. Akcja, która była w toku przed zerwaniem, dostaje `outcome: uncertain` (zmiana `boot_id` = restart firmware; ten sam `boot_id` = akcja mogła się wykonać). **Host nigdy nie ponawia jej automatycznie.**
- `device_generation` rośnie przy każdym udanym `HELLO`. Kalibracja jest do niej przypięta i zostaje zweryfikowana przy pierwszej akcji pozycyjnej.

---

## 7. Aplikacja PC (Rust)

### 7.1 Układ repo

```
espmouse/
├─ SPEC.md
├─ spike/               S0: minimalny firmware + skrypt pomiarowy (zostaje jako dokumentacja pomiarów)
├─ firmware/            projekt ESP-IDF
│  ├─ main/             app_main, rx/exec/safety, usb_descriptors.c, led.c
│  ├─ components/protocol/   COBS, CRC, ramki, walidacja (bez IDF)
│  └─ test/             testy protocol na hoście (g++)
├─ host/
│  ├─ Cargo.toml        workspace
│  ├─ proto/            crate: COBS, CRC, ramki, typy komend (bez I/O)
│  └─ espmouse/         bin
│     ├─ src/main.rs        CLI: mcp, status, calibrate, release, selftest, ports
│     ├─ src/device.rs      serial (wątek), HELLO, PING, retransmisja, reconnect, seq→oneshot
│     ├─ src/leader.rs      named pipe, elekcja lidera, weryfikacja SID
│     ├─ src/dispatch.rs    lease, request_id, receipts, strażnicy
│     ├─ src/mcp.rs         rmcp: definicje narzędzi
│     ├─ src/screen.rs      geometria, kalibracja
│     ├─ src/shot.rs        zrzuty (GDI) i przestrzeń zrzutu, we froncie MCP
│     ├─ src/config.rs      config.toml + ESPMOUSE_*
│     ├─ src/win.rs         kursor, okno fg, pulpit, WinEvent hooki, Raw Input
│     ├─ src/keymap.rs      VkKeyScanExW/ToUnicodeEx, scancode→HID usage, nazwy klawiszy
│     └─ src/audit.rs       JSONL + rotacja
│     └─ src/sim.rs, dispatch_tests.rs   symulator firmware jako port, testy dispatchera
├─ testvectors/         frames.json, hid_descriptor.hex
└─ tools/               testy HIL na oknie hil_target.py (hil_m3/m4, leader_e2e, mcp_e2e, hil_guards), release.ps1
```

### 7.2 Zależności

`tokio` (rt-multi-thread, net, sync, time, io-std, io-util; named pipe z `tokio::net::windows::named_pipe`), `serialport` (blokujący, na osobnym wątku), `serde`/`serde_json`, **`rmcp`** (dokładna wersja, `=x.y.z`, tylko server + stdio), `schemars`, `clap`, `xcap`, `image`, `base64`, `windows` (Win32), `tracing`, `directories`, `uuid`. Schowek (`esp_paste`) przez Win32 API z `windows-sys`, bez `arboard`.

### 7.3 Proces, IPC, lease, strażnicy

**Elekcja lidera (zamiast daemona):**
- Każdy `espmouse mcp` próbuje otworzyć `%LOCALAPPDATA%\espmouse\leader.lock` na wyłączność (`CreateFile`, share mode 0). System zwalnia blokadę przy śmierci procesu. Inni użytkownicy nie mają dostępu do profilu, więc nie mogą jej zająć.
  - Sukces → **lider**: tworzy pipe `\\.\pipe\espmouse-<128 bit losowe>` z `first_pipe_instance(true)`, `reject_remote_clients(true)` i DACL tylko dla SID-u użytkownika. Nazwę zapisuje atomowo (zapis do pliku tymczasowego + rename) w `%LOCALAPPDATA%\espmouse\leader.json` razem z PID. Potem otwiera COM na wyłączność, ustawia DTR, wysyła `HELLO` i uruchamia dispatcher. Własnego klienta stdio obsługuje w procesie tą samą ścieżką.
  - Blokada zajęta → **klient**: czyta `leader.json`, łączy się z pipe'em (do 2 s, gdy lider dopiero startuje) i sprawdza, czy serwer należy do tego samego użytkownika (`GetNamedPipeServerProcessId` → token procesu → SID). Inny SID → błąd `ipc_untrusted_server`.
  - Losowa nazwa znana tylko z profilu użytkownika sprawia, że inny użytkownik nie może zawczasu zająć pipe'a. Sprawdzenie SID zostaje jako druga linia obrony.
- **Wyjście lidera** (zamknięcie jego hosta MCP): pipe i COM się zamykają, DTR spada i firmware robi `release_all`. Klienci dostają zerwanie pipe'a: akcje w toku → `uncertain`, lease przepadają (`control_lost`), nowa elekcja po losowym opóźnieniu 0–250 ms.
- Stan lease i cache `request_id` żyje w pamięci lidera. Kalibracja jest w pliku `%LOCALAPPDATA%\espmouse\calibration.json`.
- Komendy CLI (`status`, `calibrate`, `release`, `selftest`) łączą się z liderem albo same zostają liderem tymczasowym.
- Wymaganie: hosty MCP utrzymują proces serwera stdio przez całą sesję. Tak robią Claude Desktop, Claude Code i Cursor (do potwierdzenia w M3).

**Urządzenie:** autodetekcja po VID/PID + product `espmouse` albo `--port COMx`. Niezgodny protokół → `firmware_incompatible`. Reconnect co 1 s.

**Lease:**
- Każde narzędzie wejścia wymaga `control_id` z `esp_control begin(task_id)`. Brak → `control_required` (hint: wywołaj `esp_control begin`).
- Lease należy do pary (połączenie, `control_id`). Inne połączenie albo inny `control_id` → `control_busy` z `owner: {client, task_id, since, idle_s}`. Nie ponawiać w pętli.
- Wygasa po `lease_idle_s` (domyślnie 300 s) od końca ostatniej akcji. **Nigdy w trakcie akcji.** Rozłączenie właściciela → `release_all` + zwolnienie.
- `esp_release_all` jest dozwolone **zawsze** i dla każdego: `ABORT` + `RELEASE_ALL`. Akcja właściciela w toku kończy się `aborted` (`abort_reason: released_by_other`), ale **lease zostaje u właściciela**, więc nikt nie może go w ten sposób przejąć.
- **Utrata przytrzymania:** lider pamięta wejście przytrzymane przez właściciela lease (`esp_button down`, klawisze z `KEYS`). Gdy zwolni je ktoś inny niż właściciel (`esp_release_all` innego klienta, `EVT_WATCHDOG`, `EVT_MAX_HOLD`, BOOT, reconnect), następne wywołanie właściciela dostaje jednorazowo błąd `held_input_released` z listą zwolnionych przycisków/klawiszy i nie wykonuje się. Dzięki temu drag nie jest kontynuowany bez wciśniętego przycisku.
- Odebranie cudzego lease: tylko CLI `espmouse release --force`.
- Nieznany `control_id` przy braku lease → `control_lost` (lease wygasł albo zmienił się lider). Lease jest sprawdzany ponownie, gdy akcja doczeka się swojej kolejki. `esp_control end` czeka na akcję w toku, a przyciski przytrzymane przez `esp_button` puszcza.
- Przerwanie akcji (strażnik, anulowanie MCP, `esp_release_all`, rozłączenie właściciela): host czeka na swoje `ABORT` i wysyła `RELEASE_ALL`, zanim następna akcja może ruszyć. Raport, który wyszedł tuż przed `ABORT`, nie zostaje więc przytrzymany, a spóźnione `ABORT` nie trafia w następną akcję.

**Strażnicy (Windows), aktywni w liderze:**
- **Secure desktop:** przed każdą akcją i między ramkami `TYPE`: `OpenInputDesktop`. Błąd (np. `ACCESS_DENIED` na pulpicie Winlogon/UAC) albo nazwa ≠ `Default` → `secure_desktop`. Dodatkowo hook `EVENT_SYSTEM_DESKTOPSWITCH` → natychmiastowy `ABORT` akcji w toku. `allow_secure_desktop=false` domyślnie.
- **Zmiana okna fg:** w trakcie `esp_type` i między krokami sekwencji `esp_keys` (od drugiego kroku) zmiana okna fg (`EVENT_SYSTEM_FOREGROUND`) → `ABORT`, błąd `focus_changed` z `steps_done`. Dla `esp_keys` można to wyłączyć (`allow_focus_change: true`, np. `alt+tab` w sekwencji).
- **Okno fg z wyższym poziomem integralności:** gdy proces okna na pierwszym planie ma wyższy integrity level niż lider (albo nie da się go odczytać, bo `OpenProcessToken` zwraca błąd dostępu), lider odmawia akcji wejścia: `elevated_foreground` (konfigurowalne `allow_elevated_foreground=false` domyślnie). Powody: UIPI ukrywa wtedy przed liderem stan klawiszy (`GetAsyncKeyState` zwraca 0) i część Raw Input, więc strażnicy poniżej są ślepi; a agent sterujący oknem administratora to i tak wysokie ryzyko. Kontrola działa przed akcją i w jej trakcie: hook `EVENT_SYSTEM_FOREGROUND` sprawdza każde nowe okno fg, a przejście na okno podwyższone (np. w trakcie długiego dragu) daje `ABORT`. Przy włączonej opcji receipt ma `guards_degraded: true`.
- **Wejście użytkownika przed akcją:** przed każdą akcją wejścia lider porównuje `GetAsyncKeyState` (Shift, Ctrl, Alt, Win, przyciski myszy) ze stanem firmware ze `STATUS`. Modyfikator albo przycisk wciśnięty w OS, którego firmware nie trzyma, oznacza inne urządzenie. Lider czeka do 500 ms na zwolnienie, potem zwraca `user_input_active` bez wykonania. Chroni to np. przed `esp_type` przy fizycznie trzymanym Ctrl. Wiarygodne tylko, gdy okno fg nie jest podwyższone (punkt wyżej).
- **Przejęcie przez użytkownika:** Raw Input (`RIDEV_INPUTSINK`, mysz i klawiatura) na ukrytym oknie. Wejście z urządzenia innego niż espmouse (po nazwie urządzenia z VID/PID; `hDevice ≠ 0`) w trakcie akcji → `ABORT`, błąd `user_interrupt` (hint: użytkownik przejął sterowanie, zapytaj zanim wznowisz). To samo wejście **między wywołaniami, gdy właściciel trzyma przycisk** (`esp_button down`) → `release_all`, a następne wywołanie właściciela dostaje `user_interrupt`. Lease zostaje. Wejście syntetyczne (`hDevice = 0`) jest ignorowane.

**Audit log:** `%LOCALAPPDATA%\espmouse\audit.jsonl`, jedna linia na akcję: czas, klient, narzędzie, argumenty (tekst z `esp_type` zastąpiony długością i SHA-256 przy `redact_text=true`), outcome, czas. Rotacja 10 MB × 3 (sprawdzenie rozmiaru przed zapisem, rename `.1`/`.2`).

### 7.4 Współrzędne i kalibracja

- **Przestrzeń ekranu** = piksele fizyczne pulpitu wirtualnego (ujemne współrzędne przy wielu monitorach). Proces deklaruje `PER_MONITOR_AWARE_V2`, żeby `GetCursorPos` i geometria monitorów były w pikselach fizycznych. Nie wpływa to na mapowanie HID.
- Mapowania abs HID na ekran **nie zakładamy** (monitor główny czy cały pulpit wirtualny, sprawdza S0). Mierzymy je:
  1. Lider sprawdza `geometry_hash` (prostokąty i DPI monitorów z `EnumDisplayMonitors`) przed każdą akcją pozycyjną i na `WM_DISPLAYCHANGE`. Zmiana albo brak kalibracji dla `(mac, geometry_hash)` → kalibracja w ramach bieżącej akcji (wymaga lease, bo rusza kursorem).
  2. `MOVE_ABS` na siatkę 3×3 (10/50/90%) + punkty `0` i `32767` na obu osiach. Po każdym ruchu lider odpytuje `GetCursorPos` do stabilizacji (2 identyczne odczyty co 5 ms, maks. 50 ms).
  3. Dopasowanie per oś `px = a·hid + b` (najmniejsze kwadraty), `reachable_rect = [map(0), map(32767)]` przycięty do pulpitu wirtualnego. Residuum siatki > 1 px → `calibration_failed` z pomiarami (np. aktywny `ClipCursor`).
  4. Na koniec kalibracji kursor wraca do pozycji sprzed kalibracji.
- **Ruch do (x, y):**
  1. W `reachable_rect`: `hid = round((px − b)/a)`, `MOVE_ABS`, odczyt kursora; błąd → korekta `hid += round(err/a)`, maks. 2.
  2. Poza zasięgiem: abs do najbliższego punktu krawędzi `reachable_rect`, potem względny regulator P: `krok = round(err/g)` counts na oś, wysyłany jako `MOVE_REL` (firmware dzieli go na raporty ≤127 counts co 8 ms), `g` (px/count) startuje od 1 i jest aktualizowany z ostatniego kroku (Δpx/Δcount, zakres 0,2–5), maks. 8 iteracji.
  3. Wynik: `residual`, `positioning: absolute | absolute+relative`.
- **0 px to cel testów HIL, nie gwarancja.** Receipt zawsze raportuje osiągnięty `residual`.

### 7.5 Zrzuty ekranu

- `esp_screenshot(monitor | region{x,y,w,h w px ekranu}, max_width=1568, format=jpeg|png, quality=80, cursor=false)` → MCP `image` + `{screenshot_id, origin_x, origin_y, scale, width, height, display_generation}`.
  - `origin_*` = lewy górny róg uchwyconego obszaru w px ekranu, `scale = width / szerokość_obszaru_px` (jednakowa w obu osiach).
  - Region musi leżeć na jednym monitorze, inaczej `bad_args`.
- Narzędzia pozycyjne przyjmują `coords: "screen" | "screenshot"` + `screenshot_id`. Mapowanie: piksel obrazu `i` pokrywa ekran `[i/scale, (i+1)/scale)`, cel to jego środek: `screen = origin + floor((img + 0.5) / scale)`. Zmiana układu monitorów od zrzutu → `stale_screenshot` (`display_generation` = skrót listy monitorów). Pamiętanych jest 16 ostatnich zrzutów, starszy → `unknown_screenshot`.
- Zrzuty i tłumaczenie współrzędnych żyją w procesie frontu MCP, nie w liderze: obraz nie przechodzi przez pipe, `screenshot_id` jest prywatny dla klienta, a lider odrzuca `coords: "screenshot"` (`bad_args`), bo dostaje już piksele ekranu. Domyślny zrzut: monitor główny. Parametr `cursor` nie jest zaimplementowany (kursor nie jest rysowany).
- Zrzut nie wymaga lease.

### 7.6 Tekst i skróty

- **`esp_type(text ≤ 10 000, per_key_ms=12)`**, w v1 tylko przez klawisze:
  1. Layout = `GetKeyboardLayout` wątku okna na pierwszym planie (pełny HKL, nie tylko język).
  2. Znak → `VkKeyScanExW(ch, hkl)` → `(vk, shift_state)`. `-1` → znak niemapowalny (np. wymaga dead key).
  3. Modyfikatory: Shift → LShift; Ctrl+Alt (poziom AltGr) → LCtrl + RAlt (tak jak Windows sam generuje AltGr).
  4. Weryfikacja: `ToUnicodeEx(vk, scancode, stan z modyfikatorami i bieżącym Caps Lock, flags=0x4)` musi dać dokładnie ten znak. Gdy nie daje, próbujemy z odwróconym Shiftem (kompensacja Caps Lock). Gdy nadal nie daje → niemapowalny. Flaga `0x4` nie zmienia stanu klawiatury jądra (Windows 10 1607+).
  5. `vk` → scancode (`MapVirtualKeyExW(..., MAPVK_VK_TO_VSC_EX, hkl)`) → HID usage ze statycznej tabeli (~110 pozycji, niezależna od layoutu).
  6. Jakikolwiek znak niemapowalny → błąd `unmappable_text` z listą znaków, **zanim** cokolwiek zostanie wpisane.
  7. `\n` → Enter, `\r\n` → jeden Enter, `\t` → Tab.
  8. Stan Caps Lock: z LED firmware (§5.2), odświeżany `STATUS` tuż przed wpisywaniem. **Host nigdy nie przełącza Caps Lock.**
  9. Podział na ramki `TYPE` po ≤48 par. Między ramkami działają strażnicy secure desktop i fg oraz kontrola, że HKL okna fg się nie zmienił (zmiana → `ABORT`, `layout_changed`). Przerwanie → `steps_done`.
- `per_key_ms`: 2..200, domyślnie 12. W opisie narzędzia rekomendacja ≥30 dla RDP/VM/Electron. Bez adaptacji w v1.
- IME (CJK) i znaki składane przez dead keys (np. `ê` jako `^` + `e`) są poza v1, co opisuje dokumentacja. Wyjątek: znak, który jest własnym znakiem martwego klawisza (np. `~` na polskim programisty), idzie jako ten klawisz + Spacja.
- **`esp_keys(combo | sequence[], hold_ms)`:** notacja `"ctrl+shift+esc"`, `"win+r"`, `"alt+f4"`, sekwencje `["ctrl+a","delete"]`. Nazwy klawiszy specjalnych → HID usage (`keymap.rs`). Litery i cyfry w skrótach mapowane przez layout (`VkKeyScanExW`), więc `ctrl+z` trafia w klawisz z literą Z na każdym layoucie.

### 7.7 Schowek (`esp_paste`, M5)

- **`esp_paste(text ≤ 100 000 znaków, combo = "ctrl+v")`** wkleja tekst przez schowek Windows. Przez schowek przechodzi każdy znak Unicode (emoji, CJK, znaki z dead keys), a długi tekst trwa tyle co jeden skrót. **Opt-in:** wymaga `paste_enabled = true` (§9), domyślnie `paste_disabled`, bo schowek jest wspólny dla całej sesji użytkownika i wklejenie go nadpisuje.
  1. Strażnicy jak przed każdą akcją wejścia (§7.3). Okno fg ustalone na starcie (jak w `esp_type`): zmiana przed wciśnięciem skrótu → `focus_changed`, nic nie wklejone.
  2. Tekst: `\r\n` i samotne `\n` → `\r\n` (konwencja `CF_UNICODETEXT`). Znak NUL → `bad_args`.
  3. Lider otwiera schowek własnym oknem message-only (`OpenClipboard`; zajęty przez inny program → ponawianie co 20 ms do 500 ms, potem `clipboard_busy`), `EmptyClipboard`, `SetClipboardData(CF_UNICODETEXT)` z gotowymi danymi (bez delayed rendering) oraz formaty, które wyłączają tekst z historii i synchronizacji schowka: `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory` = 0 i `CanUploadToCloudClipboard` = 0 (DWORD). Potem `CloseClipboard` i zniszczenie okna: lider nie jest właścicielem schowka dłużej niż trwa zapis, więc nie blokuje innych programów. Błąd wywołania API schowka → także `clipboard_busy` (komunikat nazywa wywołanie).
  4. Tuż przed skrótem: okno fg i pulpit bez zmian, potem **kontrola treści**: numer `GetClipboardSequenceNumber()`, odczyt `CF_UNICODETEXT` (`OpenClipboard(NULL)`), porównanie z wklejanym tekstem, ponownie numer sekwencji. Treść inna albo numer zmieniony w trakcie (inny program, np. menedżer schowka, podmienił schowek po zapisie) → `clipboard_changed`, nic nie wklejone. Sam numer zapisany po `CloseClipboard` nie wystarcza, bo między zamknięciem a odczytem numeru inny program mógł już zapisać swoją treść. Zaraz po kontroli skrót `combo` w notacji `esp_keys` (litera przez layout okna fg) jedną komendą `TAP`. Okno między kontrolą a odczytem schowka przez cel (milisekundy) jest nieusuwalne, jak w R10.
  5. Schowek **nie jest przywracany**: tekst zostaje w schowku (receipt `clipboard: "replaced"`, hint). Uzasadnienie w R12.
  6. Audit: tekst jak w `esp_type` (długość + SHA-256 przy `redact_text`).
- Receipt: `characters`, `combo`, `clipboard: "replaced"`, `effect_confirmed: false`. `request_id` jak w innych narzędziach akcji.

### 7.8 Klawisze multimedialne (`esp_media`, M5)

- **`esp_media(key, count = 1)`**: `key` ∈ `mute` (usage 0xE2), `volume_up` (0xE9), `volume_down` (0xEA), `play_pause` (0xCD), `next_track` (0xB5), `previous_track` (0xB6), `stop` (0xB7); `count` 1..50. Jedna komenda `CONSUMER(usage, count, hold_ms = 30)`.
- Firmware bez bitu `caps` b3 (< 0.3.0) → `firmware_incompatible` z hintem o wgraniu 0.3.0, nic nie wysłane.
- Strażnicy jak dla innych akcji wejścia (lease, pulpit, okno podwyższone, wejście użytkownika). Okno fg nie ma znaczenia, Windows obsługuje te klawisze globalnie.

---

## 8. Narzędzia MCP

Prefiks `esp_`. Schematy wejścia generowane z typów Rust (`schemars`), wszystkie pola wymagane są oznaczone jako `required`. Odpowiedzi: `structuredContent` + tekst. Błędy: `isError: true` + `{error, message, retryable, hint?}`.

| Narzędzie | Opis | Parametry (wymagane **pogrubione**) | Lease |
|---|---|---|---|
| `esp_status` | Lider, urządzenie (fw, caps, armed, usb, boot_id, generation, reset_reason), kalibracja, lease, ostatnie zdarzenia safety | – | nie |
| `esp_control` | `begin` / `end` / `status` | **`operation`**, `task_id` (begin), `control_id` (end) | – |
| `esp_move` | Przesuń kursor | **`x`, `y`**, `coords`, `screenshot_id`, `tolerance_px` (1), **`control_id`**, `request_id` | tak |
| `esp_click` | Klik; z `x,y` najpierw ruch i weryfikacja | `x`, `y` (oba albo żadne), `button` (left), `count` (1..3), `modifiers`, `coords`, `screenshot_id`, `tolerance_px`, **`control_id`**, `request_id` | tak |
| `esp_drag` | Przeciągnij (weryfikacja startu i końca, §8) | **`from_x`, `from_y`, `to_x`, `to_y`**, `button`, `duration_ms` (300), `modifiers`, `coords`, `screenshot_id`, `tolerance_px`, **`control_id`**, `request_id` | tak |
| `esp_scroll` | Przewiń | **`direction`** (up/down/left/right), `amount` (1..20, 3), `x`, `y`, `coords`, `screenshot_id`, **`control_id`**, `request_id` | tak |
| `esp_button` | Przytrzymaj/puść przycisk (podlega max hold) | **`button`, `state`** (down/up), **`control_id`** | tak |
| `esp_keys` | Skrót lub sekwencja | **`combo`** albo **`sequence`**, `hold_ms`, `allow_focus_change`, **`control_id`**, `request_id` | tak |
| `esp_type` | Wpisz tekst | **`text`**, `per_key_ms`, **`control_id`**, `request_id` | tak |
| `esp_screenshot` | Zrzut (§7.5) | `monitor` albo `region`, `max_width`, `format`, `quality`, `cursor` | nie |
| `esp_input_status` | Kursor, okno fg (pid, exe, tytuł, rect), przyciski/klawisze (OS + firmware), Caps Lock, layout, typ pulpitu | – | nie |
| `esp_calibrate` | Wymuś kalibrację, zwróć mapowanie, `reachable_rect` i residua | **`control_id`** | tak |
| `esp_release_all` | Natychmiastowe zwolnienie wszystkiego | – | nie (zawsze) |
| `esp_paste` | Wklej tekst przez schowek (§7.7, opt-in) | **`text`**, `combo` (ctrl+v), **`control_id`**, `request_id` | tak |
| `esp_media` | Klawisz multimedialny (§7.8) | **`key`**, `count` (1..50, 1), **`control_id`**, `request_id` | tak |

- `esp_click` z `x,y`: ruch → gdy `|residual| > tolerance_px`, **nie klika** i zwraca `position_mismatch` z `cursor_after`.
- `esp_drag`:
  1. Ruch do startu i weryfikacja jak w `esp_click`. `residual > tolerance_px` → `position_mismatch`, przycisk **nie jest wciskany**.
  2. Gdy oba końce są w `reachable_rect`: komenda `DRAG` (kończy się z wciśniętym przyciskiem). Inaczej: `BUTTONS` down, regulator względny do celu.
  3. Weryfikacja pozycji końcowej z przyciskiem nadal wciśniętym; przy rozbieżności korekty `MOVE_ABS`/`MOVE_REL` (maks. 2). Potem `BUTTONS` up.
  4. Gdy rozbieżność zostaje (np. `ClipCursor` włączony po kalibracji), przycisk i tak jest puszczany, a receipt ma `outcome: failed`, `position_mismatch` i `cursor_after`. Taki wynik oznacza też kalibrację jako podejrzaną i przy następnej akcji pozycyjnej lider kalibruje ponownie.
- `esp_scroll` z `x,y`: ruch i weryfikacja jak w `esp_click`. `residual > tolerance_px` → `position_mismatch`, `WHEEL` nie jest wysyłany. Bez `x,y` przewija w bieżącej pozycji kursora.
- Narzędzia z przyciskiem odrzucają przycisk przytrzymany przez `esp_button` (`button_held`, hint: najpierw `esp_button up`). Firmware ma tę samą regułę (§5.6).
- `esp_click` i `esp_drag` przyjmują `modifiers` (`["ctrl"]`, `["shift"]`, …). Host wysyła `KEYS(mods)` → akcję → `KEYS(0)` w ramach jednego wywołania. Klawiatura nigdy nie zostaje przytrzymana między wywołaniami narzędzi.
- **Anulowanie MCP:** `notifications/cancelled` dla trwającego `tools/call` → `ABORT`, receipt `aborted` (`abort_reason: cancelled`). Zgodnie z MCP odpowiedź na anulowane żądanie nie jest wysyłana (rmcp ją pomija); receipt trafia tylko do cache `request_id`. Anulowane `esp_control begin`, które jeszcze nie ruszyło, nie przyznaje lease.
- **`request_id`:** lider pamięta przez 5 min `request_id → receipt` per połączenie. Powtórzenie zwraca ten sam receipt (także `uncertain`) bez ponownego wykonania. Zapamiętywane są tylko akcje, które ruszyły (sukces albo błąd z `outcome`), więc odmowę strażnika (np. `user_input_active`) można ponowić z tym samym `request_id`. Narzędzia: `esp_move`, `esp_click`, `esp_drag`, `esp_scroll`, `esp_keys`, `esp_type`, `esp_paste`, `esp_media`.

**Receipt akcji:**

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
  "positioning": "absolute | absolute+relative",
  "reachable_rect": {"x": 0, "y": 0, "w": 3840, "h": 2160},
  "foreground_before": {"pid": 1234, "exe": "chrome.exe", "title": "…"},
  "window_under_cursor": {"pid": 1234, "exe": "chrome.exe"},
  "device": {"boot_id": "9f3a12c4", "session": 17, "seq": 4711, "generation": 3, "fw_status": "OK", "duplicate": false, "duration_ms": 182},
  "request_id": "…",
  "effect_confirmed": false,
  "hint": "Zweryfikuj efekt przez esp_screenshot."
}
```

`uncertain` znaczy, że akcja mogła się wykonać w całości, częściowo albo wcale. Hint: „Sprawdź ekran przez esp_screenshot przed ponowieniem”.

Opisy narzędzi muszą jasno mówić modelowi: współrzędne są w pikselach ekranu albo w przestrzeni zrzutu (z `screenshot_id`), receipt nie potwierdza efektu, `control_busy` nie ponawiać w pętli, po `uncertain`/`user_interrupt` najpierw zrzut ekranu albo pytanie użytkownika.

---

## 9. Konfiguracja

`%APPDATA%\espmouse\config.toml` (+ zmienne `ESPMOUSE_<KLUCZ>`, np. `ESPMOUSE_LEASE_IDLE_S=60`; wygrywają z plikiem, `--port` wygrywa z obydwoma). Nieznany klucz, zły typ albo wartość spoza zakresu → cała konfiguracja odrzucona, obowiązują wartości domyślne, a `esp_status` pokazuje `config_error` (literówka nie może wyłączyć strażnika). `paste_enabled` (bool, domyślnie `false`) włącza `esp_paste`. Zakresy: `watchdog_ms` 500..10000, `lease_idle_s` 10..86400, `type_per_key_ms` 2..200, `tolerance_px` 0..50, `screenshot_max_width` 100..3840. Przy `allow_*` receipt ma `guards_degraded: true`.

```toml
port = "auto"            # albo "COM7"
watchdog_ms = 1500
lease_idle_s = 300
allow_secure_desktop = false
allow_elevated_foreground = false
redact_text = true
type_per_key_ms = 12
tolerance_px = 1
screenshot_max_width = 1568
paste_enabled = false    # esp_paste (§7.7)
```

### 9.1 Instalator klientów (M5)

- **`espmouse install [--dry-run]`:**
  1. Kopiuje własny plik do `%LOCALAPPDATA%\espmouse\bin\espmouse.exe`, chyba że już stamtąd działa. Istniejący plik zostaje przemianowany na `espmouse.exe.old` (poprzedni `.old` usuwany). Rename działa także wtedy, gdy stary lider nadal działa; nowe procesy startują już z nowego pliku.
  2. Rejestruje serwer `espmouse` = `{command: <ten plik>, args: ["mcp"]}` w znalezionych klientach:
     - **Claude Code** (`claude` w `PATH`): gdy `claude mcp get espmouse` pokazuje zakres `User` i tę samą komendę z `mcp` → bez zmian (wpis z innego zakresu, np. projektu, się nie liczy); inaczej `claude mcp remove espmouse -s user` i `claude mcp add -s user espmouse -- <plik> mcp`. Pliku `~/.claude.json` nie edytujemy bezpośrednio, bo działające sesje Claude Code nadpisują go na bieżąco.
     - **Claude Desktop** i **Cursor**: klucz `mcpServers.espmouse` w `claude_desktop_config.json` albo `mcp.json`. Claude Desktop: każdy istniejący z plików `%APPDATA%\Claude\claude_desktop_config.json` i `%LOCALAPPDATA%\Packages\Claude_*\LocalCache\Roaming\Claude\claude_desktop_config.json` (wersja ze Sklepu, MSIX, może czytać kopię prywatną); gdy żaden nie istnieje, a jest katalog `%APPDATA%\Claude\`, plik powstaje tam. Cursor: `%USERPROFILE%\.cursor\mcp.json`, gdy istnieje katalog `.cursor`. Pozostałe klucze i ich kolejność zostają, przed zapisem kopia `.bak`, zapis atomowy (plik tymczasowy + rename). Tuż przed podmianą plik jest czytany ponownie: inna zawartość niż przy pierwszym odczycie (klient zapisał go w międzyczasie) → `failed` bez zapisu, z prośbą o zamknięcie klienta i ponowienie. Plik, który nie jest poprawnym JSON-em, nie jest ruszany (`failed`).
     - **Codex CLI** (`%USERPROFILE%\.codex\config.toml` istnieje): bez tabeli `[mcp_servers.espmouse]` → dopisanie jej na końcu pliku (reszta pliku, z komentarzami, bez zmian); tabela z inną komendą → `manual` z gotowym fragmentem do wklejenia (TOML-a nie przepisujemy).
  3. Wynik per klient: `added`, `updated`, `unchanged`, `manual`, `not_found` albo `failed` z powodem. Klienta trzeba zrestartować.
- **`espmouse uninstall [--dry-run]`** usuwa z tych samych klientów tylko wpisy `espmouse`, które wskazują na plik instalatora z argumentem `mcp` (Codex: tabelę `[mcp_servers.espmouse]` do następnego nagłówka tabeli, gdy ma tę komendę). Wpis z inną komendą albo argumentami (ustawiony ręcznie) zostaje i ma wynik `manual`. Plik w `bin` zostaje, bo może go trzymać działający lider; wydruk podaje ścieżkę.
- `--dry-run` wypisuje, co by się zmieniło, bez zapisu.

Ręczna instalacja w kliencie MCP (README):

```json
{ "mcpServers": { "espmouse": { "command": "C:\\Tools\\espmouse.exe", "args": ["mcp"] } } }
```

---

## 10. Kody błędów

| Kod | retryable | Hint dla modelu |
|---|---|---|
| `device_not_found` | tak | podłącz urządzenie / sprawdź port |
| `device_busy` | nie | port COM zajęty przez inny program |
| `firmware_incompatible` | nie | zaktualizuj firmware |
| `device_timeout` | nie | receipt `uncertain`; sprawdź ekran |
| `disarmed` | nie | użytkownik wcisnął stop; nie ponawiaj, poproś użytkownika |
| `usb_not_mounted` | tak | |
| `control_required` | tak | wywołaj `esp_control begin` |
| `control_busy` | nie (w pętli) | inny agent ma kontrolę |
| `control_lost` | tak | lease przepadł (zmiana lidera/wygaśnięcie); `begin` ponownie i sprawdź ekran |
| `control_token_invalid` | nie | |
| `secure_desktop` | nie | ekran blokady/UAC; poproś użytkownika |
| `elevated_foreground` | nie | na pierwszym planie jest okno administratora; poproś użytkownika |
| `caps_state_unknown` | tak | stan Caps Lock nieznany; poproś o dwukrotne wciśnięcie Caps Lock |
| `focus_changed` | nie | okno się zmieniło w trakcie; sprawdź ekran |
| `layout_changed` | nie | layout klawiatury zmienił się w trakcie wpisywania; sprawdź tekst |
| `user_interrupt` | nie | użytkownik przejął sterowanie; zapytaj |
| `user_input_active` | tak | użytkownik trzyma klawisz/przycisk; poczekaj albo zapytaj |
| `held_input_released` | tak | przytrzymany przycisk/klawisz został zwolniony z zewnątrz; sprawdź stan i zacznij sekwencję od nowa |
| `position_mismatch` | tak | kursor nie trafił; patrz `cursor_after` |
| `button_held` | nie | przycisk jest przytrzymany przez `esp_button`; najpierw `esp_button up` |
| `out_of_bounds` | nie | |
| `calibration_failed` | tak | |
| `unknown_screenshot` / `stale_screenshot` | nie | zrób nowy zrzut |
| `unmappable_text` | nie | lista znaków niemapowalnych w bieżącym layoucie |
| `ipc_untrusted_server` | nie | pipe należy do innego użytkownika |
| `bad_args` | nie | |
| `aborted` | nie | patrz `abort_reason` |
| `paste_disabled` | nie | `esp_paste` wyłączone; poproś użytkownika o `paste_enabled = true` w config.toml albo użyj `esp_type` |
| `clipboard_busy` | tak | inny program trzyma schowek; ponów za chwilę |
| `clipboard_changed` | tak | inny program zmienił schowek przed wklejeniem; nic nie wklejone |

---

## 11. Testy

1. **Wektory** (`testvectors/frames.json` + `frames_vectors.h`, generowane testem `host/proto/tests/vectors.rs`; później `hid_descriptor.hex`) testowane w Rust (`proto`) **i** C++ (`firmware/components/protocol/test`, MSVC lub g++ z ASan/UBSan). Odporność dekodera i parsera: losowe bajty i mutacje ramek (Rust: `tests/robustness.rs`, krótki przebieg w `cargo test`, długi `--ignored`; C++: pętla losowa w teście pod ASan). cargo-fuzz/libFuzzer dopiero, gdyby to okazało się za słabe.
2. **Symulator firmware** (`host/espmouse/tests/sim.rs`): sesje, reguły slotu (`IN_PROGRESS`, `DUPLICATE`, `SEQ_REUSE`, `BUSY`), watchdog, DTR, zmiana `boot_id` → `uncertain`, zawinięcie `seq` z pominięciem slotu, spóźniona retransmisja, `HELLO` w trakcie akcji (kolejność: anulowanie → neutral → odpowiedź `HELLO` → przyjęcie nowej akcji), `ABORT` tuż po ostatnim raporcie akcji, USB suspend w trakcie akcji + utracona odpowiedź (retransmisja dostaje `ABORTED` + `DUPLICATE`, bez ponownego wykonania), wykonawca starej sesji kończący po nowym `HELLO` (slot nowej sesji nietknięty), konflikty `CLICK`/`DRAG`/`TAP`/`TYPE` ze stanem przytrzymanym. Testy: retransmisja, timeout, reconnect, lease (wygaśnięcie, release by other, `held_input_released`), `request_id`, anulowanie MCP, **elekcja lidera** (dwa i trzy procesy, równoczesne połączenia klientów, zabicie lidera w trakcie akcji, nieaktualny `leader.json`).
3. **Jednostkowe (Windows CI):** keymap przez `LoadKeyboardLayout("00000409"/"00000415", KLF_NOTELLSHELL)` - każdy znak `ąćęłńóśźż ĄĆĘŁŃÓŚŹŻ` + drukowalne ASCII, z Caps Lock on/off; tabela scancode→usage; mapowanie zrzut↔ekran; dopasowanie kalibracji z szumem.
4. **HIL / akceptacja** (`lab/index.html` + `espmouse selftest --lab`, raport JSON):
   - ruch abs na cel 1 px: 1 i 2 monitory, różne DPI, ujemne współrzędne,
   - **dokładnie jedno `mousedown`/`mouseup` na klik** (licznik zdarzeń w lab), double-click < `GetDoubleClickTime`,
   - drag abs, drag z przejściem abs→rel, scroll V/H (`scrollTop/scrollLeft`),
   - `esp_type` PL/US z porównaniem wartości inputa, z Caps Lock,
   - `ABORT` dokładnie między `down` i `up`; BOOT w trakcie dragu; wyjęcie kabla w trakcie trzymania; zamknięcie portu (DTR); zabicie lidera; watchdog ≤ `wd_ms` + 50 ms,
   - panic firmware (komenda debug tylko w buildzie testowym) → start disarmed,
   - zmiana fokusu i zmiana layoutu w trakcie `esp_type`; ruch fizyczną myszą w trakcie dragu → `user_interrupt`; fizycznie trzymany Ctrl przed `esp_type` → `user_input_active`,
   - tekst faktycznie wpisany w PL programisty i US (z AltGr i Caps Lock) jest identyczny z przewidywaniem `ToUnicodeEx`,
   - prompt UAC: odmowa przed akcją i `ABORT` przy przełączeniu w trakcie,
   - okno administratora na pierwszym planie → `elevated_foreground`; z `allow_elevated_foreground=true` receipt ma `guards_degraded`.
5. **CI:** GitHub Actions: `cargo test` + `clippy` na `windows-latest`; `proto` + testy C++ + build firmware (kontener `espressif/idf`) na `ubuntu-latest`.

---

## 12. Model zagrożeń (wiążący, zamraża głębokość hardeningu)

**Zaufane:** użytkownik i jego fizyczny dostęp; **wszystkie procesy tego samego użytkownika** (mogą czytać jego pliki, otwierać COM, i tak mają `SendInput`); OS i stos USB PC; firmware i host espmouse.

**Niezaufane:** argumenty narzędzi od modelu (walidowane: zakresy, długości, typy); treść na ekranie (prompt injection to problem agenta, nie espmouse, ale strażnicy fokusu i pulpitu ograniczają szkody); inni użytkownicy tego samego Windows (ochrona: blokada lidera i nazwa pipe'a w profilu użytkownika, losowa nazwa pipe'a, DACL, weryfikacja SID serwera, `reject_remote_clients`).

**Poza zakresem v1:** złośliwy proces tego samego użytkownika; atakujący z fizycznym dostępem; złośliwy firmware; ataki na poziomie USB; wykrywanie botów.

**Ryzyko rezydualne (README):**
- Wpięty espmouse daje kodowi tego samego użytkownika wejście, które Windows traktuje jak fizyczne, także na secure desktop. Proces z dostępem do COM może więc kliknąć „Tak” w prompcie UAC w trybie zgody. Polityka `secure_desktop` w hoście chroni tylko przed agentem używającym espmouse. Rekomendacja: dla kont administratora ustawić UAC na „monituj o poświadczenia” albo wypinać urządzenie, gdy nie jest używane.
- Klawiatura HID: urządzenie wpięte do cudzej maszyny to BadUSB z definicji.

**Zasada:** parser ramek w firmware musi być odporny na dowolne bajty (ograniczony bufor, brak UB, fuzz). Nie dokładamy jednak uwierzytelniania hosta, bo host jest zaufany. Znaleziska spoza tej sekcji bez realnego triggera w modelu zagrożeń są odrzucane przez odwołanie do niej.

---

## 13. Roadmapa

Plan od 2026-11-30 (M6 i dalej, linia produktów z open_mess) jest w `ROADMAP.md`. Poniżej roadmapa v1 w brzmieniu, w jakim była realizowana.

- **S0 - spike sprzętowy (bramka przed resztą).** Minimalny firmware IDF + esp_tinyusb z docelowym deskryptorem (wariant A i B raportu ID 1), prosty tekstowy protokół testowy po CDC, skrypt pomiarowy na Windows. Wyjście: przypięte wersje, `hid_descriptor.hex`, raport pomiarów (§16).
- **M1 - protokół:** `proto` crate + `components/protocol` + wektory + fuzz + symulator.
- **M2 - firmware:** taski, slot, sesje, safety, LED, TWDT, reset reason; testy HIL bezpieczeństwa.
- **M3 - host core:** device, elekcja lidera, lease, rmcp, `esp_status/control/move/click/drag/scroll/button/keys/release_all/calibrate`, kalibracja, wszyscy strażnicy (§7.3), audit.
- **M4 - tekst, zrzuty, wydanie:** `esp_type`, `esp_screenshot` + przestrzeń zrzutu, `esp_input_status`, lab + selftest, CI, release `.exe` + `.bin` (esptool / ESP Web Tools).
- **M5 - schowek, multimedia, instalator:** `esp_paste` (opt-in, kontrola `GetClipboardSequenceNumber`, wykluczenie z historii schowka), `esp_media` + firmware 0.3.0 (Consumer Control), `espmouse install/uninstall`.
- **v2:** tryb zdalny (UART + lekki agent readback na PC sterowanym, egzekwujący secure desktop), uwierzytelnianie ramek z parowaniem przy transporcie zdalnym, Linux X11/macOS, NKRO, digitizer (gdy S0 wykaże potrzebę), dyktowanie (INMP441 + whisper.cpp), adaptacyjne `per_key_ms`, przywracanie schowka po `esp_paste` (R12).

---

## 14. Pytania otwarte - rozstrzygnięcia v0.2

- **Q1 (mapowanie abs w Windows):** nieznane, mierzone w S0 (0, środek, 32767 na obu osiach; 1–2 monitory, różne DPI, monitor główny nie po lewej). Kalibracja obsługuje oba przypadki. Fallback abs + rel zostaje. Digitizer tylko wtedy, gdy S0 pokaże, że abs mouse obejmuje sam monitor główny, a rel na pozostałych jest zbyt nieprecyzyjny.
- **Q2 (jeden interfejs HID z report ID):** zostaje. Problem wspólnego stanu przycisków rozwiązuje D5 (przyciski tylko w ID 2), nie liczba interfejsów. BIOS/KVM to nie wymaganie v1.
- **Q3 (fallback względny):** regulator P z odczytem kursora po każdym kroku, krok ≤127, maks. 8 iteracji, `residual` w receipt. Krzywa uMouse dopiero wtedy, gdy HIL pokaże, że P nie wystarcza.
- **Q4 (MCP):** `rmcp`, dokładna wersja przypięta.
- **Q5 (Caps Lock):** kompensacja Shiftem wyłącznie po weryfikacji `ToUnicodeEx` dla bieżącego layoutu. Nigdy nie przełączamy Caps Lock. Znak niezweryfikowany → `unmappable_text`.
- **Q6 (HMAC):** nie w v1. Przy jednym lokalnym transporcie i zaufanym użytkowniku nic nie wnosi (§12). Wraca razem z transportem zdalnym w v2.
- **Q7 (lease niejawny):** usunięty. Jawny `begin` dla każdej akcji wejścia.
- **Q8 (`per_key_ms`):** 12 ms domyślnie, parametr 2..200, rekomendacja ≥30 dla RDP/VM/Electron, bez adaptacji w v1.
- **Q9 (auto-start daemona):** nieaktualne. Nie ma daemona w tle, jest elekcja lidera (D8).

---

## 15. Rejestr decyzji i rebutali (wiążący dla recenzentów)

| ID | Znalezisko (recenzent, runda) | Decyzja | Uzasadnienie |
|---|---|---|---|
| R1 | F10 (Codex r0): osobne stany `accepted/executed/usb_transfer_completed/observed_cursor` | zmodyfikowane | Przy stop-and-wait odpowiedź przychodzi po wykonaniu, a „przyjęte, w toku” wyraża `IN_PROGRESS`. Receipt ma `outcome` (4 wartości), `steps_done`, obserwowany `cursor_after` i zdefiniowane znaczenie `OK` (§5.4). Więcej flag nie daje modelowi nowej informacji. |
| R2 | F11 (Codex r0): weryfikacja tożsamości serwera IPC jako ochrona przed lokalnym procesem | zmodyfikowane | Procesy tego samego użytkownika są zaufane (§12). Przed innym użytkownikiem (wspólny namespace pipe'ów na hostach wieloużytkownikowych) chroni losowa nazwa pipe'a znana tylko z profilu (r1) oraz weryfikacja SID jako druga linia. |
| R3 | F5 (Codex r0): start disarmed po każdym resecie | zmodyfikowane | Disarmed tylko po resecie awaryjnym. Po power-on armed, inaczej każdy zimny start PC wymagałby fizycznego uzbrojenia. Niezależne sprzętowe odcięcie HID nie wchodzi do v1: jest nim wyjęcie kabla. |
| R4 | F12/Q9 (Codex r0): Task Scheduler dla daemona | zastąpione | Elekcja lidera (D8) usuwa proces w tle, a z nim problem Job Objects/MSIX. Lider ginie razem ze swoim hostem i jest to zachowanie pożądane. |
| R5 | F2 (Codex r0): dedupe `(session, seq, hash)` z historią | uproszczone | Stop-and-wait ogranicza dedupe do jednego slotu z CRC payloadu (§6.2). |
| R6 | F14 (Codex r0): paste opt-in z kontrolą schowka | przesunięte | Paste przechodzi do v2. v1 wpisuje tylko klawiszami i zwraca `unmappable_text`. |
| R7 | F9 (Codex r0): awaryjne zwolnienie unieważnia lease | zmodyfikowane | `esp_release_all` przerywa akcję, ale lease zostaje u właściciela. Unieważnienie pozwoliłoby innemu agentowi przejąć sterowanie przez release + begin, czyli dokładnie przeplatanie, któremu lease ma zapobiec. |
| R8 | F6 (Codex r0): pełne bajty deskryptora w specu | zmodyfikowane | Spec opisuje deskryptor pole po polu. Bajty powstają w S0 i są artefaktem testowym (`hid_descriptor.hex`), a nie tekstem specu. |
| R9 | Codex M1 r3: symulator nie odwzorowuje faz down/up wewnątrz CLICK/TAP/TYPE w `STATUS` | odrzucone (udokumentowane) | Host czyta `STATUS` przed akcją, nie w jej trakcie; przerwanie zawsze kończy się neutralem, więc wynik dla hosta jest ten sam. Fazy wewnątrz akcji sprawdzają testy HIL firmware (§11.4). Ograniczenie opisane w nagłówku `device.rs`. |
| R10 | Codex M3 r4 P1: anulowanie MCP przetworzone przez rmcp po 50 ms okna, ale przed wysłaniem odpowiedzi na `esp_button down` zostawia przycisk wciśnięty bez wiedzy klienta | odrzucone (udokumentowane) | Okno to mikrosekundy w pętli zdarzeń rmcp między zwrotem handlera a wysłaniem odpowiedzi; serwer nie widzi, czy rmcp odpowiedź wysłał, a zamknięcie okna wymaga zmian w rmcp. Skutek jest ograniczony: max hold zwalnia przycisk po 30 s (§5.5), ruch użytkownika natychmiast (Raw Input, §7.3), a następna akcja właściciela trafia na `button_held`. Anulowanie w trakcie akcji i do 50 ms po niej jest obsłużone. Komentarz `ponytail:` w `mcp.rs`. |
| R12 | M5: przywracanie poprzedniej zawartości schowka po `esp_paste` | odłożone (v2) | Przywrócenie wymaga kopii wszystkich formatów (część to uchwyty GDI albo dane renderowane z opóźnieniem przez inny program) i pewności, że cel już odczytał tekst. Windows nie sygnalizuje odczytu przy danych zapisanych od razu, a przywrócenie przed odczytem wkleiłoby celowi poprzednią zawartość schowka użytkownika (np. skopiowane hasło). Dlatego tekst zostaje w schowku, co mówi receipt, a funkcja jest opt-in. |
| R13 | Codex M12 spec r4 P2: symulator nie odwzorowuje granic czasowych gestu `BOOT` (500 ms, 1 s, debounce) | odrzucone (udokumentowane) | Gest liczy `safety_task` z prawdziwego GPIO; symulator zastępuje go gotowym zdarzeniem, tak jak dla innych zdarzeń przycisku. Granice sprawdza HIL na płytce (przytrzymanie nie zatwierdza, `BOOT` przy `OTA_END` → `BUSY`, pojedyncze wciśnięcie anuluje). |
| R14 | Codex M12 kod P3: HIL nie sprawdza `BOOT` trzymanego w chwili `OTA_END`, kolorów diody ani czasu operacji flash z logu UART | odrzucone (udokumentowane) | Okno między ostatnim `OTA_DATA` a `OTA_END` to kilka ms, a wciśnięcie w trakcie transferu porzuca go wcześniej: człowiek tego nie trafi, sprawdza to przegląd kodu (surowy GPIO w `handle_ota`). Log idzie na UART0, którego płytka nie wyprowadza na USB; czasy flash mierzy `Timed` przy pracy z podłączonym UART. Kolory diody ocenia osoba przy płytce w `tools/hil_ota.py`; limit 60 s sprawdza każda próba bez gestu. |
| R15 | Codex M12 kod r2 P3: brak testów hosta dla utraty portu przed `EVT_OTA 1` i niezgodnej wersji po restarcie | odłożone | Obie ścieżki zaczynają się od ponownego połączenia, a `Esp` w testach nie ma fabryki portów: `device()` szukałby prawdziwej płytki (podłączonej przy testach na tej maszynie). Pokrywa je HIL: podwójne wciśnięcie w `tools/hil_ota.py` przechodzi przez restart i ponowne połączenie, a `--rollback` przez nieudane sprawdzenie. Test dojdzie z fabryką portów, gdy będzie potrzebna gdzie indziej. |
| R16 | Codex M12 kod r5 P2: `OTA_ABORT` bez odpowiedzi i nieudane `set_dtr(false)` przy urządzeniu trzymanym przez inne wywołanie - host zdejmuje `firmware_updating`, choć płytka mogłaby jeszcze czekać na gest | odrzucone (udokumentowane) | Nieudane opuszczenie DTR znaczy, że uchwyt portu nie działa, zwykle przez odłączone USB, a wtedy firmware samo kończy czekanie (`ota::abort` przy USB niegotowym). Gdyby płytka mimo to czekała, nic nie zmienia się bez fizycznego podwójnego wciśnięcia `BOOT`, a obraz zainstalowany w ten sposób do `OTA_COMMIT` nie przyjmuje wejścia (`OTA_FAILED 8`) i wraca do poprzedniego po resecie. Trzymanie blokady do potwierdzenia końca sesji dodałoby stan z limitem czasu dla ścieżki bez skutku dla bezpieczeństwa. |
| R11 | Codex M4 r5 P1: między ostatnią kontrolą układu monitorów (po pozycjonowaniu) a `CLICK`/`DRAG` jest jeszcze obieg `KEYS` z modyfikatorami (1-2 ms); zmiana rozdzielczości dokładnie wtedy kliknie współrzędnymi starego zrzutu | odrzucone (udokumentowane) | Ta sama klasa co R10: każda kolejna kontrola zostawia okno do następnego raportu HID, więc nie da się go zamknąć. Układ jest sprawdzany przed ruchem, względem użytej kalibracji i po pozycjonowaniu. Zmiana trybu ekranu trwa setki ms i przebudowuje zawartość ekranu, więc kliknięcie w tym oknie trafia w ekran w trakcie przełączania. Kursor i tak był już na celu ze starego układu. |

---

## 16. Plan implementacji

### S0 - spike sprzętowy

**Cel:** potwierdzić założenia, których nie da się sprawdzić na papierze, zanim powstanie protokół.

- Firmware: IDF + esp_tinyusb, CDC + HID z §5.2 (wariant A; jeśli nie działa, B). Protokół testowy tekstowy po CDC: `a x y`, `r dx dy`, `b mask`, `k mods key`, `l` (odczyt LED). Bez COBS, bez safety.
- Host: `spike/s0.py` (Python + pyserial): wysyła komendy, czyta `GetCursorPos`, liczy zdarzenia przez niskopoziomowe hooki myszy i klawiatury (`WH_MOUSE_LL`/`WH_KEYBOARD_LL`, z odrzuceniem wejścia wstrzykniętego) i słucha `EVENT_SYSTEM_DESKTOPSWITCH`. Strona `lab/` powstaje dopiero w M4.
- **Pomiary i kryteria:**
  1. Enumeracja na Windows 10 i 11: CDC + HID bez żółtego wykrzyknika; zrzut deskryptorów (USBTreeView).
  2. Mapowanie abs: punkty 0 / środek / 32767 na obu osiach przy 1 i 2 monitorach (różne DPI, monitor główny po prawej → ujemne X). Wynik: monitor główny czy pulpit wirtualny, liniowość, błąd.
  3. Wariant A (abs bez przycisków) jest akceptowany jako mysz absolutna.
  4. `b 1` → `a x y` (kilka) → `b 0`: drag działa, **dokładnie jedno** `mousedown` i `mouseup`. `b 1` → `r` → `b 0`: brak teleportu.
  5. Secure desktop: prompt UAC wywołany w trakcie długiego dragu (np. `b 1` + powolne `a`) → skrypt odbiera `EVENT_SYSTEM_DESKTOPSWITCH` i zdąży wysłać `b 0`. Mierzymy opóźnienie od przełączenia do zdarzenia. Zaliczone, gdy zdarzenie dociera w każdej z 10 prób, a po zamknięciu promptu przycisk jest puszczony.
  6. Odstępy raportów: przepustowość `tud_hid_ready` przy bInterval 1 ms (ile raportów/s realnie).
  7. `tud_hid_report_complete_cb`: przychodzi dla każdego raportu i w kolejności wysyłki; po suspend → resume da się wysłać sekwencję neutralną, a Windows ją respektuje (przycisk wciśnięty przed uśpieniem jest po wznowieniu puszczony). Przy okazji: czy port COM zostaje otwarty przez suspend/resume i jak zachowuje się DTR (od tego zależy, czy po wznowieniu host ma ważną sesję).
  8. Klawiatura: `k` z raportu ID 3 daje w lab dokładnie jedno `keydown` i `keyup`; stan LED po enumeracji (czy Windows zawsze wysyła początkowy raport LED - od tego zależy `caps_state_unknown`).
  9. Rel na monitorze spoza zasięgu abs: regulator P z §7.4 na 20 losowych celach.
- **Bramka:**
  - Rel jest akceptowalny, gdy w 8 iteracjach i ≤500 ms osiąga `residual ≤ 2 px` dla ≥19 z 20 celów (pomiar 9.). Gdy pomiar 2. pokaże tylko monitor główny, a rel nie spełni progu, przed M1 testujemy wariant digitizer.
  - Gdy 3. odpadnie, bierzemy wariant B. Gdy odpadnie też B, porzucamy tryb abs i projekt wraca do decyzji: tylko rel z pętlą zamkniętą (jak uMouse) albo digitizer. To zmienia §2.2 i §7.4, więc przed M1 potrzebna jest akceptacja użytkownika.
  - Gdy 7. nie potwierdzi neutralu po resume, D4 dostaje zastępczą ścieżkę: po resume firmware robi `tud_disconnect()` + `tud_connect()`. S0 musi wtedy potwierdzić pomiarem, że ta re-enumeracja faktycznie puszcza w Windows przycisk wciśnięty przed uśpieniem. Bez tego bramka nie jest zaliczona.
  - Gdy 7. pokaże, że `tud_hid_report_complete_cb` nie przychodzi dla każdego raportu albo w kolejności, `OK` akcji zmienia znaczenie na „raport przyjęty przez TinyUSB” (§5.4), a receipt dostaje to jako `fw_status_meaning`.
  - Gdy 8. nie da dokładnie jednego `keydown`/`keyup`, bramka nie jest zaliczona (deskryptor klawiatury do poprawy przed M1).
  - Gdy 5. nie zostanie zaliczone, strażnik secure desktop przechodzi na odpytywanie `OpenInputDesktop` co 50 ms w trakcie akcji, a §7.3 dostaje zmierzone opóźnienie jako znane ograniczenie.
  - Wynik S0 zapisujemy w `spike/RESULTS.md` i aktualizujemy §5.2/§7.4.

**Wynik S0 (2026-11-29, Windows 11, 1 monitor 5120×1440, ESP32-S3; szczegóły `spike/RESULTS.md`):** bramka zaliczona warunkowo.
- Potwierdzone: enumeracja CDC + HID (3 kolekcje), wariant A (abs bez przycisków), mapowanie abs liniowe (residuum <0,4 px), opóźnienie raport → kursor ~1,3 ms, 1000 raportów/s z callbackiem ukończenia dla każdego, dokładnie jedno zbocze na klik, brak teleportu przy przejściach abs/rel, `EVENT_SYSTEM_DESKTOPSWITCH` 10/10 i puszczenie przycisku ~3 ms po zdarzeniu, raport LED zaraz po enumeracji.
- Odkrycie: Windows ignoruje raport abs dokładnie (0,0) → §5.6.
- Otwarte (do HIL w M2/M4, nie blokują M1): mapowanie przy wielu monitorach (§7.4 kalibracja i tak to mierzy), neutral po resume i re-enumeracja (pomiar 7b/7c przerwany), regulator rel poza zasięgiem abs.

### M1 - protokół (bez sprzętu)

- `proto` (Rust): COBS encode/decode (bufor stały), CRC16, `Frame`, enum komend z dokładnymi długościami, walidacja limitów §5.6. `no_std`-friendly.
- `components/protocol` (C++): to samo, bez alokacji. Wspólne `testvectors/frames.json` generowane z Rust, testowane w obu.
- Symulator urządzenia w Rust: sesja, slot, watchdog, zdarzenia. Ta sama logika slotu jest celem portu do C++.
- Kryterium: wektory zielone w obu językach, fuzz 10 min bez crasha.
- **Stan (2026-11-29): zrobione.** `host/proto` (CRC, COBS, ramki, komendy, symulator `device.rs`), `firmware/components/protocol` (C++), `testvectors/` (generowane z Rust). Testy: Rust 29 jednostkowych + wektory + odporność (10 min, ~300 mln rund bez paniki), C++ 167 sprawdzeń pod ASan, kompilacja xtensa-esp32s3 bez ostrzeżeń. Review Codex: 3 rundy (3 → 4 → 2 znaleziska, wszystkie poprawione albo w rejestrze R9).

### M2 - firmware

- `rx_task`, `exec_task`, `safety_task`, `cancel_gen`, sekwencja neutralna, reset reason, TWDT, LED.
- Kryterium: HIL bezpieczeństwa z §11.4 (ABORT między down/up, BOOT w dragu, DTR, kabel, panic, watchdog ≤ `wd_ms` + 50 ms).

### M3 - host core

- `device.rs` (wątek serial, oneshot per `seq`, retransmisja, PING, reconnect, `uncertain`).
- `leader.rs` (pipe + DACL + elekcja + weryfikacja SID), `dispatch.rs` (lease, `request_id`, receipt, secure desktop), `mcp.rs` (rmcp).
- Kalibracja i ruch (§7.4), narzędzia mysz + `esp_keys` + `esp_release_all`.
- Minimalny `keymap.rs` dla `esp_keys`: nazwy klawiszy → usage, litery/cyfry przez `VkKeyScanExW`, tabela scancode→usage. `esp_type` dokłada w M4 tylko weryfikację `ToUnicodeEx`, Caps i podział na ramki.
- **Wszyscy strażnicy (§7.3) od pierwszego narzędzia wejścia:** secure desktop, fg, `user_input_active`, Raw Input `user_interrupt`, `held_input_released`.
- Kryterium: testy symulatora + elekcji; HIL ruch/klik/drag/scroll i strażników; ręczny test z Claude Code i Claude Desktop (dwa hosty naraz, `control_busy`, zabicie lidera). Weryfikacja SID serwera pipe'a sprawdzona na Windows 10 i 11 (dwa konta).
- **Stan (2026-11-29, rmcp 3.12.0): rdzeń M3 zrobiony, otwarte punkty niżej.** `espmouse mcp` ma `esp_status`, `esp_control`, `esp_move`, `esp_click`, `esp_drag`, `esp_scroll`, `esp_button`, `esp_keys` (minimalny `keymap.rs`), `esp_calibrate`, `esp_release_all`. Test z prawdziwym agentem (Claude Code): na wersji z przekroju pionowego `esp_status` + `esp_move` z lease, residuum 0 px; po instalacji wersji końcowej serwer MCP sesji został liderem, `esp_move` 43 ms i 0 px z zapisaną kalibracją, a drugi host MCP (osobny proces) połączył się jako klient przez pipe i dostał `control_busy` z zadaniem agenta.
  - Elekcja lidera (`leader.rs`): `leader.lock`, pipe o losowej nazwie z DACL dla SID użytkownika, `reject_remote_clients`, weryfikacja SID serwera po stronie klienta. Elekcja przy pierwszym wywołaniu narzędzia. Klient po śmierci lidera dostaje `uncertain` dla akcji w toku i po 0-250 ms wybiera nowego lidera (lease przepada: `control_lost`). Zamknięte połączenie zwalnia swój lease dopiero po swoich akcjach i po `RELEASE_ALL`.
  - Strażnicy §7.3: nazwa pulpitu wejściowego przed akcją + hook `EVENT_SYSTEM_DESKTOPSWITCH`; integrity level okna fg przed akcją + hook `EVENT_SYSTEM_FOREGROUND`; `user_input_active` (`GetAsyncKeyState` vs `STATUS`, do 500 ms); Raw Input (`RIDEV_INPUTSINK` na oknie message-only, filtr po VID/PID w nazwie urządzenia) w akcji → `ABORT`, między wywołaniami przy przytrzymanym przycisku → `RELEASE_ALL` + jednorazowy `user_interrupt`; `held_input_released` po watchdogu, max hold, BOOT, USB, reconnect, timeoucie i release innego klienta. Ślad strażników: `ESPMOUSE_GUARD_LOG=1`.
  - Anulowanie MCP → `ABORT`; `request_id` (5 min); kalibracja w `%LOCALAPPDATA%\espmouse\calibration.json`, weryfikowana pierwszym ruchem (chybienie pierwszego raportu > 1 px → nowy pomiar, bo korekty ukryłyby nieaktualne mapowanie); timeout urządzenia → `RELEASE_ALL` + `uncertain`.
  - Na sprzęcie: `tools/hil_m3.py --long` 27/27 (kliki z liczeniem zdarzeń, drag, scroll V/H, `esp_button`, `esp_keys`, `user_input_active`, anulowanie także po wykonaniu, max hold, `request_id`, plik kalibracji), `tools/leader_e2e.py` 21/21 (cztery procesy, lease między procesami, release przez innego klienta, anulowanie przez pipe, klient zabity w trakcie sekwencji, zabicie lidera w trakcie akcji, ponowna elekcja), `espmouse selftest` 23/23, `tools/mcp_e2e.py` 0 px. Z człowiekiem (`tools/hil_guards.py`, `hil_uac_probe.py`): fizyczna mysz w akcji i w dragu → `user_interrupt`; przy trzymanym przycisku → natychmiastowe zwolnienie; monit UAC → `secure_desktop` w trakcie i przed akcją (pulpit niedostępny od 0,3 s do zamknięcia monitu); okno administratora → `elevated_foreground`. Wszystkie kliki testów idą w okno `tools/hil_target.py`, które test sprawdza przez `WindowFromPoint` przed pierwszym klikiem.
  - Review Codex (4 rundy, `.specs/review/codex-m3-r*.md`): r1 7 znalezisk (4×P1, 3×P2), r2 6 (1×P1, 5×P2), r3 3 (2×P1, 1×P2), r4 3 (1×P1, 2×P2). Poprawione wszystkie poza jednym P1 z r4 (rejestr R10): wyścigi abort/lease/release, kolejność blokad, anulowanie po wykonaniu (`begin`, `esp_button down` są cofane, gdy anulowanie przyjdzie do 50 ms po końcu wywołania), klient zamykający pipe w trakcie sekwencji, layout per krok `esp_keys`.
  - Jeszcze otwarte: test z Claude Desktop jako drugim hostem, weryfikacja SID na dwóch kontach i na Windows 10, regulator rel poza zasięgiem abs (ten zestaw ma jeden monitor 5120×1440 w całości w zasięgu abs, więc nie ma na czym go sprawdzić). Komendy CLI przez lidera, audit log i `config.toml` weszły w M4.
  - Odkrycia: rmcp nie odpowiada na anulowane żądanie (zgodnie z MCP); `ShellExecuteW("runas")` blokuje do odpowiedzi na monit UAC (pułapka w testach); przytrzymany przez HID klawisz ma autorepeat systemu. Raz, po długiej bezczynności, Windows zignorował 3 pierwsze raporty abs w sesji; kalibracja wykrywa to jako `calibration_failed`, później się nie powtórzyło.

### M4 - tekst, zrzuty, wydanie

- `keymap.rs` + `esp_type` (z kontrolą HKL między ramkami), `screen.rs` zrzuty + przestrzeń zrzutu, `esp_input_status`.
- Test LED/Caps Lock (przeniesiony z S0): Caps Lock z fizycznej klawiatury trafia do espmouse; stan LED po enumeracji; `caps_state_unknown`, gdy raportu LED jeszcze nie było (§5.2).
- `lab/index.html` + `selftest --lab`, CI, release.
- Kryterium: pełna lista HIL z §11.4 zielona na Windows 10 i 11.
- **Stan (2026-11-30): kod M4 zrobiony i przeszedł płytkę na Windows 11.** W nocy port COM trzymał lider starszej wersji, więc dispatcher przeszedł najpierw tylko symulator. Rano użytkownik zatrzymał starego lidera i wgrał firmware 0.2.0; binarka 0.2.0 jako lider: `tools/hil_m4.py` 15/15 (z `esp_type`), `hil_m3.py --long` 27/27 (bez pomijania kontroli kalibracji), `leader_e2e.py` 21/21, `mcp_e2e.py` 0 chybionych ruchów. Caps Lock włączony fizyczną klawiaturą: `esp_status` pokazuje `caps_lock: true`, a `hil_m4` 15/15 (tekst z wielkimi i małymi literami, także polskimi, wpisany dokładnie dzięki kompensacji Shiftem). Zostaje Windows 10.
  - **Symulator jako port** (`host/espmouse/src/sim.rs`, §11.2): `Device::with_port` przyjmuje dowolny port, a testy dispatchera (`dispatch_tests.rs`) działają na symulatorze firmware w czasie rzeczywistym: lease per połączenie, `request_id`, release przez innego klienta, `held_input_released`, anulowanie jednego wywołania, rozłączenie właściciela, ramki `esp_type` (48), przerwanie w środku ramki ze `steps_done`, `display_check`. Pozycjonowania nie testuje (symulator nie rusza kursorem). Strażnicy czytają prawdziwy pulpit.
  - **`esp_type`** (§7.6): mapowanie i weryfikacja `ToUnicodeEx` całego tekstu przed wpisaniem, kompensacja Caps Shiftem, AltGr jako LCtrl+RAlt, `\r\n` → jeden Enter, znak martwego klawisza + Spacja. Okno i layout ustalone przed mapowaniem, sprawdzane przed każdą ramką; zmiana okna fg w trakcie ramki przerywa przez hook (`Ctl.fg`). `caps_state_unknown` przy firmware ≥ 0.2.0 bez raportu LED. Testy jednostkowe na zainstalowanych układach PL programisty i US z Caps on/off (żadnego układu nie ładujemy, żeby nie dopisać go do paska języka).
  - **`esp_screenshot`, przestrzeń zrzutu, `esp_input_status`** (§7.5, §8): GDI + HALFTONE `StretchBlt`, JPEG (`jpeg-encoder`) albo PNG (`png`), we froncie MCP. Na płytce (`tools/hil_m4.py`, 10/10 jako klient): piksele RGB, skala, ruch i klik we współrzędnych zrzutu, `unknown_screenshot`, piksel poza obrazem.
  - **`config.toml`, audit, CLI:** jak w §9 i §7.3. CLI `status` i `release` sprawdzone na płytce przez działającego lidera; `selftest` odmawia, gdy lider trzyma urządzenie.
  - **Firmware 0.2.0:** bit 7 `kbd_leds` (§5.2). Wgrany; po enumeracji Windows od razu wysyła raport LED, więc `caps_lock` jest znany (`false`), a nie `null`.
  - **Wydanie:** `tools/release.ps1` → `dist\espmouse-<wersja>\` (exe, README, części firmware z manifestem ESP Web Tools i linią `esptool`) + zip. `README.md` w repo.
  - Receipts mają `foreground_before` i `window_under_cursor` (§8).
  - Review Codex: 5 rund, `.specs/review/codex-m4-r*.md`: r1 4 znaleziska (3×P1, 1×P2), r2 5 (2×P1, 3×P2), r3 3 (1×P1, 1×P2, 1×P3), r4 1×P1, r5 1×P1. Poprawione wszystkie poza P1 z r5 (rejestr R11): okno i layout `esp_type` ustalone przed mapowaniem i sprawdzane przed każdą ramką, własna skala pionowa zrzutu, układ monitorów sprawdzany w liderze przed ruchem, względem użytej kalibracji i po pozycjonowaniu, kalibracja odrzucana przy zmianie układu w trakcie pomiaru, `release --force` w jednej sekcji akcji, nieznane zmienne `ESPMOUSE_*` odrzucają konfigurację, rotacja audytu bez gubienia wpisów, zrzut w `spawn_blocking`, `steps_done` po spóźnionym `ABORT`.
  - Pominięte świadomie: strona `lab/` i `selftest --lab` (testy akceptacyjne robią `tools/hil_*.py` na oknie `hil_target.py`: liczniki zdarzeń, pole tekstowe, okno kradnące fokus), CI (brak zdalnego repozytorium i runnera Windows; testy dispatchera i zrzutów potrzebują interaktywnego pulpitu), parametr `cursor` zrzutu.
  - Do zrobienia z użytkownikiem: Windows 10.
  - Odkrycie: po wielu godzinach bezczynności pierwszy ruch raz chybił o 1 px mimo 2 korekt (tolerancja 0); kolejne 28 ruchów trafiło w 0 px. To samo zjawisko co „Windows zignorował pierwsze raporty abs” w M3.

### M5 - schowek, multimedia, instalator

- `esp_paste` (§7.7), `esp_media` + firmware 0.3.0 (raport ID 4, `CONSUMER`, caps b3, `bcdDevice` 0x0101; §5.2, §5.6, §6.3), `espmouse install/uninstall` (§9.1).
- Testy: proto i C++ (wektory `CONSUMER`, limity), symulator (`esp_media` wysyła `CONSUMER`, firmware bez caps b3 → `firmware_incompatible`, `esp_paste` bez opt-in → `paste_disabled`), jednostkowe (`\n` → `\r\n`, NUL; JSON klientów: dodanie, aktualizacja, bez zmian, zły JSON nietknięty, kolejność kluczy; Codex: dopisanie, wykryta tabela, usunięcie). Testy jednostkowe nie dotykają prawdziwego schowka (jest wspólny z użytkownikiem).
- HIL `tools/hil_m5.py`:
  - wklejenie tekstu z polskimi znakami, emoji i CJK w pole `hil_target.py`, formaty wykluczające obecne w schowku, `paste_disabled` bez opt-in. Część ze schowkiem rusza tylko wtedy, gdy schowek użytkownika jest pusty albo ma wyłącznie tekst (inaczej jest pomijana, bo kopia samego tekstu zniszczyłaby pozostałe formaty); tekst jest zapisany przed testem i przywrócony po nim;
  - Consumer Control widziany przez Raw Input (strona 0x0C, własne okno skryptu): `esp_media mute` ×2 daje raporty `0xE2`, `0`, `0xE2`, `0` (wyciszenie wraca do stanu wyjściowego); `esp_release_all` w trakcie `esp_media mute` z `count` 50 kończy się raportem `0` (neutral po przerwaniu), a nieparzysta liczba naciśnięć jest wyrównana jednym `mute`. BOOT i USB suspend przechodzą przez tę samą sekwencję neutralną (§5.4);
  - `install --dry-run` i `uninstall --dry-run` na prawdziwym profilu.
- Kryterium: testy jednostkowe, symulator i HIL zielone na Windows 11.
- **Stan (2026-11-30): zrobione na Windows 11.** Firmware 0.3.0 wgrany. `cargo test` (36 testów hosta + proto + wektory), testy C++ protokołu 196/196, clippy bez ostrzeżeń. Na płytce: `tools/hil_m5.py` 11/11, regresja `hil_m4` 15/15, `hil_m3` 25/25, `espmouse selftest` 23/23; `install --dry-run` i `uninstall --dry-run` na prawdziwym profilu. Wersja hosta 0.3.0, paczka `dist\espmouse-0.3.0.zip`.
  - Review Codex: spec-r1 7 znalezisk (4×P1, 3×P2), kod r1 4 (3×P1, 1×P2), r2 3×P1, r3 1×P1, r4 APPROVE; wszystkie poprawione (kontrola treści schowka przed skrótem, bloki schowka przygotowane przed `EmptyClipboard`, kontrola konfliktu zapisu konfiguracji klienta, uninstall tylko własnych wpisów, ścieżki Claude Desktop MSIX, zakres `User` w `claude mcp get`, binarka kopiowana najpierw do `.new`, HIL chroniący schowek i stan wyciszenia użytkownika).
  - Odkrycie: Windows zamienia klawisze Consumer Control na wejście klawiatury z `hDevice = 0`, więc strażnik Raw Input ich nie bierze za użytkownika. Raz, zaraz po wgraniu firmware, wszystkie `esp_media` przerwał `user_interrupt` (najpewniej ruch użytkownika przy płytce); kolejne przebiegi czyste.

### L1 - nazwa open_hands (ROADMAP.md, L1)

**Cel:** espmouse staje się `open_hands`, członkiem rodziny z open_mess (konwencja z `AGENTS.md` open_mess). Działanie, protokół i narzędzia MCP bez zmian. Istniejąca instalacja (espmouse 0.2.0/0.3.0) przechodzi na nową nazwę bez utraty konfiguracji, kalibracji i audytu.

**Nazwy:**

| Element | Było | Jest |
|---|---|---|
| repozytorium, gałąź | `SychPL/espmouse`, `master` | `SychPL/open_hands` (GitHub przekierowuje starą nazwę), `main` |
| crate'y (katalogi) | `espmouse` (`host/espmouse`), `espmouse-proto` | `open-hands` (`host/open-hands`), `open-hands-proto` |
| plik wykonywalny | `espmouse.exe` | `oh.exe` |
| zmienne | `ESPMOUSE_<KLUCZ>`, `ESPMOUSE_GUARD_LOG`, `ESPMOUSE_FUZZ_*`, `ESPMOUSE_ESPTOOL_DIR` | `OPEN_HANDS_*` |
| konfiguracja | `%APPDATA%\espmouse\config.toml` | `%APPDATA%\open_hands\config.toml` |
| dane | `%LOCALAPPDATA%\espmouse\` (`calibration.json`, `audit.jsonl*`, `leader.lock`, `leader.json`) | `%LOCALAPPDATA%\open_hands\` |
| program | `%LOCALAPPDATA%\espmouse\bin\espmouse.exe` | `%LOCALAPPDATA%\open_hands\bin\oh.exe` |
| pipe lidera | `\\.\pipe\espmouse-<128 bit>` | `\\.\pipe\open_hands-<128 bit>` |
| serwer MCP (wpis w kliencie, `serverInfo`) | `espmouse` | `open_hands` |
| narzędzia MCP | `esp_*` | bez zmian (zmiana dopiero po teście klientów, ROADMAP L1) |
| firmware | napisy USB `espmouse`, `espmouse control`, `espmouse hid`; `bcdDevice` 0x0101; Kconfig `ESPMOUSE_*`; przestrzeń nazw C++ `espmouse` | `open_hands`, `open_hands control`, `open_hands hid`; `bcdDevice` 0x0102 (Windows trzyma napisy w cache, §5.2); `OPEN_HANDS_*`; `open_hands` |
| wersje | host 0.3.0, firmware 0.3.0 | host 0.3.1, firmware 0.3.1; protokół, VID/PID i caps bez zmian, więc host 0.3.1 działa z firmware 0.3.0 i odwrotnie |

Stara nazwa zostaje tylko w historii (`spike/`, `.specs/review/`, rejestr i changelog SPEC).

**Bez migracji (decyzja użytkownika 2026-11-30):** zmiana nazwy dzieje się przed pierwszym wydaniem, więc jedyną instalacją jest maszyna dewelopera. Stara wersja jest odinstalowywana ręcznie (wpis `espmouse` w klientach, procesy, foldery), a `oh install` instaluje nową od zera. Kod nie zna starej nazwy: nie czyta `ESPMOUSE_*`, nie kopiuje starych danych i nie rusza wpisów `espmouse`. Kalibracja powstaje od nowa przy pierwszym ruchu. Pierwsze dwie rundy recenzji specu (`.specs/review/codex-l1-spec-r*.md`) dotyczyły automatycznej migracji, z której zrezygnowano.

**GitHub:** zmiana nazwy repozytorium na `SychPL/open_hands`, gałąź `main` (domyślna), zdalne `master` usunięte. Lokalny katalog roboczy zostaje (zmiana nazwy folderu to osobna decyzja użytkownika).

**Testy:** `cargo test` i clippy, wektory przegenerowane, testy C++ protokołu, build firmware od zera. Na płytce: host 0.3.1 z firmware 0.3.0 (zgodność), potem firmware 0.3.1, Menedżer urządzeń pokazuje `open_hands`, `oh selftest` 23/23, `hil_m3.py`, `hil_m4.py`, `hil_m5.py` zielone na nowej binarce.

**Stan (2026-11-30): zrobione na Windows 11.** Firmware 0.3.1 wgrany, Windows pokazuje `open_hands`, `open_hands control`, `open_hands hid`. `cargo test` 36 testów hosta + proto + wektory, clippy czysto, C++ 196/196. Na płytce: `oh selftest` 23/23, `hil_m3.py` 25/25, `hil_m4.py` 15/15, `hil_m5.py` 11/11; wcześniej `oh status` z firmware 0.3.0 (zgodność). U użytkownika stara instalacja usunięta ręcznie, `oh install` zarejestrował `open_hands` w Claude Code, Claude Desktop i Codex CLI. Repozytorium `SychPL/open_hands`, gałąź `main`.

### M12 - aktualizacja firmware przez USB (OTA) i dioda statusu, firmware 0.4.0

**Cel:** firmware aktualizuje się przez ten sam port CDC, którym host steruje płytką, bez trybu pobierania (BOOT + RESET, zmiana portu). Zmianę zatwierdza człowiek przy płytce. Przy okazji dioda statusu z §5.5 (issue #1, `firmware/main/led.cpp`).

**Partycje (flash 2 MB, `firmware/partitions.csv`):** `nvs` 0x9000/0x4000, `otadata` 0xD000/0x2000, `phy_init` 0xF000/0x1000, `ota_0` 0x10000/0xF0000, `ota_1` 0x100000/0xF0000 (firmware ma ok. 0x41000). `CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE=y`. Przejście z 0.3.x na 0.4.0 wymaga jeszcze jednego wgrania w trybie pobierania albo przez flasher w przeglądarce (nowa tablica partycji i `ota_data_initial.bin`); kolejne wersje idą już przez OTA.

**Protokół (§6.3):** komendy natychmiastowe, obsługiwane w `rx_task`, poza slotem akcji.

| cmd | nazwa | payload żądania (B) | dane odpowiedzi |
|---|---|---|---|
| 0x30 | OTA_BEGIN | `size u32, digest[32]` (36) | `slot_size u32` |
| 0x31 | OTA_DATA | `offset u32, data[1..240]` (5..244) | – |
| 0x32 | OTA_END | – (0) | – |
| 0x33 | OTA_COMMIT | `digest[32]` (32) | `digest[32]` uruchomionego obrazu |
| 0x34 | OTA_ABORT | – (0) | – |

- **Skrót obrazu (`digest`):** SHA-256, który ESP-IDF dopisuje na końcu każdego obrazu aplikacji (ostatnie 32 bajty pliku `.bin`, liczone z całej reszty pliku). `esp_ota_end` sprawdza go względem treści, a `esp_partition_get_sha256` partycji aplikacji zwraca właśnie jego. Host przed wysłaniem liczy SHA-256 pliku bez ostatnich 32 bajtów i porównuje z nimi, a firmware na `OTA_END` porównuje `digest` z `OTA_BEGIN` z ostatnimi 32 odebranymi bajtami. To nie jest skrót całego pliku.
- Nowy status 0x1B `OTA_FAILED`, dane `err u8`: 1 nie da się rozpocząć zapisu, 2 błąd zapisu, 3 `digest` się nie zgadza (albo nie przyszło `size` bajtów), 4 obraz odrzucony przez `esp_ota_end`, 6 nic do zatwierdzenia (uruchomiony obraz nie czeka na zatwierdzenie), 7 uruchomiony obraz ma inny `digest` niż w `OTA_COMMIT` (nie zatwierdzony, reset go wycofa), 8 akcja odrzucona, bo uruchomiony obraz czeka na zatwierdzenie.
- Nowe zdarzenie 0xE6 `EVT_OTA`: `result u8` (0 = aktualizacja porzucona: anulowana, przeterminowana albo przerwana; 1 = potwierdzona, restart; 2 = gest był, ale `esp_ota_set_boot_partition` zawiódł, aktualizacja porzucona).
- `caps` bit 8 (0x100): OTA (firmware 0.4.0+). Starszy firmware odrzuca 0x30-0x34 jako `UNKNOWN_CMD`.
- **Stany:** brak → transfer (`OTA_BEGIN`) → czeka na potwierdzenie (`OTA_END`) → zatwierdzona (podwójne wciśnięcie `BOOT`, nieodwracalne) → restart. Od początku transferu do restartu akcje dostają `BUSY`.
- `OTA_BEGIN`: tylko w bieżącej sesji, przy uzbrojonej płytce (inaczej `DISARMED`), gdy żadna akcja nie jest w toku ani nic nie jest przytrzymane (inaczej `BUSY`); `size` od 32 (obraz ma co najmniej swój `digest`) do `slot_size` (inaczej `BAD_ARGS`). Porzuca poprzedni transfer albo oczekiwanie. Zapis przez `esp_ota_begin(..., OTA_WITH_SEQUENTIAL_WRITES)`: sektory są kasowane przy zapisie, nie cała partycja na starcie.
- `OTA_DATA`: `offset` równy liczbie zapisanych bajtów → zapis i SHA-256 przyrostowo. Powtórzenie ostatniego kawałka (ten sam `offset` i te same bajty, porównane z zachowaną kopią kawałka, np. retransmisja) → `OK` z `DUPLICATE`, bez zapisu. Inny `offset` albo inne dane pod tym samym `offset`, albo brak transferu → `BAD_ARGS`.
- `OTA_END`: zapisane == `size`, SHA-256 zgodny, `esp_ota_end` przyjmuje obraz → „czeka na potwierdzenie” i `OK`. Inaczej `OTA_FAILED` i transfer porzucony. Powtórzone `OTA_END` (ta sama sesja i `seq`, np. po utraconej odpowiedzi) w stanie „czeka” albo „zatwierdzona” → `OK` z `DUPLICATE`.
- `OTA_ABORT`: porzuca transfer albo oczekiwanie (`EVT_OTA 0`, gdy czekała); w stanie „zatwierdzona” nie zmienia już niczego. Bez aktualizacji → `OK`.
- **Przeterminowanie:** transfer bez postępu `OTA_DATA` przez 5 s → porzucony. Oczekiwanie na potwierdzenie trwa 60 s → potem `EVT_OTA 0`. Nowe `HELLO`, spadek DTR i odłączenie USB porzucają transfer i oczekiwanie (`EVT_OTA 0`), ale nie stan „zatwierdzona”.
- **Potwierdzenie przy płytce:** gest, którego płytka nie używa do niczego innego: **dwa krótkie wciśnięcia `BOOT`** (każde puszczone przed 500 ms, drugie zaczęte do 1 s po puszczeniu pierwszego). `OTA_END` sprawdza surowy stan GPIO `BOOT`: wciśnięty → `BUSY` (najpierw puść przycisk). Liczą się tylko wciśnięcia zaczęte po tym, jak `safety_task` po `OTA_END` zobaczył przycisk puszczony (po debounce). Gest → `esp_ota_set_boot_partition` (gdy zawiedzie: `EVT_OTA 2`, aktualizacja porzucona), stan „zatwierdzona”, `EVT_OTA 1`, sekwencja neutralna, `esp_restart()` po 200 ms (reset programowy, więc płytka startuje uzbrojona). Pierwsze wciśnięcie gestu jak zawsze przerywa i rozbraja; jedno wciśnięcie bez drugiego w ciągu 1 s, przytrzymanie dłuższe niż 500 ms (np. uzbrajanie) albo brak gestu przez 60 s → anulowanie, `EVT_OTA 0`. Wciśnięcie `BOOT` w trakcie transferu porzuca transfer. Dioda w oczekiwaniu miga na biało.
- **Zatwierdzenie nowego obrazu i wycofanie:** nowy obraz startuje jako `PENDING_VERIFY`. Do zatwierdzenia przyjmuje z akcji tylko te bez efektu, których używa sprawdzenie hosta (ruch względny (0, 0), `BUTTONS 0`, `KEYS` bez modyfikatorów i klawiszy); każda inna akcja → `OTA_FAILED 8`, także po restarcie lidera albo gdy sprawdzenie się nie powiodło i nikt jeszcze nie nacisnął `RESET`. Zatwierdza się (`esp_ota_mark_app_valid_cancel_rollback`) dopiero na `OTA_COMMIT` od hosta, który wcześniej sprawdził nowy firmware: `HELLO` z nowym `boot_id` i wersją z obrazu, `STATUS` poprawnie zdekodowany (25 B, płytka uzbrojona, USB zamontowane), a potem raporty bez żadnego efektu na pulpicie: ruch względny (0, 0), `BUTTONS 0`, `KEYS` z pustymi klawiszami (każde z `OK`; testują ścieżkę HID myszy i klawiatury, nie wysyłając niczego do okien). `OTA_COMMIT` niesie `digest` obrazu, który host wysłał. Firmware liczy `esp_partition_get_sha256` uruchomionej partycji i zatwierdza obraz tylko wtedy, gdy oba się zgadzają (inaczej `OTA_FAILED 7`, obraz zostaje `PENDING_VERIFY`, więc reset go wycofa); odpowiedź niesie `digest` uruchomionego obrazu. Poza `PENDING_VERIFY` → `OTA_FAILED 6`, także gdy płytka wycofała się do starego obrazu tej samej wersji. Powtórzony `OTA_COMMIT` (ta sama sesja i `seq`, po utraconej odpowiedzi) → zapamiętana odpowiedź z `DUPLICATE`. Reset przed `OTA_COMMIT` (awaria, watchdog, `RESET`, odłączenie zasilania) → bootloader wraca do poprzedniego obrazu. Pełnego kolejnego OTA nie da się sprawdzić przed zatwierdzeniem (ESP-IDF odmawia `esp_ota_begin` w `PENDING_VERIFY`), dlatego test wydania robi dwa kolejne cykle OTA.
- **Czasy flash a TWDT:** `esp_ota_begin`, zapis kawałka (z ewentualnym skasowaniem sektora), `esp_ota_end` i `esp_ota_mark_app_valid_cancel_rollback` wykonują się w `rx_task`, `esp_ota_set_boot_partition` (ponowna weryfikacja obrazu i zapis `otadata`) w `safety_task`. Firmware loguje czas każdej z nich, HIL sprawdza najdłuższy; wymaganie: poniżej 500 ms przy TWDT 1 s. W trakcie operacji flash zadania z kodem we flashu czekają (cache wyłączony), więc OTA idzie tylko wtedy, gdy nie biegnie żadna akcja.
- **Model zagrożeń (§12):** bez fizycznego podwójnego wciśnięcia `BOOT` po zakończeniu transferu, gestu nieużywanego do niczego innego, żaden proces, także innego konta z dostępem do COM, nie zmieni firmware. Obraz nie jest podpisany: zaufanie jak przy wgraniu z paczki wydania (SHA-256 sprawdza tylko kompletność transferu).

**Host:**
- `oh update-firmware [ścieżka]`: domyślnie `firmware\open_hands.bin` obok `oh.exe`, czyli z rozpakowanej paczki wydania. `oh install` kopiuje folder `firmware` z paczki do `%LOCALAPPDATA%\open_hands\bin\firmware`, więc zainstalowany `oh` zawsze ma firmware swojej wersji. Ścieżka może wskazywać plik `.bin` albo folder z `firmware\open_hands.bin` lub `open_hands.bin`.
- Sprawdza obraz przed wysłaniem (bajt 0xE9, wersja z `esp_app_desc_t` pod 0x30) i pokazuje „firmware X → Y”.
- Idzie przez lidera jak `oh release` (narzędzia `cli_update_firmware` i `cli_update_wait`, niedostępne dla agentów przez MCP). Odmawia, gdy ktoś trzyma lease (`control_busy`) albo firmware nie ma `caps` b8 (`firmware_incompatible`, wskazówka: wgraj 0.4.0 raz przez flasher). W trakcie aktualizacji narzędzia wejścia dostają `firmware_updating`.
- Aktualizacja należy do połączenia CLI, które ją zaczęło: zerwanie tego połączenia albo anulowanie wywołania przed potwierdzeniem wysyła `OTA_ABORT`, także w trakcie `cli_update_wait` (oczekiwanie sprawdza anulowanie co 200 ms, nie czeka na koniec wywołania).
- `EVT_OTA` nie niesie identyfikatora transferu: host opróżnia kolejkę zdarzeń przed `OTA_BEGIN`, a po `EVT_OTA 0` wysyła jeszcze `OTA_ABORT`, zanim zdejmie blokadę `firmware_updating` (`OTA_ABORT` bez odpowiedzi `OK`: host jawnie opuszcza DTR, bo port może jeszcze trzymać inne wywołanie, i zamyka połączenie; spadek DTR albo `HELLO` kolejnego połączenia kończą czekanie płytki), więc spóźnione zdarzenie poprzedniej aktualizacji nie zostawi płytki czekającej na gest. Gdy port zniknie przed `EVT_OTA 1` (restart), host od razu łączy się ponownie; po restarcie wersja z `HELLO` musi się zgadzać z wersją obrazu (inaczej `update_check_failed`).
- Kawałki po 240 B, postęp na stderr. Po `OTA_END` komunikat „naciśnij BOOT dwa razy szybko w ciągu 60 s (raz = anuluj)”, czekanie na `EVT_OTA` albo utratę portu (zdarzenie może zginąć przy restarcie USB). Potem lider łączy się z płytką ponownie (do 20 s) i rozstrzyga wynik z płytki, nie ze zdarzenia: nowy `boot_id` i wersja z obrazu, diagnostyka bez efektu na pulpicie (punkt „Zatwierdzenie”), `OTA_COMMIT` z `digest` pliku. Ten sam `boot_id` → nie było restartu (anulowane, przeterminowane albo `EVT_OTA 2`, jeśli doszło). `OTA_FAILED 6` → płytka nie działa na nowym obrazie; `OTA_FAILED 7` → działa inny obraz, nic nie zostało zatwierdzone. Gdy diagnostyka zawiedzie: komunikat „naciśnij RESET, płytka wróci do poprzedniego firmware”. Diagnostykę wysyła sam lider w ramach aktualizacji (blokada `firmware_updating` dotyczy narzędzi agentów, nie jego). Wynik: nowa wersja firmware albo powód porażki.

**Testy:**
- Protokół (Rust i C++): wektory `OTA_BEGIN`/`OTA_DATA`/`OTA_END`/`OTA_COMMIT`/`OTA_ABORT`, `EVT_OTA`, limity (`size` 0, dane 0 i 241 B). Host: test odczytu `digest` z pliku obrazu (SHA-256 treści równe ostatnim 32 bajtom, plik z naruszoną treścią odrzucony).
- Symulator (`host/proto/src/device.rs`) obsługuje OTA, z hakami testowymi na gest (podwójne wciśnięcie jako gotowe zdarzenie: granice czasowe gestu i debounce sprawdza HIL na płytce, rejestr R13), pojedyncze wciśnięcie i reset (wycofanie obrazu w `PENDING_VERIFY`, także po `OTA_FAILED 7`); testy dispatchera: pełny transfer, duplikat kawałka, inne dane pod tym samym `offset`, zły SHA-256, utracona odpowiedź `OTA_END` i `OTA_COMMIT`, utracone `EVT_OTA` (wynik z ponownego połączenia), `firmware_updating` dla akcji w trakcie, brak `caps` b8, zerwanie połączenia CLI → `OTA_ABORT`.
- Paczka: `manifest.json` i `flash.txt` zawierają `ota_data_initial.bin` pod adresem z `flasher_args.json` (sprawdza `tools/release.ps1`).
- Płytka: wgranie 0.4.0 w trybie pobierania; kolory diody; czasy operacji flash z logu (< 500 ms); `oh update-firmware` tym samym obrazem: anulowanie jednym wciśnięciem, przytrzymanie (uzbrajanie) nie zatwierdza, `BOOT` trzymany w chwili `OTA_END` → `BUSY`, przekroczenie 60 s, potwierdzenie (restart, wersja, `OTA_COMMIT` z właściwym SHA-256); dwa kolejne cykle OTA pod rząd (bramka wydania); wycofanie: obraz testowy, który odpowiada na `HELLO`, ale odrzuca `KEYS` (flaga builda), potwierdzony → host nie wysyła `OTA_COMMIT`, `RESET` → płytka wraca do poprzedniego, a `OTA_COMMIT` daje `OTA_FAILED 6`; regresja `hil_m3`, `hil_m4`, `hil_m5`, `oh selftest`.

**Stan (2026-11-30): zrobione na Windows 11.** Firmware i host 0.4.0. `tools/ci.ps1` zielone (45 testów hosta, proto, wektory, C++). Na płytce `tools/hil_ota.py`: transfer 283 KB w 7 s, anulowanie jednym wciśnięciem (płytka się rozbraja), przytrzymanie nie instaluje, dwie instalacje z rzędu (dwa razy) zatwierdzone przez host, obraz testowy odrzucający `KEYS` nie zatwierdzony i wycofany przez `RESET` (potem `oh selftest` 23/23); regresja `hil_m3` 25/25, `hil_m4` 15/15, `hil_m5` 11/11. Kod po 5 rundach Codex (`.specs/review/codex-m12-code*.md`), odrzucone znaleziska R14-R16.

### Ryzyka

| Ryzyko | Wpływ | Mitygacja |
|---|---|---|
| Windows mapuje abs tylko na monitor główny | druga połowa ekranu przez rel (wolniej, mniej dokładnie) | S0 mierzy; fallback rel; ewentualnie digitizer |
| Kolekcja abs bez przycisków nieakceptowana | brak trybu abs | wariant B (przyciski zawsze 0) |
| `rmcp` zmienia API | praca przy aktualizacji | dokładna wersja; cienki `mcp.rs` |
| Host MCP restartuje proces serwera między wywołaniami | częste zmiany lidera, utrata lease | sprawdzić w M3; wtedy proces lidera odłączony jako opcja v2 |
| Raw Input traktuje syntetyczne wejście innych narzędzi jako użytkownika | fałszywe `user_interrupt` | ignorowanie `hDevice = 0`; flaga wyłączenia w config |

---

## Changelog rund

- r0 (Codex, v0.1): 5 BLOCKER, 9 MAJOR, 2 MINOR. Wynik to v0.2 (D1–D17, rejestr R1–R8).
- r1 (Codex, v0.2): 4× P2. Naprawiono: pominięcie `seq` slotu przy zawinięciu i reguła kolejności (§6.1); `held_input_released` (§7.3); blokada lidera w profilu + losowa nazwa pipe'a (§7.3, D7/D8); `user_input_active` przed akcją (§7.3). Z uwag do implementacji: progi i ścieżki zastępcze bramki S0, strażnicy w M3, `layout_changed`, nowe testy (§11, §16).
- r2 (Codex): 2× P2, wszystkie znaleziska r0 i r1 zamknięte. Naprawiono: `DRAG` kończy się z wciśniętym przyciskiem, a host weryfikuje start i koniec przed wciśnięciem i puszczeniem (§5.6, §8); konflikty z przytrzymanym przyciskiem/klawiaturą → `BAD_ARGS`/`button_held` (§5.6, §8). Z uwag: `modifiers` w klik/drag zamiast trzymania klawiatury między wywołaniami, Raw Input także przy przytrzymaniu między wywołaniami, `HELLO` po neutralu, test secure desktop w S0, weryfikacja re-enumeracji w bramce S0, test LED przeniesiony do M4.
- r3 (Codex): 2× P2, znaleziska r2 zamknięte. Naprawiono: przerwanie przez USB zapisuje `ABORTED` w slocie zamiast go czyścić, slot czyści wyłącznie `HELLO` (§5.5, §6.2); okno fg o wyższym integrity level → `elevated_foreground`, bo UIPI oślepia strażników (§7.3). Z uwag: `caps_state_unknown` zamiast zawodnego `GetKeyState`, w S0 suspend z otwartym COM i DTR oraz test klawiatury, minimalny `keymap.rs` w M3.
- r4 (Codex): 1× P2, znaleziska r3 zamknięte. Naprawiono: `esp_scroll` z `x,y` weryfikuje pozycję przed `WHEEL` (§8). Z uwag: kryteria zaliczenia i ścieżki zastępcze dla pomiarów 5., 7. i 8. w S0; wynik do slotu tylko dla bieżącej sesji (§5.4); `elevated_foreground` także w trakcie akcji (§7.3). Koniec planowanych rund: trend 16 → 4 → 2 → 2 → 1, poprawka r4 powtarza wzorzec `esp_click` zweryfikowany w r2/r3.
