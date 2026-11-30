# M12 OTA przez USB - recenzja kodu r2

Od r1 (`.specs/review/codex-m12-code.md`, prompt `prompt-m12-code.md`) kod jest poprawiony w commicie `265edf1` (`git show 265edf1`): ponowne sprawdzenie uzbrojenia po `ota::begin`, granice gestu sprawdzane na zboczach, opróżnienie kolejki zdarzeń przed `OTA_BEGIN` (z testem), wyjście z oczekiwania po utracie portu (`Device::is_alive`), porównanie wersji po restarcie, zegar symulatora w `bytes_to_read`, poprawka `hil_ota.py`. Pozycja P3 o HIL jest w rejestrze jako R14 (`SPEC.md` §15). Nie zmieniaj plików.

Sprawdź, czy znaleziska r1 są zamknięte i czy poprawki nie wprowadziły nowych błędów (w tym: czy `note_events` przed `OTA_BEGIN` nie gubi zdarzeń, które inne ścieżki muszą zobaczyć; czy `alive` ustawiane przez wątek czytający nie psuje ponownego łączenia ani `Drop`; czy nowe warunki gestu w `ota.cpp` nie odrzucają poprawnego podwójnego wciśnięcia). Potem całość M12 jak w r1: `firmware/main/ota.cpp`, `engine.cpp`, `host/open-hands/src/dispatch.rs`, `device.rs`, `sim.rs`, `dispatch_tests.rs`, `tools/hil_ota.py`, względem sekcji M12 w `SPEC.md` §16.

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | plik:linia** - TRIGGER; SKUTEK; ZMIANA`. P1 = dziura bezpieczeństwa albo utrata działającej płytki; P2 = istotny błąd; P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
