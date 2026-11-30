Roadmapę ustawiłbym wokół jednego celu: agent ma niezawodnie sterować **tym konkretnym PC**, a użytkownik ma umieć odtworzyć instalację i bezpiecznie zaktualizować płytkę. M6 można wydać jako prywatne wydanie wstępne dla sprawdzonego zestawu Windows 11. Zaległe testy nie powinny blokować korzystania z niego, ale powinny blokować deklarację pełnej zgodności z Windows 10 i wieloma monitorami. Odniesienia poniżej dotyczą [SPEC.md](/C:/Projekty/espmouse/SPEC.md:590).

| Kamień | Wartość dla użytkownika | Koszt | Ryzyko | Udział użytkownika |
|---|---|---|---|---|
| M6 - wydanie 0.3.0 i CI | Wysoka: instalacja i aktualizacja z jednego, sprawdzalnego wydania | Średni | Rozbieżność paczki ze źródłem; ograniczenia CI | Jeden test pobrania, instalacji i flashowania |
| M7 - bezpieczeństwo po wznowieniu | Wysoka: potwierdzenie, że przytrzymane wejście zostaje zwolnione | Średni | Test wymaga uśpienia PC | Obsługa uśpienia, wybudzenia i płytki |
| M8 - dwa hosty i dwa konta | Średnia: potwierdzenie współdzielenia urządzenia i granicy SID | Średni | Zachowanie Claude Desktop może różnić się od testowego klienta MCP | Claude Desktop i drugie konto Windows |
| M9 - Windows 10 i drugi monitor | Warunkowa: wartość pojawi się przy użyciu tych konfiguracji | Średni lub wysoki | Bez sprzętu nie da się zamknąć kryteriów | Windows 10 i drugi monitor, najlepiej o innym DPI |

## M6 - prywatne wydanie 0.3.0 i CI

**Cel:** umożliwić użytkownikowi pobranie, instalację, aktualizację i odtworzenie dokładnie przetestowanego zestawu host + firmware.

