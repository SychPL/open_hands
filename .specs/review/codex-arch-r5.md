**P1 | ARCHITECTURE.md:96** - Elekcja zachodzi także przy `esp_control begin`, zanim proces otworzy COM; zmień „first tool call that needs the device” na „first tool call that needs the backend”.

**P1 | ARCHITECTURE.md:185** - `oh selftest` nie przemieszcza kursora: wysyła `MOVE_REL(0,0)` i F24; usuń informację o ruchu kursora.

**P2 | ARCHITECTURE.md:57** - Opis watchdoga pomija wątek hosta wysyłający `PING` co `wd_ms/4`, także podczas długiej akcji; dopisz, jak host utrzymuje sesję.

**P2 | ARCHITECTURE.md:128** - Brakuje ważnej różnicy względem SPEC §7.4: bieżący dispatcher pozycjonuje wyłącznie ruchem bezwzględnym i zwraca `out_of_bounds` poza zasięgiem kalibracji; zaznacz, że regulator względny ze SPEC nie jest zaimplementowany.

VERDICT: REJECT
