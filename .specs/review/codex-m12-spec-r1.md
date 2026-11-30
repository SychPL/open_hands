- **P1 | [SPEC.md:799](C:/Projekty/espmouse/SPEC.md:799)** - Przytrzymanie BOOT może zacząć się przed `OTA_END` i osiągnąć 2 s już w stanie oczekiwania; gest uzbrojenia może wtedy zatwierdzić obraz bez jednoznacznej decyzji o aktualizacji; wymagaj zwolnienia BOOT po poprawnym `OTA_END`, a następnie nowego, pełnego przytrzymania. Określ też, że BOOT podczas transferu przerywa OTA.

- **P1 | [SPEC.md:800](C:/Projekty/espmouse/SPEC.md:800)** - Nowy obraz może poprawnie odpowiedzieć na `HELLO`, choć ma niesprawne akcje lub obsługę kolejnego OTA; oznaczenie go jako `VALID` wyłącza automatyczne wycofanie i może pozostawić płytkę wymagającą ręcznego flashowania; określ kontrole przed zatwierdzeniem i przetestuj obraz z działającym `HELLO`, ale uszkodzoną istotną funkcją. [ESP-IDF opisuje `PENDING_VERIFY` jako okres na diagnostykę przed zatwierdzeniem](https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/api-reference/system/ota.html).

- **P2 | [SPEC.md:806](C:/Projekty/espmouse/SPEC.md:806)** - Klient pipe może zakończyć się między `cli_update_firmware` a `cli_update_wait`, gdy lider nadal trzyma port; aktualizacja pozostanie aktywna bez procesu, który ją rozpoczął, a późniejszy BOOT może zatwierdzić oczekujący obraz; przypisz OTA do połączenia CLI i anuluj ją przy jego utracie lub anulowaniu wywołania.

- **P2 | [SPEC.md:795](C:/Projekty/espmouse/SPEC.md:795)** - Transfer zatrzyma się po `OTA_BEGIN`, ale port i sesja pozostaną otwarte; watchdog z §5.5 działa tylko przy przytrzymanym wejściu lub trwającej akcji, więc urządzenie może odrzucać akcje jako `BUSY` bez końca; dodaj termin bezczynności transferu odnawiany wyłącznie po postępie `OTA_DATA`, z porzuceniem uchwytu OTA.

- **P2 | [SPEC.md:797](C:/Projekty/espmouse/SPEC.md:797)** - Odpowiedź `OK` na `OTA_END` zginie i host prześle tę samą ramkę ponownie; spec nie określa odpowiedzi po przejściu do 60 s oczekiwania, więc stop-and-wait może zgłosić porażkę mimo gotowego obrazu; zapamiętaj wynik `OTA_END` według sesji i `seq`, zwracaj go z `DUPLICATE` i dodaj test utraconej odpowiedzi.

- **P2 | [SPEC.md:799](C:/Projekty/espmouse/SPEC.md:799)** - `EVT_OTA 1` wychodzi przed sekwencją neutralną i restartem, więc host może zamknąć port lub wysłać nowe `HELLO` w tym oknie; reguła porzucenia przez DTR/`HELLO` koliduje wtedy z już ustawioną partycją startową; zdefiniuj nieodwracalny stan zatwierdzania po `esp_ota_set_boot_partition`, a host niech uzna ponowne połączenie dopiero po zmianie `boot_id` i sprawdzeniu wersji.

- **P2 | [SPEC.md:795](C:/Projekty/espmouse/SPEC.md:795)** - Pojedyncze kasowanie sektora w `esp_ota_write` albo walidacja w `esp_ota_end` potrwa dłużej niż 1 s; zapis sekwencyjny usuwa kasowanie całej partycji na początku, ale nie dowodzi dotrzymania TWDT przez `rx_task`; zmierz najdłuższe operacje na płytce i określ wykonanie OTA, które zachowuje strażników oraz limit TWDT. [Opis trybu sekwencyjnego w ESP-IDF](https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/api-reference/system/ota.html).

- **P3 | [SPEC.md:796](C:/Projekty/espmouse/SPEC.md:796)** - Powtórzony `OTA_DATA` ma ten sam offset i długość, lecz inne bajty; firmware zwróci `DUPLICATE` dla innej treści, a rozbieżność ujawni dopiero końcowy SHA-256; porównaj także skrót ostatniego kawałka i dodaj wektor testowy.

Testy płytkowe warto rozszerzyć o utratę odpowiedzi `OTA_END`, przerwanie klienta pipe i sprawdzenie, że paczka pierwszego flashowania zawiera `ota_data_initial.bin` pod adresem z `flasher_args.json`. Plików nie zmieniono.

VERDICT: REJECT
