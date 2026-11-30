# M12 OTA przez USB - recenzja kodu r5

Od r4 (`.specs/review/codex-m12-code-r4.md`) jest commit `9de358e` (`git show 9de358e`): `Esp::ota_abort` bez odpowiedzi `OK` jawnie opuszcza DTR (`Device::set_dtr(false)`), zanim wyczyści urządzenie lidera; `disconnect()` i ścieżka błędu `update_firmware` nie trzymają już mutexu `dev` w trakcie `ota_abort` (zakleszczenie wykryte nowym testem); symulator kończy transfer albo czekanie na DTR drop jak firmware; test `an_unanswered_abort_ends_the_boards_wait_with_a_dtr_drop` (zgubione `OTA_ABORT`, urządzenie trzymane przez inne wywołanie; bez `set_dtr` pada).

Nie zmieniaj plików. Sprawdź, czy znalezisko r4 jest zamknięte i czy poprawka nie wprowadziła nowych błędów (np. inne miejsca z mutexem `dev` trzymanym przez wywołanie, które może go czyścić; skutek opuszczenia DTR dla innych wywołań w toku na tym samym urządzeniu). Potem całość M12 względem sekcji M12 w `SPEC.md` §16.

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | plik:linia** - TRIGGER; SKUTEK; ZMIANA`. P1 = dziura bezpieczeństwa albo utrata działającej płytki; P2 = istotny błąd; P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
