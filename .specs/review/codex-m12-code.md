Przegląd statyczny. Nie uruchamiałem testów ani nie zmieniałem plików.

- **P2 | firmware/main/engine.cpp:531** - TRIGGER: `safety_task` obsłuży wciśnięcie BOOT między sprawdzeniem `S.armed` a `ota::begin()`; SKUTEK: płytka zostaje rozbrojona, ale transfer rozpoczyna się już po tym, jak `ota::tick()` sprawdził przycisk, więc to wciśnięcie go nie porzuca; ZMIANA: po rozpoczęciu OTA sprawdź ponownie stan uzbrojenia i porzuć transfer, jeśli BOOT zdążył rozbroić płytkę.

- **P2 | host/open-hands/src/dispatch.rs:1338** - TRIGGER: po zerwaniu poprzedniego połączenia `OTA_ABORT` zostawi `EVT_OTA 0` w kolejce, a kolejne `cli_update_wait` odczyta je po nowym `OTA_END`; SKUTEK: lider zgłosi anulowanie i zwolni blokadę, choć nowy obraz nadal czeka na gest; ZMIANA: usuń stare zdarzenia przed `OTA_BEGIN` i nie kończ oczekiwania na podstawie samego `EVT_OTA 0` bez anulowania bieżącej aktualizacji.

- **P2 | host/open-hands/src/dispatch.rs:1331** - TRIGGER: port znika przy restarcie, zanim host odbierze `EVT_OTA 1`; SKUTEK: lider czeka do 65 s przed ponownym połączeniem i `OTA_COMMIT`, a po zamknięciu kanału zdarzeń może przez ten czas wykonywać pustą pętlę; ZMIANA: odróżnij rozłączenie czytnika od 200 ms timeoutu i od razu przejdź do ponownego połączenia.

- **P2 | tools/hil_ota.py:72** - TRIGGER: `oh selftest` wypisze na przykład `10 failed`; SKUTEK: warunek `"0 failed" in st.stdout` uzna nieudany test wycofania obrazu za zaliczony; ZMIANA: sprawdzaj kod wyjścia i dokładnie sparsowaną liczbę błędów.

- **P3 | firmware/main/ota.cpp:266** - TRIGGER: drugie wciśnięcie zostanie wykryte w ticku tuż po upływie 1 s lub puszczenie nastąpi tuż po 500 ms; SKUTEK: warunki sprawdzane tylko przy `!pressed` lub przed `release_edge` mogą zaakceptować gest poza granicą o jeden tick; ZMIANA: sprawdź odstęp przy `press_edge` i czas trzymania przy `release_edge`.

- **P3 | host/open-hands/src/dispatch.rs:1368** - TRIGGER: nowy obraz zgłasza w `HELLO` wersję inną niż wersja odczytana z pliku; SKUTEK: host może zwrócić sukces mimo niespełnienia wymaganego sprawdzenia wersji; ZMIANA: porównaj `now` z `u.version` przed `OTA_COMMIT`.

- **P3 | tools/hil_ota.py:75** - TRIGGER: obecny HIL jest jedyną bramką sprzętową M12; SKUTEK: nie sprawdza trzymania BOOT podczas `OTA_END`, limitu 60 s, kolorów LED ani czasu operacji flash poniżej 500 ms; ZMIANA: dodaj te przypadki i pomiar z logu UART. Testy hosta wymagają też scenariuszy utraconych `EVT_OTA`, odpowiedzi `OTA_END` i `OTA_COMMIT`.

VERDICT: REJECT


