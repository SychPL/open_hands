- **P1 | ROADMAP.md:62-66** - Migracja sprawdza, że stara blokada lidera jest wolna, ale nie zapewnia jej wyłączności podczas kopiowania. Klient MCP może wtedy ponownie uruchomić starą binarkę, dopisać audit do kopiowanych danych i zostać liderem obok nowej wersji; zablokować start starego lidera przez cały okres migracji i przetestować jego ponowny start w trakcie kopiowania.
- **P2 | ROADMAP.md:94,97** - Potwierdzenie wpisu przez hub może zaliczyć `ui_ready`, mimo że własne UI open_mess nie wystartowało. Obecny warunek obejmuje gotowość Tauri i zasobnika; zachować gotowość UI produktu jako osobny warunek okresu próbnego, obok potwierdzenia huba, i przetestować awarię startu UI.
- **P2 | ROADMAP.md:91-97** - L3 sprawdza działający hub i powrót ikony open_mess po jego awarii, ale nie wymaga uruchomienia huba po zalogowaniu. Po restarcie komputera wspólna ikona może więc w ogóle się nie pojawić; objąć L3 startem huba dla użytkownika oraz testem po ponownym logowaniu.

VERDICT: REJECT
