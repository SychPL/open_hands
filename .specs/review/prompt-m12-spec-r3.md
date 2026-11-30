# M12 OTA przez USB - recenzja specu r3

Od r2 (`.specs/review/codex-m12-spec-r2.md`, wcześniej r1) spec jest poprawiony: gest potwierdzenia to podwójne wciśnięcie BOOT (nieużywane gdzie indziej), OTA tylko przy uzbrojonej płytce, surowy stan GPIO przy OTA_END i wymóg puszczenia po debounce, OTA_COMMIT ścisły z SHA-256 uruchomionego obrazu, diagnostyka bez efektu na pulpicie, wynik z ponownego połączenia zamiast ze zdarzenia, pomiar wszystkich operacji flash, porównanie bajtów kawałka, dwa cykle OTA w teście wydania. Sprawdź, czy znaleziska r1 i r2 są zamknięte, i całość.

Zrecenzuj sekcję `### M12 - aktualizacja firmware przez USB (OTA) i dioda statusu, firmware 0.4.0` w `SPEC.md` (§16). Nie zmieniaj plików.

Kontekst: `SPEC.md` §5.4-5.6 (model wykonania, bezpieczeństwo, BOOT), §6 (protokół), §12 (model zagrożeń); kod: `firmware/main/engine.cpp` (rx_task, safety_task, BOOT, uzbrajanie), `firmware/main/led.cpp`, `firmware/components/protocol/`, `host/proto/src/cmd.rs`, `host/proto/src/device.rs`, `host/open-hands/src/dispatch.rs`, `device.rs`, `mcp.rs` (ścieżka CLI przez lidera), `install.rs`; ESP-IDF 6.1 (`esp_ota_ops.h`, rollback w bootloaderze).

Sprawdź:
1. Bezpieczeństwo: czy da się zmienić firmware bez fizycznego przytrzymania BOOT; czy potwierdzenie gestem uzbrojenia jest jednoznaczne (np. przytrzymanie rozpoczęte przed `OTA_END`, BOOT wciśnięty w chwili `OTA_END`); stan uzbrojenia po restarcie; czy akcje nie mogą biec w trakcie OTA.
2. Wykonalność w ESP-IDF 6.1: `OTA_WITH_SEQUENTIAL_WRITES` w `rx_task` względem TWDT 1 s, rozmiar partycji przy flashu 2 MB, rollback (`PENDING_VERIFY`, zatwierdzanie przy `HELLO`), zachowanie po pierwszym wgraniu przez esptool (stan obrazu nieokreślony), wpływ nowej tablicy partycji na flasher i `flasher_args.json`.
3. Protokół: długości, duplikaty i retransmisje przy stop-and-wait (§6.1-6.2), zachowanie `PING`/watchdoga sesji w trakcie długiego transferu i 60 s oczekiwania, kolizje z istniejącymi kodami.
4. Host: przepływ przez lidera (lider tymczasowy i klient pipe), ponowne połączenie po restarcie, blokowanie akcji (`firmware_updating`), domyślna ścieżka obrazu i `oh install`.
5. Testy: czy pokrywają ryzyka, w tym wycofanie.

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | miejsce** - TRIGGER; SKUTEK; ZMIANA`. P1 = dziura bezpieczeństwa, utrata działającej płytki albo spec niewykonalny; P2 = istotna luka; P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
