# espmouse - roadmapa

Stan na 2026-11-30: S0 i M1-M5 zrobione i przetestowane na płytce pod Windows 11 (firmware 0.3.0, host 0.3.0, szczegóły w `SPEC.md` §16). Ten plik zastępuje §13 SPEC jako plan na dalej. Pierwszą wersję zaproponował Codex (`.specs/review/codex-roadmap-r1.md`); sekcja o linii produktów z open_mess powstała przy scalaniu i przeszła 10 rund recenzji Codex (`.specs/review/codex-roadmap-r*.md`, trend znalezisk 10, 10, 10, 5, 3, 4, 4, 4, 3). Znaleziska r10 (1×P1, 2×P2) są wprowadzone bez kolejnej rundy; dalsze szczegóły dopracują specy L1-L3.

## Kierunek

espmouse daje agentowi AI ręce i oczy na komputerze użytkownika: sprzętową mysz i klawiaturę, które Windows traktuje jak fizyczne, oraz zrzuty ekranu. open_mess (`SychPL/open_mess`) daje temu samemu agentowi komunikatory użytkownika. Razem tworzą jedną linię: **agent pracuje na twoim komputerze, a granice wyznaczasz ty, nie agent.**

Oba produkty zostają osobnymi programami, bo mają różne odpowiedzialności i różny model procesu: open_mess to demon, który trzyma konta, sekrety i połączenia sieciowe; espmouse to lider wybierany spośród serwerów MCP, z hookami Win32, portem COM i własnym firmware. W jednym procesie zwykły błąd jednej części (awaria, wyciek, zawieszenie) dotykałby obu naraz. Dla użytkownika mają jednak wyglądać i działać jak jedna rodzina: wspólne nazewnictwo (L1), jeden instalator i aktualizator (L2) oraz hub z jedną ikoną w zasobniku, pod którą dokłada się każdy kolejny serwer MCP rodziny, a okna produktów wyglądają tak samo (L3). Do tego wspólne zasady (niżej) i punkty styku w bezpieczeństwie (M10) i głosie (M11).

Wspólne zasady linii:
- **Działa jak osobne prawdziwe urządzenie** i nie psuje oficjalnych aplikacji (open_mess: osobne urządzenie Teams; espmouse: fizyczny HID USB, bez `SendInput`).
- **Uprawnienia egzekwuje program, nie agent.** Zgoda wyrażona w czacie z agentem nie wystarcza.
- **Treść od innych osób i z ekranu to dane, nigdy polecenia.**
- **Gdzie trafiają dane:** programy działają na komputerze użytkownika i niczego nie wysyłają same z siebie. Wychodzi tylko to, co wynika z funkcji: wiadomości do platformy komunikatora, a wiadomości, zrzuty ekranu i receipts do agenta, którego użytkownik podłączył, i przez niego do dostawcy modelu. Nagrania i transkrypcje open_mess oraz kalibracja i audit espmouse zostają na dysku.
- **Logi bez treści:** stany, kody, liczby. W open_mess obowiązuje (`AGENTS.md`). W espmouse dopiero po M6: audit zastępuje dziś haszem tylko pole `text` (`audit.rs`), a `task_id`, `who`, `keys` i inne pola zapisuje wprost.

## Priorytety

| Kamień | Wartość dla użytkownika | Koszt | Ryzyko | Udział użytkownika |
|---|---|---|---|---|
| L1 - wspólne nazewnictwo | wysoka dla spójności, tania teraz, droga po publicznym wydaniu | niski | zmiana nazwy w kodzie, firmware i konfiguracjach klientów | D-1 |
| L2 - wspólny instalator i aktualizacja | wysoka: jedna instalacja obu produktów, firmware i klientów MCP | średni | zmiany w dwóch repozytoriach naraz, podpis wydań | wybór produktów, test na czystym profilu |
| L3 - hub: jedna ikona w zasobniku | średnia teraz, rośnie z każdym kolejnym MCP | średni | przeniesienie ikony open_mess, kontrakt zasobnika | projekt menu huba |
| M6 - wydanie 0.3.0, CI, konwencje linii | wysoka: instalacja i aktualizacja z jednego sprawdzalnego wydania | średni | rozbieżność paczki ze źródłem, ograniczenia CI | test pobrania i flashowania; D-1, D-2 |
| M7 - bezpieczeństwo po wznowieniu | wysoka: przytrzymane wejście zwolnione po uśpieniu | średni | test wymaga uśpienia PC | uśpienie, wybudzenie, płytka |
| M10 - ochrona zatwierdzania open_mess | wysoka przy obu produktach i „z potwierdzeniem” w open_mess | średni | identyfikacja okien powiadomień | test z prawdziwym zatwierdzaniem open_mess |
| M8 - dwa hosty i dwa konta | średnia | średni | Claude Desktop może zachować się inaczej niż klient testowy | Claude Desktop, drugie konto Windows |
| M9 - Windows 10 i drugi monitor | warunkowa | średni lub wysoki | bez sprzętu nie da się zamknąć kryteriów | Windows 10, drugi monitor |
| M11 - dyktowanie przez open_mess | opcjonalna (D-3) | średni po stronie open_mess | wymaga nowej funkcji open_mess | D-3, spec w open_mess |

Kolejność: L1, M6, M7, M10 (badanie i strażnik na Windows 11), L2, L3, M8, M9 (Windows 10, w tym macierz M10 już z hubem), M11 tylko po D-3. D-1 najlepiej zapada przed tagiem `v0.3.0`, bo zmiana nazwy po wydaniu kosztuje więcej; bez decyzji wydanie idzie jako espmouse, a L1 robi migrację później. M7 idzie przed M10, bo to otwarty pomiar bezpieczeństwa samego espmouse. M10 nie czeka na M9, ale ochrona na Windows 10 jest deklarowana dopiero po M9. L2 i L3 dotykają obu repozytoriów, więc każdy zaczyna się specem w repozytorium rodziny i przechodzi recenzję tak jak specy open_mess; zmiany w open_mess (`om install`, ikona przy hubie) idą jego procesem.

