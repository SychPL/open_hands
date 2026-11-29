Z r3 zamknięto poprawki `OTHER_VARS` i `drag window_under_cursor`. Kontrola geometrii zrzutu nadal ma lukę.

- **P1 - [dispatch.rs:690](C:/Projekty/espmouse/host/espmouse/src/dispatch.rs:690)** - TRIGGER: rozdzielczość zmienia się po pobraniu listy monitorów na początku `calib()`, lecz przed pomiarami HID; SKUTEK: kalibracja mierzy już nowy ekran, ale `same_layout(&c)` porównuje zrzut ze starą listą zapisaną w `c`, więc `esp_click` może kliknąć stare współrzędne w innym miejscu zamiast zwrócić `stale_screenshot`; KIERUNEK: sprawdzić bieżącą listę monitorów po kalibracji oraz bezpośrednio przed kliknięciem.

Przegląd statyczny, bez uruchamiania testów i bez edycji plików.

VERDICT: REJECT


