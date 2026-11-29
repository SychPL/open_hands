Scenariusz z r4 dotyczący zmiany układu **podczas kalibracji** jest zamknięty: `calib()` odrzuca pomiar, a `move_hid()` ponownie sprawdza monitory po pozycjonowaniu. Pozostał jeden błąd w umiejscowieniu tej kontroli:

- **P1 - [dispatch.rs:707](/C:/Projekty/espmouse/host/espmouse/src/dispatch.rs:707)** - TRIGGER: przy `esp_click` ze współrzędnymi zrzutu i modyfikatorem Windows zmienia rozdzielczość podczas oczekiwania na odpowiedź `KEYS`; SKUTEK: lider wysyła `CLICK` bez kolejnej kontroli układu i może kliknąć w innym miejscu; KIERUNEK: sprawdź układ po `KEYS`, bezpośrednio przed `CLICK` lub `DRAG`, zwalniając modyfikatory przy odmowie.

To przegląd statyczny; nie edytowałem plików ani nie uruchamiałem testów.

VERDICT: REJECT


