# M12 OTA przez USB - recenzja specu r4

Od r3 (`.specs/review/codex-m12-spec-r3.md`, wcześniej r1-r2) spec jest poprawiony: definicja skrótu obrazu (dopisany SHA-256 ESP-IDF), OTA_COMMIT niesie oczekiwany digest i firmware porównuje go przed zatwierdzeniem (błąd 7), EVT_OTA 2 dla nieudanego ustawienia partycji. Kod firmware jest już w `firmware/main/ota.cpp` i `engine.cpp` (handle_ota, safety_task), symulator w `host/proto/src/device.rs`: sprawdź też ich zgodność ze specem. Sprawdź, czy znaleziska r1-r3 są zamknięte, i całość.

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
