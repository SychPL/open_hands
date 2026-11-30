**P1 | [ROADMAP.md:7](/C:/Projekty/espmouse/ROADMAP.md:7)** - Obietnica „wszystko lokalnie” jest fałszywa dla danych przekazywanych agentowi: wiadomości open_mess trafiają do platformy oraz do agenta i jego dostawcy modelu, a zrzuty espmouse mogą trafić do modelu; opisać osobno lokalne przetwarzanie i miejsca, do których dane są wysyłane.

**P1 | [ROADMAP.md:11](/C:/Projekty/espmouse/ROADMAP.md:11)** - Zasada „logi bez treści” nie obowiązuje dziś w espmouse: [audit.rs](/C:/Projekty/espmouse/host/espmouse/src/audit.rs:50) zachowuje pozostałe argumenty, w tym swobodny `task_id`, a `redact_text=false` pozwala zapisać tekst; oznaczyć zasadę jako cel M6 i dodać kryterium redakcji wszystkich pól z treścią.

**P1 | [ROADMAP.md:44](/C:/Projekty/espmouse/ROADMAP.md:44)** - Scenariusz z wyzwalaczem i prompt injection jest realnym ryzykiem warunkowym, lecz strażnik toastu nie zapewni zgody „poza zasięgiem agenta”: espmouse może obsłużyć oficjalny interfejs komunikatora bez wywołania zatwierdzania open_mess. Nie jest to odpowiednik strażnika UAC na osobnym pulpicie; zawęzić cel M10 do ochrony interfejsu zatwierdzania open_mess albo zaprojektować niezależny kanał zgody i jasno opisać granicę gwarancji.

**P1 | [ROADMAP.md:48](/C:/Projekty/espmouse/ROADMAP.md:48)** - Identyfikacja toastu przez PID `om.exe` lub okno na pierwszym planie nie jest wykazana: [Microsoft opisuje toasty jako rysowane przez powłokę](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/channel-types), a [okno pierwszego planu](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow) nie musi być toastem. Sprawdzanie „pod kursorem” musi dotyczyć punktu docelowego po ruchu, tuż przed naciśnięciem. Najpierw zmierzyć identyfikatory okien i zachowanie na Windows 11 oraz 10, a dopiero potem przyjąć wykonalność strażnika i jego kryterium.

**P1 | [ROADMAP.md:51](/C:/Projekty/espmouse/ROADMAP.md:51)** - Trzy próby HIL nie obejmują innych dróg do decyzji: nawigacji klawiaturą przez pasek zadań, kliknięcia po osobnym `esp_move`/`esp_button`, dragu, wklejenia ani okna dialogowego otwieranego po kliknięciu toastu, które występuje w [approval.rs](/I:/Projekty/open_mess/crates/open-mess/src/approval.rs:456). Rozszerzyć matrycę prób na wszystkie narzędzia wejścia i formy zatwierdzania; samo blokowanie Win+N i Win+A nie zamyka nawigacji klawiaturą. [Win+A otwiera Quick Settings w Windows 11](https://support.microsoft.com/en-us/windows/experience/personalization/customize-the-taskbar-in-windows), więc blokada ma też koszt dla zwykłego użycia.

**P2 | [ROADMAP.md:49](/C:/Projekty/espmouse/ROADMAP.md:49)** - Fizyczny przycisk opisano jako niepodrabialną zgodę, choć plan nie określa, jak open_mess powiąże naciśnięcie z dokładną oczekującą akcją i zweryfikuje jego pochodzenie; przed uznaniem go za rozwiązanie opisać tę ścieżkę oraz podgląd zatwierdzanej treści.

**P2 | [ROADMAP.md:29](/C:/Projekty/espmouse/ROADMAP.md:29)** - M10 wyprzedza otwarty pomiar bezpieczeństwa M7, a jego kryterium ma być zamknięte przed testami Windows 10 w M9; potraktować M10 jako badanie na Windows 11, przesunąć M7 przed wdrożenie M10 i uzależnić deklarację ochrony Windows 10 od M9. Zdanie, że „dziś każdy” użytkownik obu produktów ma dziurę, zastąpić warunkowym ryzykiem do potwierdzenia testem.

**P2 | [ROADMAP.md:80](/C:/Projekty/espmouse/ROADMAP.md:80)** - Istniejąca transkrypcja open_mess dotyczy nagrań rozmów Teams po ich zakończeniu; nie ma wskazanego narzędzia do dyktowania z mikrofonu na żądanie. M11 wymaga nowej funkcji przechwytu, zgody na jej użycie i kryterium opóźnienia, a pojedyncze zdanie wpisane do pola mierzy za mało; zostawić M11 jako opcję po D-3 i osobnym specu open_mess.

**P2 | [ROADMAP.md:9](/C:/Projekty/espmouse/ROADMAP.md:9)** - Dwa osobne programy to trafny kierunek, ale M6 opisuje głównie wspólny wygląd repozytoriów, bez prostego punktu styku dla użytkownika; dodać instrukcję podłączenia obu MCP do jednego agenta, wyboru narzędzia do wiadomości oraz opis granic uprawnień przy sterowaniu GUI.

**P2 | [ROADMAP.md:116](/C:/Projekty/espmouse/ROADMAP.md:116)** - D-2 pyta o publiczność, ale M6 z góry wybiera licencje MIT/Apache dla espmouse; przed publikacją użytkownik powinien zatwierdzić także licencję. D-1 nie musi blokować prywatnego wydania, a D-3 warto doprecyzować o dyktowanie poza rozmową Teams i akceptowalne opóźnienie.

**P3 | [ROADMAP.md:9](/C:/Projekty/espmouse/ROADMAP.md:9)** - „No unsafe” w open_mess ma [jawne wyjątki dla wiązań Windows API](/I:/Projekty/open_mess/AGENTS.md:34); poprawić uzasadnienie rozdzielenia na różne odpowiedzialności i ograniczenie skutków zwykłych błędów, bez przedstawiania tej zasady jako bezwzględnego zakazu.

VERDICT: REJECT


