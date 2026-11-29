Jestes surowym recenzentem specyfikacji. Projekt espmouse: firmware ESP32-S3 jako sprzetowa mysz i klawiatura USB HID oraz host w Rust (serwer MCP) dla agentow AI. Repo nie ma jeszcze kodu, recenzujesz sam dokument.

To jest runda r4 (ostatnia planowana). Przeczytaj:
- SPEC.md (wersja v0.2 po poprawkach r1-r3 - przedmiot recenzji; patrz Changelog rund na koncu),
- .specs/review/codex-spec-r2.md i .specs/review/codex-spec-r3.md (Twoje znaleziska z rund r2 i r3),
- starsze pliki codex-spec-r0.md, codex-spec-r1.md i SPEC-v0.1.md tylko w razie potrzeby.
Najpierw sprawdz, czy 2 znaleziska P2 z r3 sa zamkniete. Potem szukaj nowych problemow, szczegolnie w tekscie dodanym w r3 (slot przy przerwaniu USB, elevated_foreground, caps_state_unknown). Pamietaj o bramce dopuszczalnosci: niepewne zachowanie Windows lub sprzetu, ktore S0 i tak mierzy, zglaszaj jako uwage do implementacji, nie jako P2.

Sekcja 12 (model zagrozen) i sekcja 15 (rejestr decyzji i rebutali) sa wiazace. Nie wracaj do punktow rozstrzygnietych w sekcji 15, chyba ze wskazesz konkretny blad w uzasadnieniu rebutalu.

Zadania:
1. Dla kazdego znaleziska r0 (F1-F16) sprawdz, czy v0.2 je naprawia albo czy rebutal w sekcji 15 jest technicznie poprawny. Wypisz tylko te, ktore NIE sa zamkniete, z powodem.
2. Zweryfikuj nowe decyzje v0.2 (sekcja 0, D1-D17), szczegolnie: D3 stop-and-wait i reguly slotu (sekcja 6.2), D4 exec_task jako jedyny wlasciciel HID i sekwencja neutralna, D5 przyciski tylko w raporcie ID 2 i klik jako MOVE_ABS plus raport ID 2, D6 lease i zachowanie esp_release_all, D7 i D8 named pipe z elekcja lidera zamiast daemona, D11 mapowanie znakow przez VkKeyScanExW i ToUnicodeEx, D12 straznicy (desktop switch, foreground, Raw Input). Szukaj wyscigow, przypadkow brzegowych i blednych zalozen o Windows, TinyUSB, ESP-IDF i MCP.
3. Ocen plan implementacji (sekcja 16 i 13): kolejnosc, kryteria bramek S0, czy czegos brakuje w S0, czy cos mozna wyciac.

Znalezisko wolno zglosic TYLKO gdy: (a) nazywasz konkretny realny scenariusz, ktory je wyzwala; (b) ma widoczny skutek dla uzytkownika; (c) nie jest juz rozstrzygniete w sekcji 15 ani wykluczone przez sekcje 12. Zanim zglosisz, zaatakuj wlasne znalezisko: czy trigger jest osiagalny, czy prewarunki wystepuja naprawde. Brak dopuszczalnych zastrzezen to poprawny wynik audytu. Gdy nie jestes pewien zachowania Windows albo sprzetu, napisz to wprost i podaj, jak to sprawdzic w S0, zamiast zglaszac jako pewny blad.

Format:
- Znaleziska: P1|P2|P3 + sekcja specu + TRIGGER + SKUTEK + kierunek zmiany w jednym zdaniu (bez gotowych patchy). P1 = spec niewdrazalny albo powazny blad bezpieczenstwa, P2 = istotna luka, P3 = drobiazg.
- Potem sekcja Uwagi do implementacji: maksymalnie 8 punktow, konkretne ryzyka i kolejnosc prac, ktore nie blokuja specu.

NIE edytuj zadnych plikow. NIE uruchamiaj polecen modyfikujacych dysk. Odpowiadaj po polsku, zwiezle, uzywaj zwyklego myslnika - zamiast dlugiej pauzy.
Ostatnia linia odpowiedzi to dokladnie "VERDICT: REJECT" (gdy jest jakiekolwiek P1/P2) albo "VERDICT: APPROVE" (brak P1/P2; same P3 nie blokuja).
