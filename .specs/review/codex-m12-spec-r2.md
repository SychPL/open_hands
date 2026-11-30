Większość poprawek r1 jest opisana w r2: termin transferu, duplikat `OTA_END`, anulowanie po utracie klienta i nieodwracalny stan po potwierdzeniu. Pozostały następujące luki. Plików nie zmieniono.

- **P1 | [SPEC.md:798](C:/Projekty/espmouse/SPEC.md:798), [803](C:/Projekty/espmouse/SPEC.md:803)** - Inne konto z dostępem do COM może przygotować obraz, gdy płytka jest rozbrojona, a użytkownik w ciągu 60 s przytrzyma BOOT, aby ją zwyczajnie uzbroić; ten sam gest zatwierdzi firmware bez świadomej zgody na aktualizację; wymagaj uzbrojenia przy `OTA_BEGIN` i osobnego gestu potwierdzenia OTA.

- **P2 | [SPEC.md:803](C:/Projekty/espmouse/SPEC.md:803), [engine.cpp:629](C:/Projekty/espmouse/firmware/main/engine.cpp:629)** - BOOT naciśnięty tuż przed `OTA_END` może jeszcze nie być rozpoznany przez 30 ms debounce w `safety_task`; implementacja oparta na obecnym stanie `pressed` uzna takie przytrzymanie za rozpoczęte po `OTA_END`; wymagaj sprawdzenia surowego stanu przycisku przy `OTA_END`, zaobserwowania zwolnienia przed nowym gestem i testu granicy debounce.

- **P2 | [SPEC.md:804](C:/Projekty/espmouse/SPEC.md:804), [813](C:/Projekty/espmouse/SPEC.md:813)** - Przy aktualizacji obrazem o tej samej wersji dodatkowy reset może wycofać nowy obraz, a stary nadal przejdzie kontrolę wersji i nowego `boot_id`; `OTA_COMMIT` zwróci wtedy `OK` jako no-op i host fałszywie ogłosi sukces; sprawdzaj tożsamość uruchomionej partycji lub skrót obrazu oraz stan `PENDING_VERIFY`, a brak obrazu do zatwierdzenia zgłaszaj jako błąd 6.

- **P2 | [SPEC.md:804](C:/Projekty/espmouse/SPEC.md:804), [819](C:/Projekty/espmouse/SPEC.md:819)** - Nowy obraz może przejść `HELLO`, `STATUS` i testy HID, lecz mieć zepsutą obsługę następnego OTA; po `OTA_COMMIT` pozostanie potrzebne ręczne flashowanie; dodaj do bramki wydania dwa kolejne cykle OTA na płytce. Pełnego kolejnego zapisu nie da się sprawdzić przed zatwierdzeniem, bo [ESP-IDF odrzuca `esp_ota_begin` w stanie `PENDING_VERIFY`](https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/api-reference/system/ota.html).

- **P2 | [SPEC.md:805](C:/Projekty/espmouse/SPEC.md:805), [819](C:/Projekty/espmouse/SPEC.md:819)** - Limit czasu obejmuje zapis i `esp_ota_end`, lecz nie wyznacza bramki dla `esp_ota_set_boot_partition` i `esp_ota_mark_app_valid_cancel_rollback`; pierwsza z tych operacji [ponownie weryfikuje obraz i zapisuje dane startowe](https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/api-reference/system/ota.html), więc może przekroczyć TWDT 1 s przed zaplanowanym restartem; zmierz i ogranicz także te operacje, zachowując działanie `safety_task`.

- **P2 | [SPEC.md:813](C:/Projekty/espmouse/SPEC.md:813)** - Gdy `EVT_OTA 1` zginie przy restarcie USB, lider według specu nie przejdzie do ponownego połączenia; nowy obraz pozostanie bez `OTA_COMMIT` mimo udanego startu; po utracie portu lub timeoutcie zdarzenia próbuj połączyć się ponownie i rozstrzygnij wynik z tożsamości obrazu oraz stanu rollbacku. Dodaj test utraconego zdarzenia.

- **P2 | [SPEC.md:804](C:/Projekty/espmouse/SPEC.md:804), [811](C:/Projekty/espmouse/SPEC.md:811)** - Po restarcie testy wymagają `MOVE_REL` i `TAP`, podczas gdy `firmware_updating` blokuje narzędzia wejścia; obejście blokady może też wysłać F24 do aktywnego okna użytkownika; określ wyłączną ścieżkę diagnostyczną właściciela OTA przez lidera i strażników oraz kieruj F24 do własnego okna testowego.

- **P3 | [SPEC.md:799](C:/Projekty/espmouse/SPEC.md:799)** - Dwa różne kawałki o tej samej długości mogą mieć ten sam CRC16; firmware zwróci `DUPLICATE` zamiast obiecanego `BAD_ARGS`, choć końcowy SHA-256 wykryje błędny obraz; porównuj zachowane bajty ostatniego kawałka albo doprecyzuj gwarancję i dodaj test kolizji.

VERDICT: REJECT
