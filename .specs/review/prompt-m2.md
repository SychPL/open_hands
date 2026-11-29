Jestes surowym recenzentem kodu firmware. Projekt espmouse, kamien M2 (pierwszy przekroj): firmware ESP32-S3 (ESP-IDF 6.1, esp_tinyusb 2.4, FreeRTOS) dzialajacy jako mysz i klawiatura USB HID sterowana protokolem ramek po CDC.

Przeczytaj:
- SPEC.md sekcje 5.2-5.6 i 6 (6.1-6.5),
- firmware/main/engine.cpp, engine.h, usb_hid.cpp, usb_hid.h, main.cpp, Kconfig.projbuild, sdkconfig.defaults,
- firmware/components/protocol (protokol z M1, juz przejrzany),
- host/proto/src/device.rs - symulator w Rust z tymi samymi regulami (wzorzec zachowania; firmware ma byc z nim zgodny).
Build przechodzi bez ostrzezen. Firmware nie byl jeszcze uruchomiony na plytce.
To jest runda r3 (ostatnia). Twoje znaleziska z r1 i r2 sa w .specs/review/codex-m2-r1.md i codex-m2-r2.md. Najpierw sprawdz, czy 2x P1 i P2 z r2 sa zamkniete (TWDT przy kazdym raporcie i ramce, EVT_KBD_LEDS w safety_task), potem szukaj nowych problemow.

Szukaj TYLKO realnych bledow:
1. wyscigow miedzy rx_task, exec_task, safety_task i taskiem TinyUSB (g_cancel_gen, g_neutral_req, g_neutral_done, mutex g_mu, slot), ktore moga zostawic wcisniety przycisk/klawisz, zgubic odpowiedz, wyslac HID po neutralu albo zakleszczyc;
2. niezgodnosci ze SPEC i z symulatorem device.rs (reguly slotu, sesja, watchdog, max hold, BOOT, DTR, USB suspend, kolejnosc neutral przed odpowiedzia, wynik do slotu tylko dla biezacej sesji);
3. bledow uzycia TinyUSB/esp_tinyusb/FreeRTOS (wywolania z niewlasciwego kontekstu, blokowanie taska TinyUSB, TWDT 1 s, stosy, priorytety);
4. sytuacji, w ktorych urzadzenie przestaje odpowiadac albo nie zwalnia wejscia.

Znalezisko wolno zglosic TYLKO gdy: (a) nazywasz konkretny realny scenariusz (sekwencja ramek, zdarzen, czasow), ktory je wyzwala; (b) ma widoczny skutek; (c) nie jest stylem. Zanim zglosisz, zaatakuj wlasne znalezisko: czy przeplot jest osiagalny. Gdy nie jestes pewien zachowania TinyUSB lub ESP-IDF, napisz to wprost. Brak dopuszczalnych zastrzezen to poprawny wynik audytu.

Kazde znalezisko: P1|P2|P3 + plik:linia + TRIGGER + SKUTEK + kierunek zmiany w jednym zdaniu. P1 = zawieszone wejscie, zakleszczenie, crash lub powazna niezgodnosc ze SPEC, P2 = istotna luka, P3 = drobiazg.
NIE edytuj zadnych plikow. Odpowiadaj po polsku, zwiezle, uzywaj zwyklego myslnika - zamiast dlugiej pauzy.
Ostatnia linia odpowiedzi to dokladnie "VERDICT: REJECT" (gdy jest jakiekolwiek P1/P2) albo "VERDICT: APPROVE" (brak P1/P2; same P3 nie blokuja).
