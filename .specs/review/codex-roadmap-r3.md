Znaleziska r2 są zamknięte w planie. Wspólny zestaw UI z L3 ma wartość sam w sobie, a osobna powłoka z D-4 jest sensownym kierunkiem po rozwiązaniu granicy uprawnień. M11 słusznie pozostaje opcjonalne.

- **P1 | [ROADMAP.md:67](/C:/Projekty/espmouse/ROADMAP.md:67)** - Plan zakłada wywołanie `install` każdego produktu, lecz open_mess nie ma takiego polecenia CLI; jego `scripts/install.ps1` pracuje na zbudowanym `om.exe` i modułach; określić instalację z pobranej paczki open_mess, jej wejście i kontrakt wycofania przed zaprojektowaniem `open_setup`.

- **P1 | [ROADMAP.md:66](/C:/Projekty/espmouse/ROADMAP.md:66)** - L2 ma pobierać i uruchamiać wydania espmouse, podczas gdy M6 przewiduje dla nich tylko sumę SHA-256, która nie potwierdza pochodzenia; wymagać podpisanego manifestu obejmującego host i firmware, przypiętego klucza produktu oraz weryfikacji przed uruchomieniem instalatora produktu i flashowaniem.

- **P1 | [ROADMAP.md:79](/C:/Projekty/espmouse/ROADMAP.md:79)** - Kontrakt nie rozdziela uprawnień paczek UI. Dziś zatwierdzanie, zmiana uprawnień i pokazanie tokenu są komendami Tauri dostępnymi wyłącznie oknu `om.exe`, a lokalne API służy także agentowi. Wspólna powłoka nie może nadać wszystkim sekcjom tych samych komend ani użyć tokenu agenta jako kanału administracyjnego; pozostawić te operacje w uprzywilejowanym oknie open_mess albo zaprojektować izolowane widoki i osobny kanał administracyjny. Sama lista okien chronionych przez M10 nie rozwiązuje dostępu między modułami UI.

- **P2 | [ROADMAP.md:56](/C:/Projekty/espmouse/ROADMAP.md:56)** - Migracja „starego folderu” pomija podział danych espmouse między `%APPDATA%` (konfiguracja) i `%LOCALAPPDATA%` (kalibracja, audit, blokada i stan lidera) oraz działające procesy i nadpisania zmiennymi `ESPMOUSE_*`; rozpisać migrację obu lokalizacji, zatrzymanie lidera, kopię, ponawianie i wycofanie oraz test zachowania danych i cudzych wpisów MCP.

- **P2 | [ROADMAP.md:52](/C:/Projekty/espmouse/ROADMAP.md:52)** - Uzasadnienie usunięcia `esp_*` zależy od sposobu prezentacji narzędzi przez klienta MCP, którego plan nie gwarantuje, a zmiana łamie istniejące wywołania i skrypty; zachować zgodne aliasy lub odłożyć zmianę do testu wszystkich wspieranych klientów z opisanym okresem migracji.

- **P2 | [ROADMAP.md:66](/C:/Projekty/espmouse/ROADMAP.md:66)** - Aktualizacja open_mess obejmuje więcej niż pobranie i podmianę pliku: zgodę zapisaną w SQLite, zatrzymanie pracy demona, moduły, kopie baz, zadanie pomocnika i okres próbny; wydzielić do biblioteki tylko sprawdzone wspólne mechanizmy, a przeniesienie sterowania aktualizacją uzależnić od testów zachowania tych gwarancji.

- **P2 | [ROADMAP.md:68](/C:/Projekty/espmouse/ROADMAP.md:68)** - Aktualizacja bez dotykania płytki jest tu założeniem, nie potwierdzoną ścieżką dla obecnego TinyUSB HID+CDC. Dokumentacja Espressif rozróżnia automatyczne wejście do download mode przez USB Serial/JTAG lub konsolę USB OTG od aplikacji używającej TinyUSB; po wejściu w ROM zmieni się też identyfikacja portu. Dodać próbę sprzętową, zwolnienie wejścia i portu COM przed restartem, wykrycie urządzenia ROM, weryfikację powrotu oraz obowiązkową ścieżkę BOOT + RESET przy awarii. [ESP-IDF](https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/api-guides/usb-serial-jtag-console.html), [Espressif USB OTG](https://docs.espressif.com/projects/esp-iot-solution/en/latest/usb/usb_overview/usb_otg.html).

- **P2 | [ROADMAP.md:67](/C:/Projekty/espmouse/ROADMAP.md:67)** - Instalator rodziny i instalator produktu mają oba rejestrować MCP, bez wskazania właściciela wpisu; wyznaczyć jeden punkt zapisu, zasady obsługi konfliktu oraz kryteria aktualizacji i deinstalacji obejmujące zachowanie ustawień, cudzych wpisów i działającego produktu po błędzie drugiego.

- **P2 | [ROADMAP.md:82](/C:/Projekty/espmouse/ROADMAP.md:82)** - Testy Tauri mock i liczba widocznych sekcji nie potwierdzają przeniesienia okna. L3 następuje po pomiarach M10 na Windows 11 i 10, choć zmienia proces i okna, które strażnik rozpoznaje; dodać rzeczywiste testy zasobnika, powiadomień, logowania, zgód i aktualizacji oraz ponowić macierz M10 na obu systemach po L3.

- **P3 | [ROADMAP.md:44](/C:/Projekty/espmouse/ROADMAP.md:44)** - Tabela nazw nie obejmuje istniejących zadań Harmonogramu `open_mess` i `open_mess-update`, AUMID powiadomień, `leader.lock` i nazwy pipe espmouse, stringów producenta i interfejsów USB ani gałęzi `main`; dopisać je z oznaczeniem, które identyfikatory są trwałe, które migrowane, a które nie dotyczą drugiego produktu.

VERDICT: REJECT
