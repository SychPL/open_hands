## Znaleziska

- **P2 - F2/R5, [§6.1-6.2](<C:/Projekty/espmouse/SPEC.md:245>):** TRIGGER: po akcji z `seq=s` mija 65 534 żądań `PING` w tej samej sesji i kolejna akcja ponownie dostaje `s`; SKUTEK: pojedynczy slot zwraca `DUPLICATE` albo `SEQ_REUSE` zamiast wykonać akcję; kierunek: odnowić sesję przed ponownym użyciem numeru lub rozszerzyć regułę deduplikacji.
- **P2 - F9/R7, [§7.3](<C:/Projekty/espmouse/SPEC.md:343>):** TRIGGER: właściciel kończy `esp_button(down)`, po czym inny klient wywołuje `esp_release_all`; SKUTEK: przycisk zostaje zwolniony, lecz ukończonego wywołania nie da się już oznaczyć jako `aborted`, więc właściciel może kontynuować drag bez wciśniętego przycisku; kierunek: jawnie unieważniać stan przytrzymania i przekazywać tę zmianę właścicielowi przy następnej akcji.
- **P2 - F11/R2, [§7.3 i §12](<C:/Projekty/espmouse/SPEC.md:332>):** TRIGGER: inny użytkownik Windows wcześniej zajmuje przewidywalną nazwę pipe'a; SKUTEK: `first_pipe_instance` nie pozwala uruchomić lidera, a sprawdzenie SID może odrzucić obcy serwer, lecz nie przywraca dostępności; kierunek: zapewnić nazwę kanału, której inny użytkownik nie może skutecznie zająć - [Microsoft opisuje ten skutek flagi](https://learn.microsoft.com/aspnet/core/fundamentals/servers/kestrel/security-considerations).
- **P2 - nowy, [§7.3 D12](<C:/Projekty/espmouse/SPEC.md:350>):** TRIGGER: użytkownik trzyma fizyczny `Ctrl` jeszcze przed rozpoczęciem `esp_type`, więc w trakcie akcji nie powstaje nowe zdarzenie Raw Input; SKUTEK: wpisywane litery mogą uruchamiać skróty zamiast tworzyć tekst; kierunek: sprawdzać stan fizycznych modyfikatorów przed rozpoczęciem wejścia i wstrzymywać akcję przy kolizji.

## Uwagi do implementacji

- W S0 określić próg akceptacji ruchu względnego na drugim monitorze oraz warunek zatrzymania prac, gdy zawiedzie także wariant B deskryptora.
- W S0 zmierzyć kolejność `tud_hid_report_complete_cb` i możliwość wysłania neutralnych raportów po wznowieniu USB; samo `tud_hid_ready()` nie potwierdza D4.
- W M1 przetestować przepełnienie `seq`, spóźnioną retransmisję i nowe `HELLO` podczas akcji, w tym kolejność anulowania, neutralu i przyjęcia następnej akcji.
- W M3 sprawdzić dwa równoczesne klienty pipe'a, utrzymanie instancji nasłuchującej oraz weryfikację SID z uchwytu klienta na Windows 10/11; zachowanie tej ostatniej ścieżki wymaga testu.
- Strażników fokusu i fizycznego wejścia warto uruchomić wraz z pierwszymi narzędziami wejścia w M3, a nie dopiero w M4.
- W M4 porównać rzeczywiście wpisany tekst PL/US z wynikiem `ToUnicodeEx`, także dla AltGr i Caps Lock; sprawdzić zmianę layoutu w trakcie długiego `esp_type`.

VERDICT: REJECT
