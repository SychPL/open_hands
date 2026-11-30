- **P2 | host/open-hands/src/dispatch.rs:1256** - TRIGGER: `OTA_ABORT` nie dostaje `OK`, `set_dtr(false)` zwraca błąd bez opuszczenia DTR, a inne wywołanie nadal trzyma `Device`; SKUTEK: host usuwa `dev` i zdejmuje `firmware_updating`, choć płytka może nadal czekać na gest `BOOT`; ZMIANA: obsłuż błąd DTR i utrzymaj blokadę do potwierdzenia końca sesji, na przykład przez nowe `HELLO` albo upływ czasu oczekiwania. Dodaj test błędu `set_dtr`.

Zakleszczenie z r4 jest usunięte. Przy udanym opuszczeniu DTR znalezisko r4 jest zamknięte; ścieżka błędu pozostaje otwarta. W pozostałej części M12 nie znalazłem nowego P1 ani P2 względem `SPEC.md` §16. To przegląd statyczny - nie uruchamiałem testów ani HIL i nie zmieniałem plików.

VERDICT: REJECT