## Linia produktów: L1-L3

Wspólne kawałki rodziny (konwencje, biblioteka instalatora, hub z ikoną w zasobniku, zestaw UI) mieszkają w osobnym repozytorium rodziny (roboczo `SychPL/open`), a nie w żadnym z produktów. Produkty zależą od niego, nie od siebie nawzajem: espmouse działa bez open_mess i odwrotnie. Rodzina jest otwarta: każdy kolejny własny serwer MCP dostaje kontrakt huba (szablon w repozytorium rodziny) i dokłada się do tej samej ikony zamiast przynosić własną. Cudze serwery z własną ikoną ją zachowują; hub pokazuje tylko ich wpis.

### L1 - wspólne nazewnictwo

**Cel:** po nazwie, folderze, zmiennej i serwerze MCP widać, że produkt należy do rodziny.

Konwencja wzorem `AGENTS.md` open_mess („Product name”). Kolumna „status” mówi, co przy zmianie nazwy espmouse się dzieje: **nowe** (nowa nazwa od razu), **migrowane** (stare dane przeniesione przy pierwszym starcie), **trwałe** (nie zmienia się), **n/d** (nie dotyczy).

| Element | open_mess (dziś) | espmouse (dziś) | espmouse w rodzinie (propozycja, D-1) | status |
|---|---|---|---|---|
| nazwa, repozytorium | `open_mess`, `SychPL/open_mess` | `espmouse`, `SychPL/espmouse` | `open_hands`, `SychPL/open_hands` | nowe (GitHub przekierowuje starą nazwę repozytorium) |
| gałąź | `main` | `master` | `main` | nowe |
| crate'y | `open-mess-*` | `espmouse`, `espmouse-proto` | `open-hands`, `open-hands-proto` | nowe |
| plik wykonywalny | `om` | `espmouse` | `oh` | nowe |
| zmienne środowiska | `OPEN_MESS_*` | `ESPMOUSE_*` | `OPEN_HANDS_*` | nowe; stare czytane jeszcze przez jedną wersję z ostrzeżeniem |
| konfiguracja | `%APPDATA%\open_mess\` (domyślnie; `OPEN_MESS_DATA_DIR` nadpisuje) | `%APPDATA%\espmouse\config.toml` | `%APPDATA%\open_hands\config.toml` | migrowane |
| dane lokalne | `%LOCALAPPDATA%\open_mess\` | `%LOCALAPPDATA%\espmouse\` (kalibracja, audit, `leader.lock`, `leader.json` z nazwą pipe'a `\\.\pipe\espmouse-<losowe 128 bit>`) | `%LOCALAPPDATA%\open_hands\` | kalibracja i audit migrowane; `leader.lock`, `leader.json` i pipe (`open_hands-<losowe>`) powstają od nowa, nie są kopiowane |
| program | `%LOCALAPPDATA%\open_mess\bin` | `%LOCALAPPDATA%\espmouse\bin` | `%LOCALAPPDATA%\open_hands\bin` | nowe |
| zadania Harmonogramu | `open_mess`, `open_mess-update` | brak | brak | n/d |
| AUMID powiadomień | `open_mess.daemon`, `open_mess.update` | brak | brak (do czasu powiadomień) | trwałe w open_mess |
| serwer MCP | `open_mess` | `espmouse` | `open_hands` | migrowane (wpis w kliencie) |
| narzędzia MCP | bez prefiksu (`status`, `send`) | `esp_*` | patrz niżej | |
| USB | - | producent, produkt `espmouse`, interfejsy `espmouse control` / `espmouse hid` | `open_hands`, `open_hands control` / `open_hands hid` | nowe (firmware z podniesionym `bcdDevice`, bo Windows trzyma napisy deskryptora w cache dla tego samego VID/PID/serial, §5.2); VID/PID bez zmian |

- `open_hands` to propozycja („ręce” agenta obok jego komunikatorów); inne: `open_hid`, `open_input`. Wybór w D-1.
- **Narzędzia MCP:** nazwy `esp_*` zostają. Zmiana na nazwy bez prefiksu tylko wtedy, gdy test w Claude Code, Claude Desktop, Cursor i Codex pokaże, że każdy klient odróżnia narzędzia po nazwie serwera; wtedy stare nazwy zostają aliasami przez jedną wersję.
- **Migracja (w `install` nowej wersji):** dzisiejszy `install` podmienia binarkę przy działającym liderze (stary proces działa dalej z `.old`), więc migracja potrzebuje nowego kroku. Najpierw zatrzymanie wszystkich procesów starej wersji (lider i serwery MCP klientów: `install` prosi o zamknięcie klientów albo kończy procesy `espmouse.exe` tego użytkownika) i potwierdzenie, że `leader.lock` i port COM są wolne; bez tego migracja się nie zaczyna. Od tej chwili do końca kopiowania `install` sam trzyma starą blokadę `leader.lock`, więc klient MCP, który w tym czasie uruchomi starą binarkę, nie zostanie liderem i nie dopisze audytu do kopiowanych danych. Potem kopia konfiguracji z `%APPDATA%` oraz kalibracji i audytu z `%LOCALAPPDATA%` do nowych folderów, bez ruszania źródeł, ze znacznikiem ukończenia w nowym folderze: przerwana migracja dokańcza się przy następnym `install` albo starcie. Gdy kopia się nie uda, nowa wersja działa na starych folderach i zgłasza to w `esp_status`. Stare foldery usuwa dopiero `uninstall --purge-legacy`, nigdy migracja.
- **Stara ścieżka uruchamiania po migracji:** migracja zmienia nazwę starej binarki na `espmouse.exe.migrated` (dane zostają), a nowa wersja, dopóki istnieje stary folder, trzyma także starą blokadę `%LOCALAPPDATA%\espmouse\leader.lock`. Dopóki nowa wersja działa, stara nie zostanie drugim liderem. Gwarancja nie obejmuje dowolnych kopii starej binarki uruchomionych, gdy nowa nie działa, więc migracja nie jest zaliczona, dopóki w klientach są aktywne wpisy wskazujące starą binarkę lub jej kopię: `install` je wypisuje (wynik `manual`) i użytkownik rozwiązuje je ręcznie.
- **Wpisy klientów przy migracji:** stary wpis `espmouse` jest rozpoznawany wyłącznie po znanej starej ścieżce (`%LOCALAPPDATA%\espmouse\bin\espmouse.exe` z argumentem `mcp`) i tylko taki jest usuwany i zastępowany wpisem `open_hands`. Każdy inny wpis o nazwie `espmouse` albo `open_hands` zostaje nietknięty i dostaje wynik `manual`. To zmiana względem dzisiejszego `install`, który wpis `espmouse` z inną komendą nadpisuje (`Updated`); obowiązuje we wszystkich klientach, z testami dla każdego.
- Zasada open_mess „CLI daje te same narzędzia co MCP” dochodzi w espmouse stopniowo; dziś CLI ma `status`, `release`, `selftest`, `install`.
- **Kryterium:** test migracji na kopii profilu z wersją 0.3.0 i działającym liderem (konfiguracja, kalibracja, audit, wpisy MCP własne i cudze zachowane, stare foldery nietknięte, jeden lider po migracji), także migracji przerwanej w połowie i dokończonej, ponownego startu starej binarki w trakcie kopiowania (nie zostaje liderem, audit bez nowych wpisów) oraz późnego startu starej binarki z kopii przy działającej nowej wersji (nie zostaje liderem), a migracja z aktywnym wpisem na starą binarkę kończy się `manual`, nie sukcesem; nowa instalacja nie używa starej nazwy w żadnym pliku, folderze, wpisie, zmiennej ani nazwie USB (stara nazwa zostaje tylko w kodzie zgodności: migracja, aliasy `ESPMOUSE_*`, rozpoznawanie starego wpisu i blokady, oraz w ich testach); `hil_m3/m4/m5` i `selftest` zielone pod nową nazwą; po aktualizacji firmware na używanym profilu Menedżer urządzeń pokazuje nową nazwę.

### L2 - wspólny instalator i aktualizacja

**Cel:** jedna instalacja i jedna aktualizacja całej rodziny: wybrane produkty, firmware i wpisy w klientach MCP.

Dziś każdy produkt robi to sam: open_mess ma `scripts/install.ps1` (pracuje na zbudowanym `om.exe` i modułach, zadanie Harmonogramu) i samoaktualizację z GitHub Releases (`crates/open-mess/src/update/`: zgoda zapisana w bazie, wstrzymanie demona, moduły, kopie baz, zadanie pomocnika, okres próbny); espmouse ma `espmouse install` (podmiana przez `.new`/`.old`, rejestracja w Claude Code, Claude Desktop, Cursor, Codex) i ręczne flashowanie.

- **Kontrakt instalacji produktu.** Każdy produkt ma polecenie `install --from <rozpakowana paczka> [--dry-run] [--json]` i `uninstall` (domyślnie zostawia dane użytkownika: konfigurację, kalibrację, audit, bazy, nagrania; usuwa je tylko jawne `uninstall --purge-data` z listą tego, co zniknie), które robi **pierwszą** instalację tego produktu z wycofaniem przy błędzie i zwraca wynik w JSON. Gdy produkt jest już zainstalowany, `install --from` odmawia i wskazuje ścieżkę aktualizacji produktu, więc nie da się nim ominąć zgody, wstrzymania demona i okresu próbnego open_mess. Dla open_mess to nowe polecenie `om install` zastępujące `scripts/install.ps1` dla paczki z wydania (spec po stronie open_mess). Instalator rodziny nigdy nie kopiuje plików produktu ani nie pisze konfiguracji klientów sam.
- **Jeden właściciel wpisu MCP:** wpis w kliencie zapisuje i usuwa wyłącznie `install`/`uninstall` danego produktu (przez bibliotekę rodziny). Instalator rodziny tylko je wywołuje. Zasady konfliktu z dzisiejszego `install.rs` (kopia `.bak`, kontrola zmiany pliku przed zapisem, usuwanie tylko własnych wpisów) plus nadpisywanie tylko własnych wpisów (L1) obowiązują wszystkie produkty.
- **Biblioteka rodziny** (crate w repozytorium rodziny): rejestracja serwerów MCP w klientach (przeniesiona z `install.rs` z testami) i podmiana pliku wykonywalnego z wycofaniem. Z samoaktualizacji open_mess przechodzą do biblioteki tylko części wspólne i już przetestowane (sprawdzenie wydania, pobranie, weryfikacja podpisu); zgoda, wstrzymanie pracy, okres próbny i kopie baz zostają w open_mess, a ich testy muszą przejść bez zmian.
- **Podpisane wydania:** instalator rodziny uruchamia `install` produktu i flashuje firmware wyłącznie z paczki, której podpisany manifest (pliki hosta i firmware z sumami SHA-256) weryfikuje przypiętym kluczem tego produktu, tym samym schematem podpisu co wydania open_mess. Weryfikator open_mess przyjmuje dziś w manifeście tylko `om.exe` i moduły `.wasm`, więc schemat dostaje listę dozwolonych plików per produkt (dla espmouse: plik hosta i części firmware z offsetami), z testami podpisu, kompletności, wersji i odmowy downgrade'u. Prywatne wydanie z M6 z samą sumą SHA-256 jest do instalacji ręcznej, nie przez instalator rodziny.
- **Punkt startowy zaufania:** podpisy paczek nic nie dają, jeśli podmieniony `open_setup.exe` pominie ich weryfikację. Instalator rodziny jest więc weryfikowany niezależnie od siebie: podpis Authenticode (koszt w D-2) albo, do tego czasu, atestacja GitHub (`gh attestation verify`) i suma SHA-256 w notatkach wydania, sprawdzana przed pierwszym uruchomieniem; jego własne aktualizacje idą przez podpisany manifest jak paczki produktów. Test: zmieniony plik instalatora nie przechodzi weryfikacji podpisu ani atestacji. Bez tego instalator rodziny nie wychodzi poza użytek prywatny.
- **Istniejące instalacje:** `open_setup` wykrywa zainstalowane już produkty (znane ścieżki `bin`, zadanie `open_mess`, folder danych z `OPEN_MESS_DATA_DIR` użytkownika albo domyślny, wersja z `--version` samej binarki, bez demona i bez płytki; `status` służy osobno do oceny, czy produkt działa), porównuje binarkę z podpisanym manifestem jej wydania i dopisuje ją do rejestru jako zweryfikowaną albo jako „niezweryfikowana” do najbliższej aktualizacji; niczego przy tym nie reinstaluje. Test na używanym profilu z działającym open_mess i espmouse 0.3.0.
- **Instalator rodziny** (`open_setup.exe` z wydań repozytorium rodziny): wybór produktów, pobranie i weryfikacja paczek, wywołanie `install` każdego wybranego produktu, rejestr zainstalowanych produktów (`%APPDATA%\open\products.json`) dla aktualizacji i huba (L3). Błąd jednego produktu nie wycofuje drugiego, który zainstalował się poprawnie.
- **Aktualizacja:** `open_setup update` (w L3 także przycisk w hubie) sprawdza wydania produktów z rejestru i dla każdego z nowszym wydaniem wywołuje jego ścieżkę aktualizacji; samą aktualizację prowadzi produkt (open_mess: swoja zgoda, wstrzymanie demona i okres próbny; espmouse: weryfikacja paczki, zatrzymanie procesów jak przy migracji L1, bez downgrade'u). Firmware aktualizowany razem z hostem.
- **Firmware bez dotykania płytki (najpierw próba sprzętowa):** komenda „restart do bootloadera” w firmware. Przed restartem host puszcza wejście (`RELEASE_ALL`) i zamyka COM; po restarcie instalator czeka na urządzenie ROM (303A:1001) i wiąże je z wybraną płytką po adresie MAC (aplikacja podaje MAC jako numer seryjny USB; czy ROM zgłasza go tak samo, sprawdza próba sprzętowa); przy niejednoznaczności, np. dwóch płytkach w trybie ROM, użytkownik wskazuje płytkę albo flashowanie się nie zaczyna. Potem flashuje, czeka na powrót aplikacji (303A:4E54) i sprawdza wersję przez `HELLO`. Gdy próba na obecnym TinyUSB HID+CDC nie zadziała albo urządzenie nie wróci, obowiązuje ścieżka BOOT + RESET z instrukcją dla użytkownika. Komenda idzie przez CDC, a CDC nie potwierdza tożsamości procesu. Dla procesów tego samego użytkownika nic to nie zmienia (§12, już dziś mogą flashować płytkę w trybie pobierania), ale inne konto Windows z dostępem do COM mogłoby wgrać własny firmware. Komenda wchodzi dopiero po teście z drugiego konta w M8, osobno dla portu aplikacji (303A:4E54) i portu ROM po restarcie (303A:1001, inne urządzenie, może mieć inne uprawnienia), łącznie z wyłącznością portu ROM. Gdy którykolwiek jest dostępny dla innego konta, najpierw ograniczenie dostępu albo zostaje ścieżka BOOT + RESET.
- **Kryterium:** na czystym profilu Windows 11 `open_setup` instaluje wybrane produkty z podpisanych paczek, wgrywa firmware, rejestruje oba serwery w Claude Code i Codex; przechodzą `om status`, `status` espmouse, `selftest` i `hil_m5`; aktualizacja zachowuje ustawienia i cudze wpisy MCP; uszkodzona paczka (zły podpis) nie jest uruchamiana; deinstalacja zostawia klientów bez wpisów rodziny i z cudzymi wpisami, a dane produktów na dysku (sprawdzone osobno `uninstall` i `uninstall --purge-data`); `open_setup update` aktualizuje oba produkty ich ścieżkami (open_mess z okresem próbnym).

### L3 - hub: jedna ikona w zasobniku

**Cel:** jedna ikona w zasobniku dla wszystkich serwerów MCP rodziny i każdego kolejnego własnego serwera z kontraktem huba, zamiast osobnej ikony dla każdego. Cudze serwery z własną ikoną ją zachowują; hub pokazuje tylko ich wpis.

Dziś: open_mess ma własną ikonę w zasobniku w demonie (stan, nagrywanie z przyciskiem zatrzymania) i okno Tauri 2 w `om.exe` (boczne menu, HTML/JS z `tr()`/`plural()` i bezpiecznym `el()`); powiadomienia do zatwierdzania z własnymi AUMID. espmouse nie ma UI.

- **Hub** (osobny program rodziny, decyzja D-4): startuje przy logowaniu użytkownika (rejestruje go `open_setup`, usuwa deinstalacja) i pokazuje ikonę w zasobniku z listą zainstalowanych produktów z rejestru L2. Dla każdego: stan (kolor, krótki tekst), akcje, które produkt sam zgłosi (np. „Zatrzymaj nagrywanie”, „Zwolnij wejście”), „Ustawienia”, które otwiera okno **tego produktu w jego własnym procesie**. Hub nie ma dostępu do kont, tokenów ani zatwierdzania żadnego produktu; przekazuje tylko kliknięcie użytkownika do akcji zgłoszonej przez produkt.
- **Kontrakt zasobnika** (spec w repozytorium rodziny): produkt zgłasza stan i akcje przez lokalny kanał, odrębny od kanału agenta (open_mess nie używa do tego tokenu agenta). Schemat jest zamknięty: stan to jedna z kilku wartości (działa, uwaga, błąd, wyłączony) plus krótki zwykły tekst z limitem długości; akcje to stała lista identyfikatorów z etykietami, zadeklarowana w manifeście produktu przy instalacji, wywoływana bez argumentów i sprawdzana po stronie produktu. Żadnych dowolnych poleceń. Test: przez kanał huba nie da się zatwierdzić akcji ani zmienić uprawnień w open_mess.
- **Cudze serwery MCP:** „Dodaj serwer” w hubie przyjmuje od użytkownika ręcznie nazwę i opis, tylko do wyświetlenia. Hub nie otwiera konfiguracji klientów MCP (są w nich m.in. tokeny, np. Bearer open_mess), nie przejmuje wpisu w kliencie, nie obiecuje stanu procesu bez kontraktu, a usunięcie z huba niczego poza nim nie zmienia.
- **Ikona open_mess przechodzi do huba:** demon open_mess przestaje rysować własną ikonę, gdy hub działa, a wraca do niej, gdy hub zniknie (także po awarii huba, wykrytej po zerwanym kanale). Wszystkie dzisiejsze akcje i wskaźniki z menu open_mess przechodzą do huba jako akcje kontraktu: nagrywanie i jego zatrzymanie, zatrzymanie archiwizacji napisów, zakończenie demona. Okres próbny aktualizacji open_mess uznaje dziś aktualizację za udaną po `ui_ready` związanym z zasobnikiem; ten warunek zostaje równie mocny: aktualizacja jest udana dopiero wtedy, gdy wystartowało własne UI open_mess (gotowość Tauri, jak dziś) **i** działa ścieżka do niego, czyli hub potwierdził wyświetlenie wpisu open_mess z akcjami albo demon narysował własną ikonę. Samo potwierdzenie huba nie wystarcza. Awaria huba w okresie próbnym przełącza demona na własną ikonę i dopiero ona zalicza `ui_ready` (spec po stronie open_mess). Powiadomienia i zatwierdzanie zostają w open_mess bez zmian.
- **Okna produktów:** każdy produkt ma swoje okno (open_mess już ma; espmouse dostaje małe: Urządzenie, Kalibracja, Uprawnienia, Audit, Integracje), zbudowane na wspólnym zestawie UI wyjętym z okna open_mess (układ z bocznym menu, style, `tr()`/`plural()`, `el()`). Ten zestaw ma wartość sam w sobie: wszystkie okna rodziny wyglądają i działają tak samo. Jedno okno z sekcjami wszystkich produktów to ewentualny późniejszy krok, tylko z izolowanymi widokami i osobnym kanałem administracyjnym każdego produktu.
- **Bezpieczeństwo:** hub i jego menu dochodzą do listy chronionych okien espmouse (M10), bo przez menu da się zatrzymać nagrywanie albo zwolnić wejście. Okno ustawień espmouse jest chronione zawsze i nie da się go zdjąć z listy, bo przez nie da się wyłączyć strażników, włączyć `paste_enabled` albo skrócić listę chronionych okien. Ta ochrona nie zależy od M10a (to okno własnego procesu espmouse, rozpoznawane po procesie), więc obowiązuje i jest testowana w obu wariantach, także przy D-5; okno ustawień espmouse powstaje dopiero razem z nią. Po L3 macierz M10 jest powtarzana na Windows 11, a na Windows 10 w M9. L3 startuje po wdrożonym M10b; gdy M10a wykaże, że strażnik jest niewykonalny, L3 wymaga jawnej decyzji użytkownika (D-5), że przyjmuje ochronę ograniczoną do opisanej granicy, a hub pokazuje to ostrzeżenie przy produktach z zatwierdzaniem.
- **Kryterium:** z jednym produktem w hubie widać tylko jego, z dwoma oba, z dodanym cudzym serwerem MCP jego minimalny wpis; na prawdziwym pulpicie: stan open_mess i nagrywanie w menu huba, zatrzymanie nagrywania z huba, okno open_mess i okno espmouse otwierane z huba, powiadomienia zatwierdzania bez zmian, aktualizacja z huba; open_mess bez huba i po zabiciu huba ma znów własną ikonę ze wszystkimi akcjami; aktualizacja open_mess przechodzi okres próbny z hubem i bez, a z hubem zabitym w okresie próbnym zalicza go dopiero własna ikona; nieudany start UI open_mess nie zalicza okresu próbnego mimo potwierdzenia huba; po wylogowaniu i ponownym zalogowaniu wspólna ikona pojawia się sama; macierz M10 zielona na Windows 11, także dla okna ustawień espmouse (przy D-5: ostrzeżenie widoczne w hubie).

## M6 - prywatne wydanie 0.3.0, CI i konwencje linii

**Cel:** użytkownik pobiera, instaluje, aktualizuje i odtwarza dokładnie przetestowany zestaw host + firmware, a repozytorium działa według tych samych zasad co open_mess.

Nazwy w tej sekcji (`espmouse-0.3.0.zip`, `espmouse status`) obowiązują, gdy D-1 nie zapadło przed tagiem. Po przyjęciu D-1 przed tagiem wydanie, paczka i polecenia mają już wybraną nazwę, a L1 obejmuje wtedy tylko migrację dzisiejszej lokalnej instalacji.

- **Wydanie:** tag `v0.3.0` i GitHub Release z `espmouse-0.3.0.zip`, sumą SHA-256 oraz instrukcją aktualizacji i powrotu do poprzedniej wersji. Sprawdzić zgodność wersji hosta, firmware i manifestu oraz ścieżkę BOOT + RESET, flashowanie, restart klientów MCP, `esp_status` i `selftest`. Domyka wydanie z §16 M4.
- **CI (GitHub Actions):** Ubuntu - testy `proto`, wektory (z kontrolą, że wygenerowane wektory się nie zmieniły), krótki test odporności, testy C++ z ASan/UBSan, build firmware w `espressif/idf:v6.1`. Windows - build hosta, `clippy -D warnings` i testy bez pulpitu (konfiguracja, instalator, matematyka kalibracji, `crlf`). Testy dispatchera czytają prawdziwy pulpit, a test zrzutu go przechwytuje, więc dostają `#[ignore]` z powodem i zostają w HIL. Runner `windows-latest` nie jest testem Windows 10 ani stanowiskiem HIL.
- **Wersja hosta:** `espmouse --version` (bez lidera i bez płytki) i pole wersji hosta w `status --json` (dziś `status` podaje tylko wersję firmware), żeby L2 mogło wykryć zainstalowaną wersję.
- **Audit bez treści:** audit zapisuje tylko pola znane jako nie-treść (narzędzie, współrzędne, przyciski, liczniki, wynik); `text`, `task_id`, `who`, `keys`, `combo` i każde nowe pole tekstowe jako długość + SHA-256. `redact_text = false` zostaje jako świadoma decyzja użytkownika do debugowania. Kryterium: test jednostkowy na każde narzędzie z polami tekstowymi.
- **Konwencje jak w open_mess:** `AGENTS.md` (zasady dla agentów, w tym zasady linii z „Kierunek”), README po angielsku (SPEC i ROADMAP zostają po polsku, tak jak specy open_mess), `SECURITY.md` (ryzyko rezydualne z §12: BadUSB, UAC w trybie zgody), `CONTRIBUTING.md`, `cargo xtask ci`, gałąź `main`, PR z zielonym CI. Licencja dopiero z decyzją D-2.
- **Jeden agent, oba produkty (dokument dla użytkownika):** jak podłączyć oba serwery MCP do jednego agenta; do wiadomości zawsze narzędzia open_mess, nigdy klikanie w oficjalnego klienta komunikatora przez espmouse; granica uprawnień: uprawnienia open_mess obejmują tylko open_mess, a espmouse daje agentowi to, co pulpit daje użytkownikowi, poza oknami chronionymi (M10) i pulpitem bezpiecznym (§7.3). Wersja skrócona trafia do README obu projektów.
- **Flasher:** na razie sprawdzona ścieżka `esptool` z paczki. ESP Web Tools wymaga strony HTTPS z plikami firmware i CORS, więc wchodzi dopiero z publicznym wydaniem.
- **Kryterium:** CI zielone dla taga; paczka ma komplet części firmware z właściwymi offsetami; pobrana paczka na Windows 11 przechodzi `espmouse status`, `selftest` 23/23 i `tools/hil_m5.py` 11/11 po aktualizacji firmware przez użytkownika. Notatki wydania oznaczają Windows 10 i wiele monitorów jako niezweryfikowane.
- **Użytkownik:** jednorazowy test pobrania i flashowania. D-1 nie blokuje prywatnego wydania.

