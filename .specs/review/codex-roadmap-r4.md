- **P1 | [ROADMAP.md:62](/C:/Projekty/espmouse/ROADMAP.md:62)** - Migracja zakłada, że obecny `install` zatrzymuje lidera, ale kod podmienia binarkę przy nadal działającym liderze. Stary proces może dalej zapisywać audit w starym folderze, a nowy uruchomić drugiego lidera na nowej blokadzie; dodać wymuszone zatrzymanie wszystkich starych procesów MCP, potwierdzenie zwolnienia COM i blokady oraz test migracji po przerwaniu i ponownym starcie.

- **P1 | [ROADMAP.md:62-73](/C:/Projekty/espmouse/ROADMAP.md:62)** - „Ten sam warunek własności co dziś” nie rozpozna starego wpisu po zmianie ścieżki `espmouse.exe` na `oh.exe`. Ponadto obecny instalator nadpisuje obcy wpis o nazwie `espmouse` w JSON i Claude Code, więc opis zasad konfliktu jest nieprawdziwy; zdefiniować rozpoznawanie wyłącznie znanej starej ścieżki i odmowę nadpisania każdego innego wpisu, z testami dla wszystkich klientów.

- **P1 | [ROADMAP.md:72-77](/C:/Projekty/espmouse/ROADMAP.md:72)** - Nowe `om install --from` może stać się ścieżką aktualizacji omijającą zgodę powiązaną z manifestem, wyciszenie demona i okres próbny open_mess. Weryfikacja paczki przez `open_setup` nie chroni bezpośredniego wywołania CLI; rozdzielić pierwszą instalację od aktualizacji i skierować tę drugą przez istniejący mechanizm zgody, ponownej weryfikacji oraz wycofania.

- **P1 | [ROADMAP.md:78](/C:/Projekty/espmouse/ROADMAP.md:78)** - Sam identyfikator ROM `303A:1001` nie wskazuje, która z podłączonych płytek ESP32-S3 była wcześniej urządzeniem `303A:4E54`; automatyczny flasher może wgrać obraz do innej płytki. Przed flashowaniem powiązać urządzenie ROM z wybranym urządzeniem aplikacji, a przy niejednoznaczności wymagać wskazania przez użytkownika.

- **P2 | [ROADMAP.md:74-75](/C:/Projekty/espmouse/ROADMAP.md:74)** - Obecny weryfikator open_mess dopuszcza w manifeście tylko `om.exe` i moduły `.wasm`, więc nie przyjmie opisanych plików firmware ani `oh.exe`; zaplanować rozszerzenie schematu i listy dozwolonych plików dla każdego produktu oraz testy podpisu, kompletności, wersji i odmowy downgrade.

- **P2 | [ROADMAP.md:88](/C:/Projekty/espmouse/ROADMAP.md:88)** - Cudzy serwer bez kontraktu produktu nie ma kto dodać do rejestru L2 ani zarejestrować w klientach zgodnie z zasadą jednego właściciela wpisu. Określić osobne, jawne dodanie istniejącego serwera do huba bez przejmowania jego konfiguracji MCP i bez obietnicy wiarygodnego stanu procesu, jeśli nie udostępnia kontraktu.

- **P2 | [ROADMAP.md:87-92](/C:/Projekty/espmouse/ROADMAP.md:87)** - Kontrakt akcji huba nie ogranicza ich rodzaju ani danych, które produkt może przekazać, choć hub ma nie uzyskiwać uprawnień administracyjnych. Zdefiniować zamknięty schemat stanu i bezpiecznych akcji, bez dowolnych poleceń i argumentów, oraz sprawdzić, że kanał huba nie pozwala zatwierdzać działań ani zmieniać uprawnień open_mess.

- **P2 | [ROADMAP.md:89-92](/C:/Projekty/espmouse/ROADMAP.md:89)** - Przełączenie ikony pomija istniejące w menu open_mess zatrzymanie archiwizacji napisów i zakończenie demona. Jego okres próbny uznaje też aktualizację za udaną dopiero przy `ui_ready` związanym dziś z zasobnikiem; zachować wszystkie obecne akcje i wskaźniki, ustalić przejęcie ikony przy starcie i awarii huba oraz dostosować kontrolę gotowości aktualizacji.

- **P2 | [ROADMAP.md:32](/C:/Projekty/espmouse/ROADMAP.md:32)** - L3 wymaga zielonej macierzy M10 na Windows 10, lecz M9, który zapewnia to stanowisko i pomiar, jest dopiero po L3. Przenieść ten warunek do M9 albo przesunąć zamknięcie L3 za M9. Uzgodnić też „D-1 przed tagiem” z [M6, gdzie D-1 nie blokuje wydania](/C:/Projekty/espmouse/ROADMAP.md:105).

- **P3 | [ROADMAP.md:52-58](/C:/Projekty/espmouse/ROADMAP.md:52)** - Tabela nadal nie podaje dokładnych nazw `open_mess-update`, `leader.json` i `\\.\pipe\espmouse-<losowe 128 bit>`; dopisać je oraz zaznaczyć, że identyfikatory lidera powstają od nowa, a nie są kopiowane.

VERDICT: REJECT

