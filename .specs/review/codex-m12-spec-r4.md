Poprawki r1-r3 są opisane w r4, a kolejność porównania digestu przed `esp_ota_mark_app_valid_cancel_rollback` jest zgodna z kodem. Układ partycji mieści się w 2 MB, a `flasher_args.json` zawiera `ota_data_initial.bin`. Pozostały następujące znaleziska z przeglądu statycznego:

- **P2 | [leader.rs](C:/Projekty/espmouse/host/open-hands/src/leader.rs:150), [dispatch.rs](C:/Projekty/espmouse/host/open-hands/src/dispatch.rs:1314)** - TRIGGER: klient pipe znika podczas `cli_update_wait`, a lider czeka na zakończenie tego wywołania przed `disconnect`; SKUTEK: czekający obraz może zostać zatwierdzony gestem mimo utraty połączenia, które rozpoczęło aktualizację; ZMIANA: anuluj OTA natychmiast po utracie właściciela i sprawdzaj anulowanie w pętli oczekiwania. Obecny test rozłącza klienta dopiero między wywołaniami.

- **P2 | [SPEC.md](C:/Projekty/espmouse/SPEC.md:805), [dispatch.rs](C:/Projekty/espmouse/host/open-hands/src/dispatch.rs:1355)** - TRIGGER: nowy obraz odpowiada `OK` na `STATUS`, lecz zwraca niepoprawne dane; SKUTEK: lider zatwierdza obraz, choć host nie potrafi odczytać stanu potrzebnego do obsługi akcji; ZMIANA: przed `OTA_COMMIT` dekoduj i sprawdź odpowiedź `STATUS` oraz dodaj test takiego obrazu.

- **P2 | [SPEC.md](C:/Projekty/espmouse/SPEC.md:818), [device.rs](C:/Projekty/espmouse/host/proto/src/device.rs:339)** - TRIGGER: test wywołuje `ota_gesture()` bez modelowania stanu BOOT i upływu czasu; SKUTEK: symulator zatwierdza obraz także w scenariuszach, które firmware ma odrzucić, a obecny test błędnego `OTA_COMMIT` sprawdza tylko `PENDING_VERIFY`, bez resetu i wycofania; ZMIANA: odwzoruj granice gestu i terminy w symulatorze oraz przetestuj reset po błędzie 7, szczególnie po pierwszym flashowaniu przez esptool. Mechanizm wycofania zależy od pozostawienia obrazu w `PENDING_VERIFY`. [Dokumentacja ESP-IDF 6.1](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32s3/api-reference/system/ota.html).

- **P3 | [SPEC.md](C:/Projekty/espmouse/SPEC.md:799), [ota.cpp](C:/Projekty/espmouse/firmware/main/ota.cpp:97)** - TRIGGER: `OTA_BEGIN` podaje rozmiar od 1 do 31 B; SKUTEK: spec obiecuje przyjęcie zakresu, który firmware odrzuca jako `BAD_ARGS`; ZMIANA: ustal w specu minimum 32 B albo dostosuj walidację firmware.

Nie uruchamiałem testów ani nie zmieniałem plików.

VERDICT: REJECT