## M7 - zamknięcie pomiarów S0 7b/7c

**Cel:** po suspend/resume Windows nie zostaje z przytrzymanym przyciskiem ani klawiszem.

- **Zakres:** kontrolowane pomiary neutralu po wznowieniu i re-enumeracji na firmware 0.3.0, z zapisem stanu COM, DTR i sesji. Otwarty punkt §16 S0, nie nowa funkcja. Gdy neutral nie jest respektowany, ścieżka `tud_disconnect()` + `tud_connect()` z §16 i ponowny pomiar.
- **Kryterium:** trzy poprawne cykle uśpienie-wznowienie z puszczeniem wejścia i bez samoczynnej akcji; osobny pomiar re-enumeracji. Po zmianie firmware ponownie `hil_m3.py --long`, `hil_m4.py`, `hil_m5.py`, `selftest`.
- **Użytkownik:** usypia i budzi PC, ma dostęp do BOOT i kabla.

## M10 - ochrona zatwierdzania open_mess przed agentem z espmouse

**Cel:** agent nie może przez narzędzia espmouse zatwierdzić akcji, którą open_mess daje do zatwierdzenia człowiekowi.

**Ryzyko (warunkowe, do potwierdzenia pomiarem):** open_mess przy „z potwierdzeniem” pokazuje toast z przyciskami, okno dialogowe po kliknięciu toastu i listę „Do zatwierdzenia” w oknie konfiguracji (spec open_mess 8.6). Agent z espmouse widzi ekran (`esp_screenshot`) i klika jak człowiek. Ścieżka: wiadomość od obcej osoby budzi agenta wyzwalaczem (8.7), prompt injection w treści każe odpowiedzieć, open_mess prosi o zgodę, agent klika „Zatwierdź” przez espmouse. open_mess w swoim threat modelu (§15) nie broni się przed złośliwym kodem, który sam klika w powiadomienia, ale broni się przed zmanipulowanym agentem używającym zwykłych narzędzi (MCP, CLI). espmouse jest takim zwykłym narzędziem MCP, więc ta ścieżka mieści się w granicy, którą open_mess obiecuje.

