**P1 | [ROADMAP.md:95](/C:/Projekty/espmouse/ROADMAP.md:95)** - L3 dodaje okno espmouse z sekcją „Uprawnienia”, ale M10 chroni okna open_mess i huba, nie to okno. Jeśli można w nim zmienić strażniki, agent sterujący przez espmouse może je wyłączyć; objąć okno ustawień ochroną M10 i próbami HIL, zanim L3 zostanie zaliczone.

**P2 | [ROADMAP.md:70](/C:/Projekty/espmouse/ROADMAP.md:70)** - L2 obiecuje jedną aktualizację rodziny, lecz `install --from` odmawia dla zainstalowanego produktu, a aktualizację z huba planuje dopiero L3. L2 nie ma ścieżki spełniającej ten cel; dodać ją do `open_setup` albo przenieść obietnicę i kryterium wspólnej aktualizacji do L3.

**P2 | [ROADMAP.md:74](/C:/Projekty/espmouse/ROADMAP.md:74)** - Nowe `uninstall` nie ma zasady zachowania danych, choć open_mess przechowuje lokalne nagrania i bazy, a kryterium sprawdza tylko wpisy MCP; ustalić zachowanie danych domyślnie i osobne, jawne usuwanie danych oraz sprawdzić oba warianty.

**P3 | [ROADMAP.md:51](/C:/Projekty/espmouse/ROADMAP.md:51)** - Tabela podaje `%APPDATA%\open_mess\` jako jedyną dzisiejszą lokalizację danych, podczas gdy kod i instalator obsługują `OPEN_MESS_DATA_DIR`; oznaczyć ścieżkę jako domyślną i uwzględnić nadpisanie przy wykrywaniu istniejącej instalacji w L2.

VERDICT: REJECT
