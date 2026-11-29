Jestes surowym recenzentem kodu. Projekt espmouse, kamien M4: aplikacja hosta w Rust (Windows) sterujaca firmware ESP32-S3 (mysz i klawiatura USB HID) protokolem ramek po CDC i wystawiajaca narzedzia MCP dla agentow AI. M1-M3 (protokol, firmware, rdzen hosta: lease, straznicy, elekcja lidera) sa przejrzane w 4 rundach i przetestowane na sprzecie.

Przeczytaj:
- SPEC.md sekcje 5.2, 7.3, 7.5, 7.6, 8, 10, 11.2-11.3, 12 i 15 (rejestr odrzuconych znalezisk - nie zglaszaj ich ponownie),
- zmiany od commita d89ecd4: `git diff d89ecd4 -- host tools` (commity b140a41 symulator jako port szeregowy + testy dispatchera, e0bee5a esp_type, 2cad68f esp_screenshot + przestrzen zrzutu + esp_input_status),
- w szczegolnosci: host/espmouse/src/keymap.rs (text, type_char, typed), dispatch.rs (type_text, Ctl.fg, on_guard dla Foreground, call z "done" dla TYPE, odrzucenie coords "screenshot" w liderze), shot.rs (zrzut GDI, kodowanie, Shots::to_screen), mcp.rs (esp_screenshot i esp_input_status we froncie, tlumaczenie wspolrzednych przed wyslaniem do lidera), sim.rs i dispatch_tests.rs,
- host/proto/src/cmd.rs (TYPE, TYPE_MAX_PAIRS) i host/proto/src/device.rs (symulator) tylko jako odniesienie.

Decyzje projektowe tej rundy (uzasadnione, nie zglaszaj jako bledow, chyba ze maja realny skutek):
- zrzuty i tlumaczenie wspolrzednych zrzutu sa w procesie frontu MCP, nie w liderze (SPEC 7.5 mowi o liderze): obraz nie idzie przez pipe, screenshot_id jest prywatny dla klienta, a stale_screenshot wynika z porownania listy monitorow przy zrzucie i teraz;
- piksel zrzutu i mapuje sie na srodek obszaru ekranu, ktory pokrywa: origin + floor((i + 0.5) / scale);
- znak na martwym klawiszu, ktory jest wlasnym znakiem tego klawisza (~ na polskim programisty), idzie jako klawisz + Spacja;
- Caps Lock z LED firmware; firmware nie odroznia jeszcze "brak raportu LED" od "LED zgaszone", wiec caps_state_unknown nie jest zaimplementowane (wymaga zmiany firmware i testu z czlowiekiem).

Na sprzecie: tools/hil_m4.py 10/10 jako klient dzialajacego lidera starszej wersji (zrzuty, piksele RGB, przestrzen zrzutu, klik w polu tekstowym); czesc esp_type jeszcze nie przeszla na plytce (lider bez esp_type). esp_type jest przetestowane na symulatorze (podzial na ramki 48, przerwanie w srodku ramki z liczeniem steps_done) i jednostkowo na ukladach PL programisty i US z Caps Lock.

To jest runda r2. Twoje znaleziska z r1 sa w .specs/review/codex-m4-r1.md (wszystkie uznane, poprawki w 0ca9e79). Najpierw sprawdz, czy sa zamkniete (type_text: okno i layout przed mapowaniem, kontrola przed kazda ramka; shot.rs: skala pionowa; display_check sprawdzany w liderze w run(); run(): steps_done przy Ok zamienionym na aborted). Potem przejrzyj nowy kod z commitow 0b54713 (firmware 0.2.0: bit 7 kbd_leds, usb_hid.cpp; tools/release.ps1) i 0ca9e79: host/espmouse/src/config.rs (config.toml + ESPMOUSE_*, odrzucenie calosci przy bledzie), audit.rs (JSONL, redakcja tekstu SHA-256 przez BCrypt, rotacja), dispatch.rs (allow_* w straznikach i guards_degraded, caps_known/caps_state_unknown, force_release dla CLI release --force, call_tool -> run_tool + audit), mcp.rs (cli(), front przepuszcza tylko narzedzia z listy), main.rs (CLI przez lidera, selftest z blokada lidera).

Dodatkowo szukaj w nowym kodzie: obejscia straznika przez config (literowka, zly typ, zmienna srodowiskowa), wycieku tekstu esp_type do audytu, utraty lub uszkodzenia audytu przy rotacji, force_release zostawiajacego wcisniety przycisk albo lease, CLI zostawiajacego proces lidera tymczasowego w zlym stanie.

Szukaj TYLKO realnych bledow:
1. esp_type: tekst wpisany inaczej niz zadany (mapowanie, weryfikacja ToUnicodeEx, Caps, AltGr, martwe klawisze, \r\n), cos wpisane mimo unmappable_text albo po zmianie okna/layoutu/pulpitu, zle steps_done albo outcome (request_id), klawisz zostawiony wcisniety;
2. wyscigow miedzy watkiem straznikow (on_guard Foreground z Ctl.fg), esp_release_all, anulowaniem MCP i pętla ramek TYPE;
3. przestrzen zrzutu: ruch/klik w zle miejsce ekranu (skala, origin, zaokraglenie, wiele monitorow, ujemne wspolrzedne, region), zrzut z niewlasciwego obszaru, bledne kolory, wyciek zasobow GDI, blokowanie runtime tokio;
4. bledow uzycia Win32 (VkKeyScanExW, ToUnicodeEx z flaga 0x4, MapVirtualKeyExW, GetDIBits/StretchBlt/CAPTUREBLT, QueryFullProcessImageNameW) i rmcp (ContentBlock::image, structured_content);
5. symulator jako port: czy testy moga przechodzic falszywie.

Znalezisko wolno zglosic TYLKO gdy: (a) nazywasz konkretny realny scenariusz, ktory je wyzwala; (b) ma widoczny skutek; (c) nie jest stylem. Zanim zglosisz, zaatakuj wlasne znalezisko: czy scenariusz jest osiagalny i czy model zagrozen (SPEC 12) go obejmuje. Gdy nie jestes pewien zachowania Windows albo rmcp, napisz to wprost. Brak dopuszczalnych zastrzezen to poprawny wynik audytu.

Kazde znalezisko: P1|P2|P3 + plik:linia + TRIGGER + SKUTEK + kierunek zmiany w jednym zdaniu. P1 = tekst/klik w zle miejsce, zawieszone wejscie, akcja mimo blokady straznika albo powazna niezgodnosc ze SPEC, P2 = istotna luka, P3 = drobiazg.
NIE edytuj zadnych plikow. Odpowiadaj po polsku, zwiezle, uzywaj zwyklego myslnika - zamiast dlugiej pauzy.
Ostatnia linia odpowiedzi to dokladnie "VERDICT: REJECT" (gdy jest jakiekolwiek P1/P2) albo "VERDICT: APPROVE" (brak P1/P2; same P3 nie blokuja).
