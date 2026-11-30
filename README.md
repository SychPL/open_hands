# open_hands

Serwer MCP, który daje agentowi AI prawdziwą mysz i klawiaturę USB HID, zbudowaną z płytki ESP32-S3. Windows widzi zwykłe urządzenie wejściowe, a nie wstrzykiwane wejście. Host (Rust) pilnuje wyłączności zadań, sprawdza, gdzie naprawdę trafił kursor, i przerywa akcję, gdy przejmujesz sterowanie. Pełna specyfikacja: [SPEC.md](SPEC.md).

v1: Windows 10/11 x64, płytka podłączona do tego samego PC, na którym działa agent.

## Sprzęt

ESP32-S3-DevKitC-1 (albo inna płytka S3 z natywnym USB, np. ESP32-S3-Zero). Do komputera podłączasz port **USB** (natywny), nie `UART`.

- **Stop awaryjny:** krótkie wciśnięcie `BOOT` przerywa akcję, puszcza wszystko i rozbraja urządzenie. Uzbrojenie: przytrzymaj `BOOT` 2 s. Agent nie może tego zrobić za ciebie.
- Sprzętowe odcięcie to wyjęcie kabla USB.
- LED: zielony = gotowe, żółty = brak sesji hosta, czerwony = rozbrojone, niebieski błysk = akcja.

## Instalacja