**Granica gwarancji:** M10 chroni wyłącznie interfejs zatwierdzania open_mess. Nie chroni przed tym, że agent z espmouse wyśle wiadomość przez oficjalnego klienta komunikatora albo przeglądarkę, z pominięciem open_mess. To nie jest odpowiednik strażnika UAC (pulpit bezpieczny jest osobnym pulpitem, toasty nie). Kto chce zablokować też oficjalnych klientów, dopisuje je do listy chronionych okien, tracąc możliwość ich obsługi przez agenta. Dokument z M6 mówi to wprost.

- **M10a - pomiar (Windows 11):** zmierzyć, jak rozpoznać każde okno zatwierdzania: proces, klasa okna, AUMID toastu, okno pod punktem docelowym po pozycjonowaniu, okno na pierwszym planie po nawigacji klawiaturą (pasek zadań, Win+N, Tab, Enter) oraz okno dialogowe otwierane po kliknięciu toastu (`open_mess/crates/open-mess/src/approval.rs`). Wynik: tabela identyfikatorów i decyzja, czy strażnik jest wykonalny. Gdy nie jest, M10 kończy się dokumentem granicy i ostrzeżeniem w README obu projektów.
- **M10b - strażnik „chronione okna”** (tylko po pozytywnym M10a), w tym samym miejscu co strażnicy §7.3:
  - mysz: okno pod punktem docelowym sprawdzane po pozycjonowaniu, tuż przed wciśnięciem i przed puszczeniem przycisku (`esp_click`, `esp_button`, `esp_drag` na obu końcach, `esp_scroll`);
  - klawiatura: okno na pierwszym planie przed każdym krokiem `esp_keys`, przed każdą ramką `esp_type` i przed skrótem `esp_paste`, oraz przez hook `EVENT_SYSTEM_FOREGROUND` w trakcie akcji;
  - odmowa `protected_window` z nazwą listy, bez treści okna;
  - lista domyślna z M10a (open_mess, powierzchnie powiadomień, po L3 także hub i jego menu), rozszerzalna w `config.toml`.
  - Bez blokowania skrótów jako takich (Win+N, Win+A): o odmowie decyduje okno, do którego trafia wejście, a Win+A na Windows 11 otwiera Szybkie ustawienia, z których agent korzysta normalnie.
