**P2 | ARCHITECTURE.md:30** - Stwierdzenie, że agent działa wszędzie tam, gdzie fizyczzna mysz, pomija domyślną odmowę na secure desktop i nad oknem administratora; rozdziel możliwości USB HID od ograniczeń hosta.

**P1 | ARCHITECTURE.md:56** - Max hold nie wynosi zawsze 30 s: to domyślna wartość Kconfig, konfigurowalna w zakresie 1-120 s; podaj wartość domyślną i zakres.

**P1 | ARCHITECTURE.md:56** - `safety_task` nie steruje diodą LED; w firmware brak obsługi diody sygnalizacyjnej opisanej w SPEC; usuń tę funkcję z opisu stanu kodu.

**P2 | ARCHITECTURE.md:56** - Opis bezpieczeństwa pomija 1-sekundowy task watchdog, unieważnienie sesji po spadku DTR oraz neutralny raport przed akcją po wznowieniu USB; dodaj te ścieżki, bo określają zachowanie po zawieszeniu i rozłączeniu.

**P1 | ARCHITECTURE.md:59** - Trzymanie `BOOT` przez 2 s nie jest jedyną drogą ponownego uzbrojenia: firmware domyślnie startuje uzbrojony po `POWERON`, `EXT`, `SW` i `USB`; opisz osobno uzbrojenie po resecie i po przytrzymaniu `BOOT`.

**P1 | ARCHITECTURE.md:83** - `oh mcp` nie wybiera lidera ani nie otwiera COM przy starcie procesu; elekcja następuje przy pierwszym wywołaniu wymagającym backendu, a COM otwiera się przy pierwszym dostępie do urządzenia; popraw kolejność, także opis przejęcia roli po wyjściu lidera.

**P1 | ARCHITECTURE.md:91** - Nie każde wywołanie zwraca opisany receipt: `esp_control` i `esp_status` mają inne odpowiedzi, a część akcji, np. `esp_type`, nie zwraca `cursor_after`; ogranicz opis do pól faktycznie zwracanych przez dane narzędzia.

**P1 | ARCHITECTURE.md:94** - Strażnicy nie są wszyscy sprawdzani „before and during every action”: `user_input_active` jest kontrolowany przed akcją, a `focus_changed` dotyczy wybranych operacji tekstowych i sekwencji; opisz czas działania każdego strażnika osobno.

**P1 | ARCHITECTURE.md:109** - `ToUnicodeEx` weryfikuje znak, ale mapowanie znaku na klawisz zaczyna się od `VkKeyScanExW`; popraw kolejność i role funkcji.

**P2 | ARCHITECTURE.md:111** - `esp_paste` wymaga `paste_enabled=true`, a tekst pozostaje w schowku po wywołaniu; dodaj oba warunki przy wskazaniu tej drogi dla znaków niemapowalnych.

**P1 | ARCHITECTURE.md:119** - Audit nie jest bezwarunkowo pozbawiony treści: przy `redact_text=false` zapisuje surowe argumenty; zaznacz, że redakcja jest domyślną opcją konfiguracji.

**P1 | ARCHITECTURE.md:126** - Po pozycjonowaniu `esp_click` nie wywołuje ponownie pełnego sprawdzenia strażników; przed `CLICK` sprawdza stan przerwania zgłoszony przez hooki; opisz tę rzeczywistą kolejność.

**P2 | ARCHITECTURE.md:128** - Odbiór ostatniego raportu przez host USB nie potwierdza skutku w Windows ani aplikacji; dopisz tę granicę potwierdzenia i możliwość wyniku `uncertain` przy utracie odpowiedzi.

**P2 | ARCHITECTURE.md:148** - Testy dispatchera na symulatorze nie obejmują narzędzi pozycyjnych, bo symulator nie przesuwa rzeczywistego kursora; zaznacz tę lukę i rolę testów sprzętowych.

**P2 | ARCHITECTURE.md:157** - „Where to start” pomija wymagany przed kodem plan zmiany w SPEC §16 i jego recenzję w `.specs/review/`; dodaj ten krok dla nowego narzędzia i komendy.

**P2 | ARCHITECTURE.md:159** - Nowa komenda protokołu wymaga również obsługi w `firmware/main/engine.cpp` oraz aktualizacji symulatora w `host/proto/src/device.rs`; uzupełnij wskazanie plików.

**P1 | ARCHITECTURE.md:160** - Podane polecenie regeneracji wektorów nie działa w PowerShell i uruchomione z katalogu repo nie znajdzie `Cargo.toml`; podaj wariant dla PowerShell wykonywany z `host/`.

**P2 | ARCHITECTURE.md:161** - „Any ESP32-S3 with native USB works now” pomija zależność awaryjnego przycisku od `CONFIG_OPEN_HANDS_BOOT_GPIO`, domyślnie GPIO0; wskaż konieczność dobrania konfiguracji do płytki.

**P2 | ARCHITECTURE.md:163** - Wskazówki dla portu na Linux/macOS pomijają `screen.rs` oraz liczne bezpośrednie wywołania `win.rs` w `dispatch.rs`; dopisz je do zakresu portowania.

VERDICT: REJECT