1. **Firmware.** Z paczki wydania (`dist\open_hands-<wersja>\firmware`): przez przeglądarkę (ESP Web Tools z `manifest.json`) albo `esptool` z linii w `flash.txt`. Gdy na płytce działa już open_hands, wejdź w tryb download: przytrzymaj `BOOT`, naciśnij `RESET`, puść `BOOT` i użyj portu, który się pojawi (303A:1001). Ze źródeł: `firmware\build.ps1 [-Port COMx -Flash]`.
2. **Host i klienci MCP.** `oh install` kopiuje program do `%LOCALAPPDATA%\open_hands\bin\` i rejestruje go jako serwer `open_hands` w znalezionych klientach: Claude Code (zakres user, przez `claude mcp`), Claude Desktop, Cursor i Codex CLI. `--dry-run` pokazuje, co by się zmieniło; potem zrestartuj klientów. `oh uninstall` usuwa tylko wpisy, które wskazują na ten plik. `oh ports` pokazuje port płytki, a `oh status` stan urządzenia.
3. **Ręcznie**, gdy wolisz bez instalatora. Claude Code: `claude mcp add -s user open_hands -- "%LOCALAPPDATA%\open_hands\bin\oh.exe" mcp`. Claude Desktop (`claude_desktop_config.json`):

   ```json
   { "mcpServers": { "open_hands": { "command": "C:\\Users\\<ty>\\AppData\\Local\\open_hands\\bin\\oh.exe", "args": ["mcp"] } } }
   ```

   Kilka hostów MCP naraz działa: pierwszy proces zostaje liderem i trzyma port COM, pozostałe łączą się z nim przez named pipe. Po zamknięciu lidera kolejny proces przejmuje urządzenie.

## Narzędzia

| Narzędzie | Co robi |
|---|---|
| `esp_status` | urządzenie, kalibracja, lease, monitory, kursor, konfiguracja |
| `esp_control` | `begin` / `end` / `status` lease; każde narzędzie wejścia wymaga `control_id` |
| `esp_move`, `esp_click`, `esp_drag`, `esp_scroll` | ruch z weryfikacją kursora; klik i drag nie wykonują się, gdy kursor chybi |
| `esp_button` | przytrzymanie / puszczenie przycisku (puszczany po 30 s) |
| `esp_keys` | skrót albo sekwencja skrótów (`ctrl+s`, `["ctrl+a", "delete"]`) |
| `esp_type` | tekst przez układ klawiatury okna na pierwszym planie, sprawdzony przed wpisaniem |
| `esp_paste` | tekst przez schowek: dowolny Unicode (emoji, CJK), długi tekst w ułamku sekundy; tylko z `paste_enabled = true` |
| `esp_media` | wycisz, głośniej, ciszej, play/pause, następny, poprzedni, stop (firmware 0.3.0) |
| `esp_screenshot` | zrzut monitora albo regionu; jego `screenshot_id` pozwala klikać w piksele obrazu (`coords: "screenshot"`) |
| `esp_input_status` | kursor, okno na pierwszym planie, wciśnięte klawisze, Caps Lock, układ |
| `esp_calibrate` | wymuszenie pomiaru mapowania mysz → ekran |
| `esp_release_all` | natychmiastowe puszczenie wszystkiego; zawsze dozwolone |

Host odmawia akcji na ekranie blokady i w monicie UAC (`secure_desktop`), nad oknem administratora (`elevated_foreground`) i gdy trzymasz klawisz (`user_input_active`). Ruch twojej myszy albo klawiatury w trakcie akcji przerywa ją (`user_interrupt`).

## Konfiguracja

`%APPDATA%\open_hands\config.toml` (wszystkie klucze opcjonalne, tu wartości domyślne):

```toml
port = "auto"                     # albo "COM7"
watchdog_ms = 1500
lease_idle_s = 300
allow_secure_desktop = false      # NIE włączaj bez powodu, patrz niżej
allow_elevated_foreground = false
redact_text = true                # audyt zapisuje tylko długość i SHA-256 tekstu
type_per_key_ms = 12              # 30+ dla RDP, maszyn wirtualnych i aplikacji Electron
tolerance_px = 1
screenshot_max_width = 1568
paste_enabled = false             # esp_paste: nadpisuje twój schowek, patrz niżej
```

`esp_paste` wkłada tekst do schowka i naciska Ctrl+V. Tekst zostaje w schowku (poprzednia zawartość nie wraca), ale nie trafia do historii schowka (Win+V) ani do synchronizacji w chmurze. Przed Ctrl+V host sprawdza, że w schowku nadal jest jego tekst; gdy inny program go podmienił, nic nie jest wklejane (`clipboard_changed`).

Każdy klucz można nadpisać zmienną `OPEN_HANDS_<KLUCZ>` (np. `OPEN_HANDS_PORT=COM7`). Błędny plik jest ignorowany w całości (obowiązują wartości domyślne), a `esp_status` pokazuje `config_error`.

Dane w `%LOCALAPPDATA%\open_hands\`: `calibration.json`, `audit.jsonl` (+ `.1`, `.2`; po 10 MB), `leader.lock`, `leader.json`.

## CLI

```
oh mcp                      serwer MCP (stdio)
oh ports                    porty COM, oznaczona płytka
oh status                   stan (przez lidera albo jako lider tymczasowy)
oh release [--force]        puść wszystko; --force odbiera też cudzy lease
oh calibrate                pomiar mapowania (rusza kursorem)
oh selftest [--long|--boot] test firmware; tylko gdy żaden serwer MCP nie trzyma płytki
oh install [--dry-run]      instalacja w %LOCALAPPDATA%\open_hands\bin i rejestracja w klientach MCP
oh uninstall [--dry-run]    usunięcie wpisów open_hands z klientów (plik zostaje)
```

## Ryzyko, o którym musisz wiedzieć

- Wpięty open_hands daje każdemu programowi twojego konta wejście, które Windows traktuje jak fizyczne, także na bezpiecznym pulpicie. Program z dostępem do portu COM może więc kliknąć „Tak” w monicie UAC w trybie zgody. Strażnik `secure_desktop` chroni tylko przed agentem korzystającym z open_hands. Na koncie administratora ustaw UAC na „monituj o poświadczenia” albo wypinaj urządzenie, gdy go nie używasz.
- Klawiatura HID wpięta do cudzego komputera to z definicji BadUSB.
- Receipt potwierdza, gdzie był kursor i co wysłało urządzenie, nie efekt na ekranie. Agent powinien sprawdzać ekran (`esp_screenshot`).

## Ograniczenia v1

- `esp_type` wpisuje tylko znaki z bieżącego układu klawiatury. Bez IME (CJK) i bez znaków składanych przez martwe klawisze (np. `ê`). Znak samego martwego klawisza (`~` na polskim programisty) działa. Resztę wkleja `esp_paste`.
- Pozycjonowanie tylko bezwzględne: punkt poza zasięgiem raportów abs daje `out_of_bounds`.
- Caps Lock: z firmware starszym niż 0.2.0 host nie wie, czy Windows przysłał już stan diod. `esp_media` wymaga firmware 0.3.0.

## Rozwój

- `cd host && cargo test && cargo clippy --all-targets`. Testy dispatchera działają na symulatorze firmware, bez płytki.
- Testy sprzętowe (klikają i piszą wyłącznie we własnym oknie `tools/hil_target.py`; nie ruszaj wtedy myszy): `python tools/hil_m3.py [--long]`, `python tools/hil_m4.py`, `python tools/hil_m5.py` (naciska „wycisz” parzystą liczbę razy; schowek zapisuje i przywraca), `python tools/leader_e2e.py`, `python tools/mcp_e2e.py`, `oh selftest`.
- Wymagające człowieka: `python tools/hil_guards.py`, `python tools/hil_uac_probe.py`, `oh selftest --boot`.
- Wydanie: `firmware\build.ps1`, potem `tools\release.ps1` → `dist\`.