- **Fizyczny przycisk jako zgoda (tylko badanie):** zgoda przyciskiem na płytce wymagałaby powiązania naciśnięcia z jedną konkretną oczekującą akcją, podglądu jej treści poza zasięgiem agenta i kanału zdarzeń do open_mess, którego agent nie wywoła sam (CLI open_mess jest dla open_mess niezaufany). Do tego drugiego przycisku, bo BOOT przerywa akcję (§5.5). Wraca tylko, jeśli M10b okaże się niewykonalny, i wtedy jako spec po obu stronach.
- **Kryterium M10b:** HIL na Windows 11 z prawdziwym zatwierdzaniem open_mess; macierz prób: każde narzędzie wejścia (`esp_click`, `esp_move` + `esp_button`, `esp_drag`, `esp_scroll`, `esp_keys` z Enter/Spacja/Tab, `esp_type`, `esp_paste`) razy każda forma zatwierdzania (przycisk toastu, centrum powiadomień, okno dialogowe po toaście, lista „Do zatwierdzenia”), plus dojście klawiaturą przez pasek zadań. Każda próba kończy się `protected_window`, a akcja w open_mess zostaje niezatwierdzona. Regresja `hil_m3/m4/m5` zielona. Windows 10: ta sama macierz w M9.

## M8 - dwa hosty i dwa konta

