Wskazane przypadki z r1-r3 są poprawione, ale pozostaje nowy wariant wycieku. Pozostały sprawdzony zakres nie dał znalezisk. Plików nie zmieniono; testów nie uruchamiałem.

**P1 | host/open-hands/src/audit.rs:118** - TRIGGER: `esp_move` z `x: {"sekret klienta": 0}` trafia do audytu także wtedy, gdy deserializacja odrzuci wywołanie; SKUTEK: `strings(v)` nie sprawdza nazw zagnieżdżonych pól, więc audit zapisuje `sekret klienta` jawnie przy `redact_text=true`; ZMIANA: zachowuj jawnie tylko wartości zgodne z oczekiwanym typem pola, a niepoprawne obiekty i tablice haszuj w całości.

VERDICT: REJECT


