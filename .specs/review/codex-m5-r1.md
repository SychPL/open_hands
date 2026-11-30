- **P1 | [tools/hil_m5.py:250](C:/Projekty/espmouse/tools/hil_m5.py:250)** - TRIGGER: użytkownik kopiuje nowe dane po `clip_save`; SKUTEK: końcowe `clip_restore` bezwarunkowo nadpisuje je starszą kopią; ZMIANA: wykryć zmianę schowka i nie przywracać nieaktualnego zapisu.
- **P1 | [tools/hil_m5.py:140](C:/Projekty/espmouse/tools/hil_m5.py:140)** - TRIGGER: `GlobalAlloc` albo `SetClipboardData` zawodzi podczas odtwarzania, np. przy braku pamięci; SKUTEK: `EmptyClipboard` już usunęło dane użytkownika, a skrypt nie sprawdza powodzenia przywrócenia każdego formatu; ZMIANA: przygotować uchwyty przed opróżnieniem schowka i sprawdzać każde wywołanie. [Microsoft: EmptyClipboard](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-operations).
- **P1 | [host/espmouse/src/install.rs:293](C:/Projekty/espmouse/host/espmouse/src/install.rs:293)** - TRIGGER: podczas aktualizacji kończy się miejsce po przemianowaniu starego EXE na `.old`; SKUTEK: `copy_binary` zgłasza błąd, lecz instalator nadal przepisuje działające wpisy klientów na brakujący lub niepełny EXE; ZMIANA: kopiować do pliku tymczasowego i przerwać rejestrację klientów, jeśli przygotowanie binarki się nie powiodło.
- **P2 | [tools/hil_m5.py:193](C:/Projekty/espmouse/tools/hil_m5.py:193)** - TRIGGER: pierwszy test `mute` zostaje przerwany po jednym naciśnięciu; SKUTEK: późniejsza korekta parzystości liczy tylko raporty drugiego testu, więc HIL może zakończyć się z odwróconym stanem wyciszenia użytkownika; ZMIANA: śledzić i wyrównywać parzystość wszystkich naciśnięć także przy błędzie testu.

To przegląd statyczny; firmware 0.3.0 i HIL M5 nie były tu uruchamiane.

VERDICT: REJECT