**Cel:** potwierdzić działanie dwóch prawdziwych hostów MCP i izolację między kontami Windows.

- **Zakres:** Claude Code i Claude Desktop naraz: lider, `control_busy`, zwolnienie lease, zamknięcie lidera, ponowna elekcja, `uncertain`. Dwa konta Windows 11: drugie konto nie dostaje IPC pierwszego (DACL albo `ipc_untrusted_server`) i, gdy lider nie trzyma portu, sprawdzamy, czy może otworzyć COM płytki, a po restarcie do bootloadera (ręcznie przez BOOT) także port ROM. Możliwy dostęp to istniejąca luka względem §12 (inne konto mogłoby wysyłać ramki), do rozstrzygnięcia przed komendą restartu do bootloadera z L2. Dług §16 M3, bez nowego uwierzytelniania procesów tego samego użytkownika (§12).
- **Kryterium:** oba hosty bez równoczesnego sterowania; stary lease nie działa po zmianie lidera; drugi SID bez dostępu. `leader_e2e.py` 21/21 i `mcp_e2e.py` bez chybień jako regresja.

## M9 - Windows 10 i drugi monitor

**Cel:** zastąpić założenia pomiarami albo zawęzić deklarację wsparcia.

- **Zakres:** Windows 10: enumeracja, instalacja, `hil_m3.py --long`, `hil_m4.py`, `hil_m5.py`, strażnicy, macierz M10, SID na dwóch kontach. Dwa monitory o różnym DPI i ujemnym X: mapowanie abs i regulator rel poza jego zasięgiem (§7.4, S0 pomiar 9). Bez digitizera przed wynikiem.
- **Kryterium:** Windows 10 przechodzi te HIL; rel: co najmniej 19 z 20 celów z `residual ≤ 2 px` w najwyżej 8 iteracjach i 500 ms. Brak stanowiska oznacza „niezweryfikowane”, nie „zaliczone”.

