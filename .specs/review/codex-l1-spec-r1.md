**P1 | SPEC.md:776** - Kopiowanie zostaje przerwane po skopiowaniu `audit.jsonl`, a stary lider po błędzie dopisuje do źródła; ponowne `oh install` nie nadpisze wcześniejszej kopii, więc nowy audyt pominie wpisy, które późniejszy purge może usunąć; zapisać stan kopiowania i przed ukończeniem ponownie porównać źródło z celem albo zgłosić konflikt bez oznaczania migracji jako udanej.

**P1 | SPEC.md:785** - `--purge-legacy` próbuje usunąć `leader.lock` podczas trzymania go na wyłączność; obecny `leader.rs` otwiera plik z `share_mode(0)`, więc usunięcie całego starego folderu w tej kolejności jest niewykonalne; określić bezpieczną kolejność zwolnienia blokady i usunięcia pliku oraz zachowanie przy wyścigu z uruchomieniem starej binarki.

**P1 | SPEC.md:765** - Użytkownik ma w zachowanym `sdkconfig` ustawione `CONFIG_ESPMOUSE_ARMED_ON_POWERON=n`; sama zmiana nazwy symbolu Kconfig przywróci domyślne `y`, przez co firmware po aktualizacji uzbroi się po resecie wbrew wcześniejszemu ustawieniu bezpieczeństwa; przenieść wartości starych symboli lub wymagać jawnego potwierdzenia nowych wartości przed buildem i flashowaniem.

**P2 | SPEC.md:776-778** - Krok 3 zapisuje znacznik przed zmianą nazwy starej binarki; gdy krok 4 zawiedzie, znacznik sugeruje ukończoną migrację i reguła ponowienia oparta na jego braku nie zadziała; rozdzielić stan skopiowanych danych od stanu zakończonej migracji i przetestować przerwanie po każdym kroku.

**P2 | SPEC.md:772-783** - `oh mcp` uruchomione przed `oh install` może zostać nowym liderem i trzymać starą blokadę; instalator zatrzymuje tylko procesy starej binarki, więc sam nie zdoła rozpocząć migracji i błędnie wskaże starego lidera; określić obsługę działającego lidera `oh`, kolejność obu blokad i zwalnianie nowej blokady przy nieudanej elekcji, także dla tymczasowego lidera CLI i klientów pipe.

**P2 | SPEC.md:775** - Stara blokada w profilu bieżącego użytkownika jest wolna, lecz proces innego użytkownika nadal trzyma globalny port COM; stwierdzenie, że blokada dowodzi braku dostępu do płytki, jest wtedy fałszywe, a migracja może zakończyć się sukcesem bez działającego nowego hosta; sprawdzać także dostępność portu i kończyć migrację błędem, gdy nie da się jej potwierdzić.

**P2 | SPEC.md:779** - Instalator usuwa własny wpis `espmouse`, po czym odkrywa cudzy wpis `open_hands` albo nie udaje się dodać nowego wpisu przez CLI Claude Code; klient zostaje bez działającej konfiguracji po wcześniejszej zmianie nazwy binarki; sprawdzać oba wpisy i zakres `User` przed pierwszą zmianą, a dla każdego klienta określić odzyskiwanie po częściowej edycji.

**P2 | SPEC.md:766** - L1 ustala wersję hosta i firmware na 0.3.1, podczas gdy ROADMAP.md:103-105 przewiduje pierwsze wydanie po L1 jako `open_hands-0.3.0.zip`; numer wydania, paczki i manifestu pozostaje sprzeczny; uzgodnić jedną wersję w obu dokumentach przed M6.

**P2 | SPEC.md:790-794** - Plan testów nie obejmuje pełnej migracji z działającym liderem 0.3.0, ponownego startu starej binarki podczas kopii ani późnego startu jej kopii, choć wymaga ich ROADMAP.md:66; test z `PATH` bez `claude` pomija też rzeczywistą ścieżkę Claude Code, a bez kopii drzewa `Packages\Claude_*` nie sprawdzi MSIX; dodać te scenariusze z atrapą CLI i całym profilem w katalogach testowych oraz sprawdzać, że wszystkie rozpoznane ścieżki pozostają w piaskownicy.

VERDICT: REJECT