- **Zakres:** utworzyć tag źródła i prywatny GitHub Release z paczką `espmouse-0.3.0.zip`, sumą SHA-256, krótką instrukcją aktualizacji i powrotu do poprzedniej wersji. Sprawdzić zgodność wersji hosta, firmware i manifestu oraz ścieżkę `BOOT` + `RESET`, flashowanie, restart klientów MCP, `esp_status` i `selftest`. To domyka wydanie z §13 M4 i §16 M4.
- **CI:** na Ubuntu uruchamiać testy `proto`, wektory, krótki test odporności, testy C++ z ASan/UBSan oraz build firmware w obrazie `espressif/idf:v6.1` zgodnym z przypiętym IDF. Na Windows uruchamiać build hosta, Clippy i **wybrane testy bez pulpitu**: m.in. konfigurację, instalator, czystą matematykę kalibracji i schowka. Obecne testy dispatchera czytają prawdziwy pulpit, a test zrzutu go przechwytuje, więc pełne `cargo test` nie jest wiarygodną bramką na runnerze bez interaktywnej sesji ([§11](/C:/Projekty/espmouse/SPEC.md:570), [dispatch_tests.rs](/C:/Projekty/espmouse/host/espmouse/src/dispatch_tests.rs:1), [shot.rs](/C:/Projekty/espmouse/host/espmouse/src/shot.rs:275)). Runner `windows-latest` jest maszyną CI, a nie testem Windows 10 ani stanowiskiem HIL. [GitHub opisuje dostępne runnery i rozliczanie prywatnych repozytoriów](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).
- **Dystrybucja:** `manifest.json` w ZIP nie tworzy jeszcze działającego przycisku ESP Web Tools. Na teraz wskazać sprawdzoną ścieżkę `esptool`; flasher przeglądarkowy wymaga strony HTTPS, dostępnych plików firmware i odpowiedniego CORS. Nie wystawiać plików z prywatnego projektu publicznie tylko po to, by uruchomić przycisk. [Wymagania ESP Web Tools](https://esphome.github.io/esp-web-tools/).
- **Kryterium:** wszystkie wskazane zadania CI zielone dla taga; paczka zawiera komplet części firmware i właściwe offsety; pobrana paczka przechodzi na Windows 11 `espmouse status`, `selftest` 23/23 oraz `tools/hil_m5.py` 11/11 po aktualizacji firmware przez użytkownika. W notatkach wydania Windows 10 i wiele monitorów mają status „niezweryfikowane”.
- **Zależności i ryzyka:** Release powinien wskazywać źródło, z którego zbudowano paczkę. Podpis `.exe` nie jest bramką dla jednego użytkownika i prywatnego repozytorium: nawet ważny podpis nie gwarantuje braku ostrzeżenia SmartScreen dla nowego pliku. Wrócić do kosztu podpisu przed szerszą dystrybucją. [Microsoft opisuje reputację SmartScreen](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation).
- **Użytkownik:** jednorazowo sprawdza pobranie ZIP, wejście płytki w tryb flashowania i działanie wydanej binarki. Decyzja o publicznym hostingu flashera lub płatnym podpisie nie jest teraz potrzebna.

## M7 - zamknięcie pomiarów S0 7b/7c

**Cel:** potwierdzić, że po suspend/resume Windows nie zostaje z przytrzymanym przyciskiem lub klawiszem.

- **Zakres:** powtórzyć kontrolowane pomiary neutralu po resume i re-enumeracji, odnotować stan COM, DTR i sesji, a wynik potwierdzić także na firmware produkcyjnym. To otwarty punkt [§16 S0](/C:/Projekty/espmouse/SPEC.md:659), nie nowa funkcja. Jeżeli neutral nie jest respektowany, wdrożyć ścieżkę `tud_disconnect()` + `tud_connect()` przewidzianą w §16 i ponownie ją zmierzyć.
- **Kryterium:** trzy poprawne cykle uśpienie-wznowienie z puszczeniem wejścia i bez samoczynnej kolejnej akcji; osobny pomiar re-enumeracji; zapis stanu portu i DTR po każdym cyklu. Po ewentualnej zmianie firmware ponownie przechodzą `hil_m3.py --long`, `hil_m4.py`, `hil_m5.py` i `selftest` na Windows 11. Jeśli ani neutral, ani zweryfikowana re-enumeracja nie działa, M7 pozostaje otwarty.
- **Zależności i ryzyka:** pomiar S0 był przerwany; samo zachowanie firmware spike nie wystarczy jako dowód dla 0.3.0. Test wymaga działającej sesji Windows i kontrolowanego miejsca, w którym przytrzymanie nie spowoduje niezamierzonej akcji.
- **Użytkownik:** usypia i budzi PC, obserwuje stan po powrocie oraz ma dostęp do fizycznego BOOT i kabla.

## M8 - rzeczywiste współdzielenie i granica kont

**Cel:** potwierdzić działanie dwóch prawdziwych hostów MCP oraz izolację między kontami Windows.

- **Zakres:** uruchomić Claude Code i Claude Desktop równocześnie; sprawdzić lidera, `control_busy`, zwolnienie lease, zamknięcie lidera, ponowną elekcję i `uncertain` dla akcji przerwanej. Na dwóch kontach Windows 11 sprawdzić odrzucenie połączenia o innym SID przez DACL albo `ipc_untrusted_server`. To dług [§16 M3](/C:/Projekty/espmouse/SPEC.md:696) i weryfikacja założenia z §12, bez rozbudowy uwierzytelniania procesów tego samego użytkownika.
- **Kryterium:** scenariusz obu hostów przechodzi bez równoczesnego sterowania urządzeniem; po zmianie lidera stary lease nie działa; drugi SID nie uzyskuje IPC pierwszego konta. `leader_e2e.py` 21/21 i `mcp_e2e.py` bez chybionych ruchów pozostają regresją na Windows 11.
- **Zależności i ryzyka:** wymaga Claude Desktop i drugiego konta; dopiero rzeczywisty problem restartowania serwera między wywołaniami uzasadniałby osobny proces lidera z tabeli ryzyk.
- **Użytkownik:** udostępnia obie sesje klientów i drugie konto do testu.

## M9 - deklarowana zgodność poza obecnym stanowiskiem

**Cel:** zastąpić założenia o Windows 10 i wielu monitorach wynikami pomiarów albo zawęzić deklarację wsparcia.

- **Zakres:** na Windows 10 sprawdzić enumerację, instalację, `hil_m3.py --long`, `hil_m4.py`, `hil_m5.py`, strażników i test SID na dwóch kontach (§11.4, §16 S0/M3/M4). Przy dwóch monitorach, różnych DPI i ujemnym X zmierzyć mapowanie abs oraz regulator rel poza jego zasięgiem (§7.4, §16 S0 pomiar 9). Nie implementować digitizera przed wynikiem pomiaru.
- **Kryterium:** Windows 10 przechodzi wymienione HIL bez błędów; dla rel co najmniej 19 z 20 celów osiąga `residual ≤ 2 px` w najwyżej 8 iteracjach i 500 ms, jak wymaga §16. Gdy rel nie spełni progu, decyzja o digitizerze wymaga osobnego projektu i testu. Brak dostępu do stanowiska oznacza „niezweryfikowane”, nie „zaliczone”.
- **Zależności i ryzyka:** obecny monitor 5120x1440 mieści się w abs, więc nie sprawdza tej ścieżki. M9 nie blokuje prywatnego używania obecnego zestawu, lecz blokuje bezwarunkową deklarację zgodności z tymi konfiguracjami.
- **Użytkownik:** zapewnia Windows 10, drugie konto na nim i drugi monitor albo decyduje o zawężeniu opisu wspieranych konfiguracji.

## Później: v2 i pomysły

- **`cursor` w `esp_screenshot` (§7.5):** mały, samodzielny dodatek dopiero gdy test z agentem pokaże, że widoczny wskaźnik poprawia wybór celu; dziś współrzędne zrzutu i receipt już podają pozycję.
- **Tryb zdalny (§13):** osobny projekt z agentem readback na sterowanym PC, kontrolą secure desktop i parowaniem ramek; to zmiana granicy zaufania, więc nie jest rozszerzeniem obecnego CDC.
- **Linux X11/macOS, NKRO, dyktowanie i adaptacyjne `per_key_ms` (§13):** podejmować wyłącznie po pojawieniu się odpowiednio drugiej platformy, realnego limitu jednoczesnych klawiszy, potrzeby głosu albo zmierzonych zgubionych znaków; obecne `type_per_key_ms` jest regulowane.
- **Digitizer (§13):** tylko jeśli M9 wykaże, że abs nie obejmuje potrzebnego obszaru, a rel nie osiąga progu.
- **Przywracanie schowka R12:** pozostawić jako temat badawczy, bez obietnicy v2; [R12](/C:/Projekty/espmouse/SPEC.md:646) wskazuje ryzyko przywrócenia danych zanim aplikacja odczyta wklejany tekst.

## Świadomie odrzucone

- `lab/` i `selftest --lab` - istniejące `tools/hil_*.py` z własnym oknem testowym już mierzą zdarzenia, tekst i strażników (§16 M4).
- Pełne HIL na GitHub Actions - runner bez interaktywnego pulpitu i ESP32-S3 nie potwierdzi fizycznych raportów HID ani zachowania Windows.
- Płatny podpis `.exe` teraz - dla jednego użytkownika koszt nie usuwa gwarantowanie ostrzeżenia SmartScreen.
- Publiczny flasher tylko dla prywatnego wydania - wymagałby dodatkowego hostingu i zmiany sposobu udostępniania firmware.
- Stały daemon, Task Scheduler i szerszy cache komend - obecna elekcja i stop-and-wait spełniają cel; wrócić do tematu tylko przy zmierzonym problemie (R4, R5).
- Uwierzytelnianie lokalnego CDC i dodatkowy hardening przeciw procesom tego samego użytkownika - §12 uznaje je za zaufane.
- Ponowne otwieranie R9-R11 bez nowego odtwarzalnego przypadku - ograniczenia są zapisane, a dalsza komplikacja nie daje dziś agentowi potwierdzenia efektu w aplikacji.
- BLE HID, „humanizacja” ruchu i obchodzenie zabezpieczeń - wykraczają poza cel i non-goals §1.1.

VERDICT: APPROVE
