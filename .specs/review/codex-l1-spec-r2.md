**P1 | SPEC.md:774-775** - Po przerwanej aktualizacji działa proces z `oh.exe.old`; krok 1 używa obecnego `copy_binary`, które próbuje usunąć `.old` przed zatrzymaniem procesów w kroku 2 i może zakończyć się błędem; zatrzymać procesy z nowego `bin` przed podmianą albo odłożyć usunięcie `.old`.

**P1 | SPEC.md:776-778** - Migracja zatrzymuje się po skopiowaniu audytu, a stary host działa dalej i rotuje log; ponowienie nadpisuje kopię w `legacy\` plikami, które nie zawierają już starszych wpisów; zachowywać kolejne migawki albo scalać audyt bez utraty wcześniej skopiowanych rekordów. Znalezisko r1 dotyczące audytu nie jest w pełni zamknięte.

**P1 | SPEC.md:788** - `oh install` kończy się `manual` przed znacznikiem, po czym użytkownik uruchamia `oh uninstall --purge-legacy`; purge usuwa jedyne pełne kopie konfiguracji, kalibracji i audytu; dopuścić purge dopiero po potwierdzonej migracji i weryfikacji kopii danych.

**P1 | SPEC.md:790; firmware/build.ps1:37** - `-Clean` usuwa `build\sdkconfig` przed planowaną kontrolą starych symboli, także gdy `ARMED_ON_POWERON` było wyłączone; następny build może przyjąć domyślne `y` i uzbroić płytkę po resecie; sprawdzać zapisane ustawienia przed czyszczeniem, również linię `# CONFIG_ESPMOUSE_ARMED_ON_POWERON is not set`.

**P2 | SPEC.md:775,786** - Działający lider `oh.exe` pod docelową ścieżką mieści się w wyjątku „poza właśnie skopiowanym `oh.exe`”; instalator go nie zatrzyma, nie dostanie starej blokady i nie dokończy migracji; wyłączać wyłącznie PID instalatora, a przy braku uprawnień do ustalenia ścieżki lub zatrzymania innego procesu zgłaszać błąd przed kopiowaniem danych. Ta część znaleziska r1 pozostaje otwarta.

**P2 | SPEC.md:775; ROADMAP.md:62** - Proces innego użytkownika trzyma COM, choć stara blokada bieżącego profilu jest wolna; spec dopuszcza znacznik sukcesu i podmianę wpisów przy niedostępnym urządzeniu, wbrew warunkowi ROADMAP; pozostawić migrację niedokończoną do czasu potwierdzenia wolnego portu albo jawnie zmienić kryterium L1.

**P2 | SPEC.md:777-780** - Cudzy wpis `espmouse` wskazuje starą binarkę z argumentami innymi niż `["mcp"]`, albo dodanie `open_hands` nie powiodło się u klienta bez własnego starego wpisu; krok 5 mimo to pozwala przemianować binarkę i zapisać znacznik, pozostawiając klienta bez działającego serwera; blokować ukończenie dla każdego aktywnego odwołania do starej ścieżki oraz błędu rejestracji.

**P2 | SPEC.md:796-797** - Test pełnej migracji zastępuje lidera 0.3.0 skryptem trzymającym plik i nie wymienia prób ponownego oraz późnego startu starej binarki; nie sprawdza wymaganych przez ROADMAP zachowań elekcji i audytu; użyć rzeczywistego lidera 0.3.0 oraz dodać oba scenariusze startu.

**P2 | SPEC.md:796** - Piaskownica sprawdza czasy modyfikacji prawdziwych konfiguracji dopiero po uruchomieniu testu; błędnie wybrany `claude` z `PATH` lub odziedziczona ścieżka konfiguracji może wcześniej dotknąć prawdziwego profilu; przed startem dziecka potwierdzić ścieżkę atrapy CLI i wszystkie rozpoznane ścieżki klientów, w tym MSIX, oraz odizolować zmienne katalogu domowego Claude.

**P3 | ROADMAP.md:103-105** - Pierwszy akapit M6 podaje `open_hands-0.3.1.zip`, lecz punkt „Wydanie” nadal dosłownie podaje `espmouse-0.3.1.zip`; może powstać paczka o starej nazwie; ujednolicić literalną nazwę.

Z r1 zamknięto kolejność znacznika oraz zwolnienie blokady przed usunięciem `leader.lock`. Kolejność wpisów klientów poprawiono, lecz warunek ukończenia migracji nadal ma lukę opisaną wyżej. Nie zmieniałem plików.

VERDICT: REJECT
