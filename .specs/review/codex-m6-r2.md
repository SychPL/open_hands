**P1 | host/open-hands/src/audit.rs:83** - `esp_control` akceptuje dodatkowe pole o nazwie z listy `PLAIN`, np. `key` z krótką treścią, a audit zapisuje je jawnie; `redact_text=true` nie chroni tej treści; zachowuj jawnie tylko wartości sprawdzone względem typu i narzędzia, pozostałe haszuj.

**P1 | host/open-hands/src/audit.rs:84** - dodatkowe pole `key` może być obiektem z zagnieżdżoną krótką treścią, a kontrola tokenów przepuszcza cały obiekt; drugie znalezisko P1 z r1 pozostaje otwarte w tym wariancie; nie zwalniaj obiektów z redakcji na podstawie samej nazwy pola.

Pozostałe znaleziska r1 są zamknięte; uwagę o `shot.rs` przyjmuję za odrzuconą na podstawie wskazanego przebiegu CI. Plików nie zmieniono.

VERDICT: REJECT
