Przegląd statyczny, bez zmian w plikach. `OTA_ABORT` nie cofa już zatwierdzonego gestem obrazu: firmware ignoruje go w stanie `kCommitted`. R15 uzasadnia odłożenie testów ponownego połączenia, ale poprawka r2 nie daje gwarancji anulowania, gdy komenda nie dotrze.

- **P2 | host/open-hands/src/dispatch.rs:1346** - TRIGGER: spóźnione `EVT_OTA 0` dotyczy poprzedniej próby, a `OTA_ABORT` bieżącej próby nie dociera do płytki; SKUTEK: host zgłasza anulowanie i zdejmuje `firmware_updating`, choć płytka nadal czeka na gest; ZMIANA: po niepotwierdzonym anulowaniu nie zwalniaj blokady, dopóki nie potwierdzisz przerwania próby lub zamknięcia jej sesji.
- **P2 | host/open-hands/src/dispatch.rs:1324** - TRIGGER: nowy obraz uruchamia się, lecz sprawdzenie wersji, statusu lub neutralnych komend kończy się błędem; SKUTEK: blokada znika i narzędzia wejścia mogą użyć obrazu, którego diagnostyka nie przeszła, zanim użytkownik naciśnie RESET; ZMIANA: blokuj wejście do potwierdzonego wycofania obrazu albo pomyślnego zatwierdzenia aktualizacji.
- **P3 | host/open-hands/src/dispatch_tests.rs:269** - TRIGGER: stare `EVT_OTA 0` przychodzi dopiero po nowym `OTA_BEGIN`; SKUTEK: nowa asercja sprawdza jedynie wysłanie `OTA_ABORT` po zdarzeniu bieżącej próby, więc nie wykrywa wyścigu z r2; ZMIANA: dodaj test tej kolejności zdarzeń i stanu płytki po anulowaniu.

VERDICT: REJECT


