# M12 OTA przez USB - recenzja kodu r3

Od r2 (`.specs/review/codex-m12-code-r2.md`) jest commit `3e38cbd` (`git show 3e38cbd`): po `EVT_OTA 0` host wysyła `OTA_ABORT`, zanim zdejmie blokadę `firmware_updating` (test sprawdza to w `firmware_update_sends_the_image_and_blocks_input_until_the_board_decides`); SPEC M12 opisuje obsługę `EVT_OTA`; brakujące testy ścieżek ponownego połączenia są w rejestrze jako R15 (`SPEC.md` §15) z uzasadnieniem. Nie zmieniaj plików.

Sprawdź, czy znaleziska r2 są zamknięte (albo uzasadnione w rejestrze) i czy poprawka nie wprowadza nowych błędów, np. czy `OTA_ABORT` po `EVT_OTA 0` może przerwać coś, co nie powinno być przerwane. Potem całość M12 (`firmware/main/ota.cpp`, `engine.cpp`, `host/open-hands/src/dispatch.rs`, `device.rs`, `sim.rs`, `dispatch_tests.rs`, `tools/hil_ota.py`) względem sekcji M12 w `SPEC.md` §16.

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | plik:linia** - TRIGGER; SKUTEK; ZMIANA`. P1 = dziura bezpieczeństwa albo utrata działającej płytki; P2 = istotny błąd; P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