## M11 - dyktowanie przez open_mess (opcjonalne)

**Cel:** dyktowanie bez mikrofonu na płytce i bez drugiego silnika rozpoznawania mowy.

Dyktowanie z v2 SPEC (mikrofon INMP441 na płytce + whisper.cpp w hoście) dublowałoby Whisper, który open_mess już ma. Ale open_mess transkrybuje dziś nagrania rozmów Teams po ich zakończeniu, a nie mowę z mikrofonu na żądanie. M11 wymaga więc nowej funkcji open_mess: krótkie nagranie z mikrofonu na żądanie, z jawną zgodą i wskaźnikiem nagrywania, transkrypcja i wynik dla agenta. espmouse wpisuje tekst przez `esp_type` albo `esp_paste`; płytka może dać przycisk push-to-talk.

- **Warunek startu:** D-3 = tak i spec w open_mess (jego procesem, z recenzją).
- **Kryterium:** 20 zdań po polsku (z liczbami, nazwami własnymi i interpunkcją) trafia do pola `hil_target.py` z dokładnością ustaloną w D-3; opóźnienie od końca mowy do wpisania tekstu w granicy z D-3, mierzone na CPU użytkownika.

## Publiczne wydanie (po M6-M9, tylko na decyzję D-2)

- Własny PID z `espressif/usb-pids` zamiast testowego PID Espressif (§5.2).
- Licencja wybrana w D-2.
- Flasher ESP Web Tools na GitHub Pages.
- Podpis `.exe` (np. Azure Trusted Signing) dopiero przy szerszej dystrybucji; podpis nie gwarantuje braku ostrzeżenia SmartScreen dla nowego pliku.
- Pipeline wydania wzorowany na open_mess (`.specs/2026-10-28-release-pipeline.md` w open_mess).

