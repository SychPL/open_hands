Przegląd statyczny, bez edycji plików. Trzy poprawki z r1 są domknięte: ustalenie okna i kontrola przed ramkami TYPE, pionowa skala zrzutu oraz zachowanie `steps_done` po późnym ABORT. Kontrola `display_check` nadal ma lukę czasową.

- **P1 - [dispatch.rs:533](C:/Projekty/espmouse/host/espmouse/src/dispatch.rs:533)** - TRIGGER: układ monitorów zmienia się po `display_unchanged`, gdy `guards()` czeka na odpowiedź STATUS; SKUTEK: klik ze zrzutu może użyć starych współrzędnych po kalibracji nowego ekranu; KIERUNEK: sprawdź generację ponownie bezpośrednio przed pierwszą akcją pozycyjną.
- **P1 - [dispatch.rs:1100](C:/Projekty/espmouse/host/espmouse/src/dispatch.rs:1100)** - TRIGGER: właściciel wykona `esp_button down` między zakończeniem `release_all()` a odebraniem lease przez `release --force`; SKUTEK: przycisk zostaje wciśnięty, choć CLI zgłasza zwolnienie; KIERUNEK: wykonaj zwolnienie i odebranie lease w jednej sekcji blokady akcji.
- **P2 - [config.rs:70](C:/Projekty/espmouse/host/espmouse/src/config.rs:70)** - TRIGGER: plik dopuszcza secure desktop, a operator ustawia `ESPMOUSE_ALLOW_SECURE_DESTKOP=false`; SKUTEK: nieznana zmienna jest ignorowana bez `config_error`, więc strażnik pozostaje wyłączony; KIERUNEK: wykrywaj wszystkie nieznane zmienne `ESPMOUSE_*` i odrzucaj całą konfigurację.
- **P2 - [audit.rs:36](C:/Projekty/espmouse/host/espmouse/src/audit.rs:36)** - TRIGGER: przy rotacji czytnik trzyma `audit.jsonl` bez `FILE_SHARE_DELETE`; SKUTEK: rename zawodzi, a kolejne wpisy audytu są po cichu tracone; KIERUNEK: obsłuż błąd rotacji tak, by zapis miał ścieżkę awaryjną albo utrata była jawna.
- **P2 - [mcp.rs:231](C:/Projekty/espmouse/host/espmouse/src/mcp.rs:231)** - TRIGGER: na VM z jednym vCPU trwa kodowanie dużego zrzutu PNG, gdy przychodzi anulowanie `esp_type`; SKUTEK: synchroniczny zrzut blokuje jedyny wątek Tokio i opóźnia ABORT, więc tekst nadal się wpisuje; KIERUNEK: przenieś przechwytywanie i kodowanie do `spawn_blocking`.

VERDICT: REJECT


