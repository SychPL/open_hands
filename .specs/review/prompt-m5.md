Jestes surowym recenzentem kodu i specyfikacji. Projekt espmouse: firmware ESP32-S3 (mysz i klawiatura USB HID, ESP-IDF + TinyUSB) plus aplikacja hosta w Rust (Windows), ktora steruje firmware protokolem ramek po CDC i wystawia narzedzia MCP dla agentow AI. S0, M1-M4 sa zrobione, przejrzane i przetestowane na sprzecie.

Kamien M5: esp_paste (schowek, opt-in), esp_media (Consumer Control, firmware 0.3.0) i instalator klientow (`espmouse install/uninstall`). Specyfikacje M5 przejrzales w rundzie spec-r1 (.specs/review/codex-m5-spec-r1.md): wszystkie 7 znalezisk uznane i poprawione w SPEC.md (kontrola tresci schowka przed skrotem zamiast samego numeru sekwencji, HIL zachowujacy wszystkie formaty schowka albo pomijajacy test, kontrola konfliktu zapisu konfiguracji klienta, uninstall tylko wlasnych wpisow, sciezki Claude Desktop MSIX, zakres User w `claude mcp get`, HIL przerwania CONSUMER).

Przeczytaj:
- `git diff HEAD` (caly niezacommitowany stan: SPEC.md, firmware, proto, host, tools/hil_m5.py) oraz nowe pliki host/espmouse/src/clip.rs, host/espmouse/src/install.rs, tools/hil_m5.py,
- SPEC.md 5.2, 5.4, 5.6, 6.3, 7.7, 7.8, 8, 9, 9.1, 10, 12, 15 (rejestr - nie zglaszaj ponownie odrzuconych/odlozonych, np. R10, R12), 16 M5,
- w szczegolnosci: firmware/main/usb_hid.cpp (deskryptor ID 4, send_consumer), firmware/main/engine.cpp (kConsumer w run_action, neutral), firmware/components/protocol (parse, is_action, estimated_ms, describe), host/proto/src/cmd.rs i device.rs (symulator: fw, caps, kbd_leds 0x80), host/espmouse/src/dispatch.rs (paste, media, MediaKey, PasteArgs), clip.rs (put, holds), install.rs (json_edit, codex_edit, write, claude_code, copy_binary, claude_desktop_files), config.rs (paste_enabled), mcp.rs (opisy narzedzi), dispatch_tests.rs (nowe testy).

Stan testow: cargo test (36 testow hosta + proto + wektory), clippy bez ostrzezen, testy C++ protokolu 196/196, firmware sie buduje. `espmouse install --dry-run` i `uninstall --dry-run` na prawdziwym profilu daja sensowny wynik. Firmware 0.3.0 nie jest jeszcze wgrany, HIL M5 jeszcze nie uruchomiony.

Szukaj TYLKO realnych bledow:
1. esp_paste: wklejenie innego tekstu niz zadany, do zlego okna, mimo blokady straznika; zostawiony otwarty schowek albo okno; wyciek pamieci HGLOBAL; zle uzycie Win32 (OpenClipboard z NULL przy odczycie, GetClipboardData, GlobalSize, SetClipboardData, RegisterClipboardFormatW, kolejnosc Drop w put); outcome i request_id;
2. Consumer Control: deskryptor (ID 4 w jednym interfejsie z ID 1-3), raport 2 bajty usage, neutral z raportem 4 (takze przy USB nie gotowym), zawieszony klawisz po przerwaniu, limity CONSUMER zgodne w Rust i C++, estimated_ms i timeouty hosta, caps b3, zachowanie hosta przy starym firmware;
3. instalator: zepsucie lub utrata konfiguracji klienta (JSON z BOM, kolejnosc kluczy przez preserve_order, TOML Codexa: dopisanie i usuwanie tabeli tekstowo), wyscig z klientem (kontrola przed rename), podmiana exe w uzyciu (.old), `claude mcp` przez claude.cmd, uninstall usuwajacy cudze wpisy, zle kody wyjscia;
4. skutki uboczne `preserve_order` w serde_json dla reszty programu (porownania, testy, receipts, schematy MCP);
5. tools/hil_m5.py: czy moze zniszczyc schowek albo stan wyciszenia uzytkownika, czy moze przejsc falszywie.

Znalezisko wolno zglosic TYLKO gdy: (a) nazywasz konkretny realny scenariusz, ktory je wyzwala; (b) ma widoczny skutek; (c) nie jest stylem. Zanim zglosisz, zaatakuj wlasne znalezisko: czy scenariusz jest osiagalny i czy model zagrozen (SPEC 12) go obejmuje. Gdy nie jestes pewien zachowania Windows, TinyUSB albo klientow MCP, napisz to wprost. Brak dopuszczalnych zastrzezen to poprawny wynik audytu.

Kazde znalezisko: P1|P2|P3 + plik:linia + TRIGGER + SKUTEK + kierunek zmiany w jednym zdaniu. P1 = tekst/klawisz do zlego celu, zawieszone wejscie, zniszczona konfiguracja albo dane uzytkownika, akcja mimo blokady straznika albo powazna niezgodnosc ze SPEC; P2 = istotna luka; P3 = drobiazg.
NIE edytuj zadnych plikow. Odpowiadaj po polsku, zwiezle, uzywaj zwyklego myslnika - zamiast dlugiej pauzy.
Ostatnia linia odpowiedzi to dokladnie "VERDICT: REJECT" (gdy jest jakiekolwiek P1/P2) albo "VERDICT: APPROVE" (brak P1/P2; same P3 nie blokuja).
