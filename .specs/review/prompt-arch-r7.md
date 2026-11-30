# ARCHITECTURE.md - recenzja zgodności r7

Od r6 (`.specs/review/codex-arch-r6.md`, wcześniej r1-r5) dokument jest poprawiony; sprawdź, czy znaleziska r1-r6 są zamknięte, i całość jeszcze raz. Sprawdź `ARCHITECTURE.md` (nowy dokument po angielsku dla kontrybutorów) w bieżącym repozytorium. Nie zmieniaj plików.

Porównaj każde stwierdzenie z kodem (`firmware/main/*.cpp`, `firmware/components/protocol/`, `host/proto/src/`, `host/open-hands/src/`, `tools/`, `.github/workflows/`) i ze `SPEC.md` (gdy SPEC i kod się różnią, rozstrzyga kod). Szukaj: błędów faktów (nazwy plików, funkcje, kolejność kroków wywołania, które strażnik robi co i kiedy, limity, co działa w CI), rzeczy wprowadzających kontrybutora w błąd w sekcji "Where to start", oraz ważnych części, których brakuje do zrozumienia projektu. Nie zgłaszaj stylu.

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | ARCHITECTURE.md:linia** - PROBLEM; ZMIANA`. P1 = błąd faktu, P2 = istotne pominięcie albo mylące sformułowanie, P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
