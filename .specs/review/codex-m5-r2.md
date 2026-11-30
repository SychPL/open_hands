Trzy poprawki z r1 są obecne. Ochrona schowka w HIL pozostaje niepełna.

- **P1 | [tools/hil_m5.py:197](C:/Projekty/espmouse/tools/hil_m5.py:197)** - TRIGGER: użytkownik ma już `paste_enabled = true`, a HIL jest liderem; SKUTEK: test oczekujący `paste_disabled` wkleja `x` do bieżącego okna i nadpisuje schowek przed jego zapisaniem; ZMIANA: sprawdzać konfigurację i pomijać tę próbę, gdy wklejanie jest włączone.
- **P1 | [host/espmouse/src/clip.rs:96](C:/Projekty/espmouse/host/espmouse/src/clip.rs:96)** - TRIGGER: `GlobalAlloc` lub `SetClipboardData` zawodzi po `EmptyClipboard`; SKUTEK: poprzednia zawartość schowka znika, choć `esp_paste` zwraca błąd i nie wkleja tekstu; ZMIANA: przygotować blok tekstu przed opróżnieniem schowka.
- **P1 | [tools/hil_m5.py:260](C:/Projekty/espmouse/tools/hil_m5.py:260)** - TRIGGER: użytkownik kopiuje nowe dane po `clip_save`, lecz przed testowym `esp_paste`; SKUTEK: test je nadpisuje, a na końcu przywraca starszą kopię, tracąc nowe dane; ZMIANA: sprawdzić zmianę schowka bezpośrednio przed próbą wklejenia i pominąć test przy konflikcie.

To przegląd statyczny; firmware 0.3.0 i pełny HIL nie zostały tu uruchomione.

VERDICT: REJECT
