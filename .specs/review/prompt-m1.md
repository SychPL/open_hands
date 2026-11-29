Jestes surowym recenzentem kodu. Projekt espmouse, kamien M1 (SPEC.md sekcja 16): protokol ramek host-firmware w Rust i C++ plus symulator urzadzenia. Repo nie ma commitow, czytaj pliki bezposrednio.

Przeczytaj:
- SPEC.md sekcje 5.4, 5.5, 5.6, 6 (6.1-6.5), 11 i 16 (M1),
- host/proto/src/*.rs (crc, cobs, frame, cmd, device),
- host/proto/tests/vectors.rs i tests/robustness.rs,
- firmware/components/protocol/include/espmouse/protocol.h, src/protocol.cpp, test/test_protocol.cpp,
- testvectors/frames.json (wygenerowany z Rust).
To jest runda r3 (ostatnia). Twoje znaleziska z r1 i r2 sa w .specs/review/codex-m1-r1.md i codex-m1-r2.md. Najpierw sprawdz, czy 4x P2 z r2 sa zamkniete, potem szukaj nowych problemow.
Testy: cargo test w host/ przechodzi, clippy czysty; test C++ (MSVC + AddressSanitizer) 167 sprawdzen bez bledow; protocol.cpp kompiluje sie xtensa-esp32s3-elf-g++ z -Wall -Wextra -Werror. Mozesz uruchomic: cargo test (w katalogu host).

Szukaj TYLKO realnych bledow:
1. niezgodnosci kodu ze SPEC (uklad ramki, dlugosci, limity 5.6, statusy 6.2, reguly slotu, sesje, watchdog, max hold, BOOT, DTR, USB suspend, kolejnosc neutral przed odpowiedzia);
2. roznic miedzy Rust i C++, ktore wektory testowe przepuszczaja (brakujace przypadki w wektorach, ktore ukrylyby rozjazd);
3. bledow pamieci, przepelnien, UB w C++ (dekoder strumieniowy, COBS, build_frame, describe) i paniki w Rust na niezaufanym wejsciu;
4. bledow w symulatorze (device.rs), przez ktore host testowany na nim zachowa sie inaczej niz z prawdziwym firmware zgodnym ze SPEC.

Znalezisko wolno zglosic TYLKO gdy: (a) nazywasz konkretny realny scenariusz (wejscie, sekwencja ramek), ktory je wyzwala; (b) ma widoczny skutek (zly wynik, crash, rozjazd ze SPEC); (c) nie jest stylem. Zanim zglosisz, zaatakuj wlasne znalezisko: czy trigger jest osiagalny. Brak dopuszczalnych zastrzezen to poprawny wynik audytu.

Kazde znalezisko: P1|P2|P3 + plik:linia + TRIGGER + SKUTEK + kierunek zmiany w jednym zdaniu. P1 = powazny blad lub niezgodnosc ze SPEC, P2 = istotna luka, P3 = drobiazg.
NIE edytuj zadnych plikow. Odpowiadaj po polsku, zwiezle, uzywaj zwyklego myslnika - zamiast dlugiej pauzy.
Ostatnia linia odpowiedzi to dokladnie "VERDICT: REJECT" (gdy jest jakiekolwiek P1/P2) albo "VERDICT: APPROVE" (brak P1/P2; same P3 nie blokuja).
