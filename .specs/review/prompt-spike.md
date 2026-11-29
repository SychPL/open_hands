Jestes surowym recenzentem kodu. Projekt espmouse, spike S0: minimalny firmware ESP32-S3 i skrypt pomiarowy dla Windows, ktore maja zmierzyc zalozenia specu przed wlasciwa implementacja.

Przeczytaj:
- SPEC.md sekcje 5.2 (deskryptor HID) i 16 (S0: lista pomiarow 1-9 i bramka),
- spike/firmware/main/main.c (ESP-IDF 6.1, esp_tinyusb 2.4.0, tinyusb 0.21; build przechodzi bez ostrzezen),
- spike/s0.py (Python 3.10, pyserial, ctypes),
- spike/build.ps1 i spike/README.md.

To jest runda r3 (ostatnia). Twoje znaleziska z r1 i r2 sa w .specs/review/codex-spike-r1.md i codex-spike-r2.md (numery linii odnosza sie do starszych wersji). Najpierw sprawdz, czy 4x P2 z r2 sa zamkniete, potem szukaj nowych problemow, takze w kodzie dodanym w poprawkach.

To jest kod jednorazowy do pomiarow, nie produkcyjny. Szukaj TYLKO:
1. bledow, przez ktore pomiar da falszywy wynik (falszywe ZALICZONE albo NIEZALICZONE), np. zle liczenie zdarzen z hookow, wyscigi czasowe miedzy raportem HID a odczytem GetCursorPos, zle warunki zaliczenia wzgledem SPEC 16;
2. bledow w deskryptorze HID wzgledem SPEC 5.2 i bledow uzycia TinyUSB/esp_tinyusb (watki, callbacki, tud_hid_ready, SET_REPORT LED, tud_disconnect/connect);
3. bledow ctypes/Win32 (argtypes/restype na 64 bit, hooki LL, SetWinEventHook, ShellExecuteW runas, DPI awareness), ktore moga wywrocic skrypt albo zawiesic wejscie uzytkownika;
4. sytuacji, w ktorych test moze zostawic wcisniety przycisk lub klawisz u uzytkownika albo kliknac cos szkodliwego.

Znalezisko wolno zglosic TYLKO gdy: (a) nazywasz konkretny realny scenariusz, ktory je wyzwala; (b) ma widoczny skutek (zly wynik pomiaru, crash, zawieszone wejscie); (c) dotyczy tego kodu, nie ogolnego stylu. Zanim zglosisz, zaatakuj wlasne znalezisko: czy trigger jest osiagalny. Gdy nie jestes pewien zachowania API, napisz to wprost. Brak dopuszczalnych zastrzezen to poprawny wynik audytu.

Kazde znalezisko: P1|P2|P3 + plik:linia + TRIGGER + SKUTEK + kierunek zmiany w jednym zdaniu. P1 = pomiar bezwartosciowy albo zawieszone wejscie/crash, P2 = istotna luka, P3 = drobiazg.
NIE edytuj zadnych plikow. NIE uruchamiaj firmware ani skryptu pomiarowego (mozesz uruchomic: python spike/s0.py selftest). Odpowiadaj po polsku, zwiezle, uzywaj zwyklego myslnika - zamiast dlugiej pauzy.
Ostatnia linia odpowiedzi to dokladnie "VERDICT: REJECT" (gdy jest jakiekolwiek P1/P2) albo "VERDICT: APPROVE" (brak P1/P2; same P3 nie blokuja).
