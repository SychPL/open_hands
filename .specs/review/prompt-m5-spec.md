Jestes surowym recenzentem specyfikacji. Projekt espmouse: firmware ESP32-S3 (mysz i klawiatura USB HID, ESP-IDF + TinyUSB) plus aplikacja hosta w Rust (Windows), ktora steruje firmware protokolem ramek po CDC i wystawia narzedzia MCP dla agentow AI. Kamienie S0, M1-M4 sa zrobione, przejrzane w wielu rundach i przetestowane na sprzecie (Windows 11).

Ta runda dotyczy SPECYFIKACJI kamienia M5 (jeszcze bez kodu). Przeczytaj:
- zmiany specyfikacji: `git diff HEAD -- SPEC.md` (nowe: D18, raport ID 4 Consumer Control w 5.2, neutral w 5.4, CONSUMER w 5.6 i 6.3, caps b3, 7.7 esp_paste, 7.8 esp_media, 8 tabela narzedzi i request_id, 9 paste_enabled i 9.1 instalator klientow, 10 nowe bledy, 13 roadmapa, 15 R12, 16 plan M5),
- reszte SPEC.md jako kontekst, zwlaszcza 5.4-5.6, 6, 7.3, 7.6, 8, 12 (model zagrozen) i 15 (rejestr decyzji - nie zglaszaj ponownie odrzuconych znalezisk),
- obecny kod tylko jako odniesienie do tego, jak rzeczy juz dzialaja: firmware/main/usb_hid.cpp (deskryptor, send_report), firmware/main/engine.cpp (run_action, neutral), firmware/components/protocol (parse_command, is_action), host/proto/src/cmd.rs, host/espmouse/src/dispatch.rs (action, run, guards, keys, type_text, on_guard), host/espmouse/src/config.rs, host/espmouse/src/audit.rs, host/espmouse/src/main.rs (CLI).

Decyzje projektowe M5 (uzasadnione; nie zglaszaj jako bledow, chyba ze maja realny skutek):
- esp_paste nie przywraca poprzedniej zawartosci schowka (R12) i dlatego jest opt-in (paste_enabled = false domyslnie);
- schowek jest zapisywany z gotowymi danymi (bez delayed rendering) przez okno message-only, ktore lider niszczy zaraz po zapisie;
- esp_media obejmuje tylko 7 klawiszy (glosnosc, wyciszenie, odtwarzanie); bez trzymania klawisza miedzy wywolaniami;
- instalator nie edytuje ~/.claude.json bezposrednio (uzywa `claude mcp add/remove/get`) i nie przepisuje TOML Codexa (tylko dopisuje tabele albo zglasza `manual`).

Szukaj TYLKO realnych problemow w projekcie M5:
1. esp_paste: wklejenie innego tekstu niz zadany (wyscig ze schowkiem, inny program, historia schowka), wklejenie do zlego okna, wklejenie mimo blokady straznika, blokowanie schowka innym programom, utrata danych uzytkownika ponad to, co SPEC jawnie przyjmuje, bledne uzycie Win32 clipboard API (OpenClipboard z oknem message-only, EmptyClipboard, SetClipboardData z GlobalAlloc, formaty wykluczajace, GetClipboardSequenceNumber), niezgodnosc z dzialaniem Ctrl+V w typowych celach;
2. Consumer Control: deskryptor HID (czy Windows go przyjmie w tym samym interfejsie z report ID, wartosci logical/usage, rozmiar raportu, bcdDevice), zawieszony klawisz multimedialny (neutral, przerwanie, USB suspend), zgodnosc ze starszym firmware i z symulatorem, limity CONSUMER;
3. instalator: zepsucie konfiguracji klienta (JSON, TOML, kolejnosc kluczy, kodowanie, BOM, rownoczesny zapis przez dzialajacego klienta), zla sciezka konfiguracji (np. Claude Desktop z Microsoft Store/MSIX), zachowanie `claude mcp` (zakres user, istniejacy wpis), podmiana dzialajacego exe, uninstall usuwajacy cudze dane;
4. luki w testach z planu M5, ktore pozwolilyby przejsc z realnym bledem.

Znalezisko wolno zglosic TYLKO gdy: (a) nazywasz konkretny realny scenariusz, ktory je wyzwala; (b) ma widoczny skutek; (c) nie jest stylem ani redakcja tekstu. Zanim zglosisz, zaatakuj wlasne znalezisko: czy scenariusz jest osiagalny i czy model zagrozen (SPEC 12) go obejmuje. Gdy nie jestes pewien zachowania Windows, TinyUSB albo klientow MCP, napisz to wprost. Brak dopuszczalnych zastrzezen to poprawny wynik audytu.

Kazde znalezisko: P1|P2|P3 + sekcja SPEC + TRIGGER + SKUTEK + kierunek zmiany w jednym zdaniu. P1 = tekst/klawisz do zlego celu, zawieszone wejscie, zniszczona konfiguracja albo dane uzytkownika, akcja mimo blokady straznika; P2 = istotna luka; P3 = drobiazg.
NIE edytuj zadnych plikow. Odpowiadaj po polsku, zwiezle, uzywaj zwyklego myslnika - zamiast dlugiej pauzy.
Ostatnia linia odpowiedzi to dokladnie "VERDICT: REJECT" (gdy jest jakiekolwiek P1/P2) albo "VERDICT: APPROVE" (brak P1/P2; same P3 nie blokuja).
