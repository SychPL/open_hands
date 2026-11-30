**P1 | [ROADMAP.md:96](/C:/Projekty/espmouse/ROADMAP.md:96)** - D-5 pozwala rozpocząć L3 bez M10b, choć L3 dodaje okno espmouse służące do zmiany strażników; samo ostrzeżenie w hubie nie spełnia obietnicy, że to okno jest zawsze chronione. Wymagać skutecznej ochrony i testu tego okna także w wariancie D-5.

**P1 | [ROADMAP.md:79](/C:/Projekty/espmouse/ROADMAP.md:79)** - Dzisiejsze `espmouse status` zwraca wersję firmware, ale nie wersję hosta; `--json` nie dodaje tej informacji. Wykrywanie wersji istniejącej instalacji nie zadziała opisanym sposobem; dodać wersję hosta przed wydaniem M6 albo wskazać inną sprawdzalną metodę przejęcia instalacji.

**P2 | [ROADMAP.md:82](/C:/Projekty/espmouse/ROADMAP.md:82)** - CDC nie potwierdza tożsamości procesu. Nowa komenda może umożliwić programowe wejście do ROM także poza hostem espmouse, podczas gdy §12 uznaje inne konta Windows za niezaufane; przed stwierdzeniem, że model zagrożeń się nie zmienia, sprawdzić dostęp do COM z drugiego konta i odpowiednio ograniczyć dostęp albo zawęzić gwarancję.

**P2 | [ROADMAP.md:66](/C:/Projekty/espmouse/ROADMAP.md:66)** - Kryterium usunięcia starej nazwy z repozytorium przeczy wymaganym w L1 aliasom `ESPMOUSE_*` oraz kodowi migracji starej ścieżki, wpisu MCP i blokady. Ograniczyć je do nazw używanych przez nową instalację, dopuszczając starą nazwę w kodzie i testach zgodności.

VERDICT: REJECT

