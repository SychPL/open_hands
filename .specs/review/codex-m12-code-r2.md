Przegląd statyczny commitu `265edf1`. Nie zmieniałem plików ani nie uruchamiałem testów sprzętowych.

- **P2 | host/open-hands/src/dispatch.rs:1276** - TRIGGER: stara aktualizacja wygasa w `safety_task`, a jej `EVT_OTA 0` zostaje wysłane dopiero po opróżnieniu kolejki i rozpoczęciu nowej aktualizacji; SKUTEK: `cli_update_wait` może uznać nowe oczekiwanie za anulowane, zwolnić blokadę hosta i zostawić obraz czekający na gest; ZMIANA: powiąż zdarzenie z konkretnym transferem albo po `EVT_OTA 0` wyślij `OTA_ABORT` przed zwolnieniem blokady.
- **P3 | host/open-hands/src/dispatch_tests.rs:315** - TRIGGER: nowy test dostarcza stare zdarzenie przed kolejnym `OTA_BEGIN`; SKUTEK: nie wykrywa wyścigu opisanego wyżej ani nie sprawdza ścieżek utraty portu i niezgodnej wersji po restarcie; ZMIANA: dodaj testy tych kolejności zdarzeń i odpowiedzi hosta.

Pozostałe poprawki r1 wyglądają na zamknięte w kodzie. `note_events` obsługuje zdarzenia potrzebne innym ścieżkom; nie znalazłem regresji `Drop` ani ponownego łączenia wynikającej z `alive`, ani odrzucenia poprawnego gestu przez nowe kontrole zboczy. HIL z R14 traktuję zgodnie z rejestrem decyzji.

VERDICT: REJECT