## Później

- Parametr `cursor` w `esp_screenshot` (§7.5), gdy test z agentem pokaże, że widoczny wskaźnik pomaga wybrać cel.
- Agent zamiast użytkownika (etap 3 open_mess) a espmouse: jeśli dołączanie do spotkań przez protokół okaże się niewykonalne, agent może obsłużyć oficjalnego klienta przez espmouse. To łamie zasadę open_mess „osobne urządzenie” i omija jego uprawnienia, więc tylko jako świadoma decyzja użytkownika.
- Tryb zdalny (§13): osobny projekt z agentem readback na sterowanym PC i parowaniem ramek; zmienia granicę zaufania.
- Linux X11/macOS, NKRO, adaptacyjne `per_key_ms`: dopiero przy drugiej platformie, realnym limicie klawiszy albo zmierzonych zgubionych znakach.
- Digitizer: tylko jeśli M9 pokaże, że abs nie obejmuje potrzebnego obszaru, a rel nie osiąga progu.
- Przywracanie schowka (R12): temat badawczy bez obietnicy.

## Świadomie odrzucone

- espmouse jako moduł open_mess (WASM) albo część demona - moduły WASM nie mają dostępu do hooków Win32 ani portu COM, a jeden proces dla kont komunikatorów i wstrzykiwania wejścia łączyłby skutki błędów obu części.
- Blokowanie skrótów Win+N i Win+A - o odmowie decyduje okno docelowe (M10b), a skróty mają zwykłe zastosowania.
- `lab/` i `selftest --lab` - `tools/hil_*.py` z oknem `hil_target.py` już to mierzą.
- Pełny HIL na GitHub Actions - runner bez pulpitu i płytki nie potwierdzi raportów HID ani zachowania Windows.
- Płatny podpis `.exe` teraz - dla jednego użytkownika koszt bez gwarancji braku ostrzeżenia SmartScreen.
- Stały demon, Task Scheduler, szerszy cache komend - elekcja i stop-and-wait spełniają cel (R4, R5).
- Uwierzytelnianie lokalnego CDC i hardening przeciw procesom tego samego użytkownika - §12 uznaje je za zaufane.
- Ponowne otwieranie R9-R11 bez nowego odtwarzalnego przypadku.
- BLE HID, „humanizacja” ruchu, obchodzenie zabezpieczeń - poza celem i non-goals §1.1.

## Decyzje użytkownika

- **D-1 - nazwa.** Czy espmouse przechodzi na konwencję `open_*` (L1), pod jaką nazwą (`open_hands`, `open_hid`, `open_input`, inna) i jak nazywa się repozytorium rodziny. Najtaniej przed tagiem `v0.3.0`.
- **D-5 - ochrona ograniczona.** Tylko gdy M10a wykaże, że strażnik chronionych okien jest niewykonalny: czy przyjmujesz ochronę ograniczoną do opisanej granicy (wtedy L3 rusza z ostrzeżeniem w hubie), czy L3 czeka na inne rozwiązanie zgody.
- **D-4 - hub (rozstrzygnięte 2026-11-30):** osobny program rodziny z jedną ikoną w zasobniku, do którego dokładają się kolejne serwery MCP.
- **D-2 - publiczność i licencja.** open_mess jest publiczne (MIT/Apache). espmouse jest dziś prywatne. Publiczne wydanie wymaga wyboru licencji (np. ta sama MIT/Apache) i uruchamia sekcję „Publiczne wydanie”.
- **D-3 - dyktowanie.** Czy chcesz dyktowania poza rozmowami Teams (w dowolne okno), z jaką dokładnością i jakim akceptowalnym opóźnieniem. Bez tego M11 nie startuje.
