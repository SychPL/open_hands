# M12 OTA przez USB - recenzja kodu r4

Od r3 (`.specs/review/codex-m12-code-r3.md`) jest commit `dd02d70` (`git show dd02d70`):
- obraz w `PENDING_VERIFY` przyjmuje z akcji tylko te bez efektu, których używa sprawdzenie hosta; inne → `OTA_FAILED 8` (firmware `engine.cpp` `no_effect`, `ota::unverified`, i symulator), więc nieudane sprawdzenie albo restart lidera nie oddają agentom niezatwierdzonego obrazu;
- każde `OTA_ABORT` hosta idzie przez `Esp::ota_abort`: bez odpowiedzi `OK` port się zamyka, a spadek DTR i `HELLO` kolejnego połączenia kończą czekanie płytki;
- test `a_late_cancel_event_does_not_leave_the_board_waiting` (spóźnione `EVT_OTA 0` po `OTA_END` bieżącej próby; bez `OTA_ABORT` z `3e38cbd` pada) i rozszerzony test symulatora;
- SPEC M12: kod 8, zasada dla `PENDING_VERIFY`, zachowanie przy nieudanym `OTA_ABORT`.

Nie zmieniaj plików. Sprawdź, czy znaleziska r3 są zamknięte i czy poprawki nie wprowadziły nowych błędów (np. czy bramka w `handle_action` nie blokuje sprawdzenia hosta, `RELEASE_ALL` ani sekwencji neutralnej; kolejność blokad `S` i mutexu `ota`; czy zamknięcie portu w `ota_abort` nie psuje wywołań w toku). Potem całość M12 względem sekcji M12 w `SPEC.md` §16.

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | plik:linia** - TRIGGER; SKUTEK; ZMIANA`. P1 = dziura bezpieczeństwa albo utrata działającej płytki; P2 = istotny błąd; P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
