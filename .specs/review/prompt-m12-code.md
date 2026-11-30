# M12 OTA przez USB - recenzja kodu

Spec M12 przeszedł recenzję (`.specs/review/codex-m12-spec-r*.md`). Kod jest w commitach `e9c98a5` (OTA i dioda, firmware 0.4.0) i `c3fffe4` (czytanie portu bez blokowania uchwytu, test HIL `tools/hil_ota.py`): `git show e9c98a5 c3fffe4`. Zrecenzuj implementację względem sekcji `### M12 - aktualizacja firmware przez USB (OTA) i dioda statusu, firmware 0.4.0` w `SPEC.md` (§16). Nie zmieniaj plików.

Pliki: `firmware/main/ota.cpp`, `ota.h`, `engine.cpp` (handle_ota, handle_action, HELLO, safety_task: gest, restart, abort przy DTR i USB, kolor diody), `led.cpp`, `firmware/partitions.csv`, `sdkconfig.defaults`, `firmware/components/protocol/` (kody, parse, describe), `host/proto/src/cmd.rs`, `host/proto/src/device.rs` (symulator), `host/open-hands/src/dispatch.rs` (update_firmware, update_wait, finish_update, firmware_updating, disconnect), `device.rs` (wątek czytający), `mcp.rs` i `main.rs` (CLI update-firmware), `install.rs` (copy_firmware), `tools/release.ps1`, `.github/workflows/ci.yml`.

Sprawdź:
1. Bezpieczeństwo: czy firmware da się zmienić bez fizycznego gestu; czy gest (dwa krótkie wciśnięcia po puszczeniu widzianym od `OTA_END`) jest liczony zgodnie ze specem; czy wciśnięcie BOOT nadal rozbraja płytkę i zatrzymuje akcje; czy akcje nie biegną w trakcie OTA; czy stan `kCommitted` nie da się cofnąć.
2. Firmware: wyścigi między `rx_task` i `safety_task` (mutex w `ota.cpp`, blokada `S`), obsługa duplikatów i retransmisji `OTA_DATA`, granice długości i offsetów, porzucenie transferu po 5 s, `OTA_COMMIT` (porównanie digestu z `esp_partition_get_sha256`, `PENDING_VERIFY`, błędy 6 i 7), TWDT przy zapisie flash, `esp_restart` po 200 ms.
3. Host: przepływ przez lidera, anulowanie i zerwanie połączenia CLI (`OTA_ABORT`), sprawdzenia po restarcie (nowy `boot_id`, STATUS, raporty bez efektu), mapowanie `OTA_FAILED`, czy agent nie przejmie płytki w trakcie; nowy wątek czytający (`bytes_to_read` w pętli): utrata danych, rozłączenie, koszt w bezczynności.
4. Wydanie: `release.ps1` (wersje, `ota_data_initial.bin`), artefakt CI, flasher w przeglądarce z nową tablicą partycji.
5. Testy: czy pokrywają ryzyka; czego brakuje.

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | plik:linia** - TRIGGER; SKUTEK; ZMIANA`. P1 = dziura bezpieczeństwa albo utrata działającej płytki; P2 = istotny błąd; P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
