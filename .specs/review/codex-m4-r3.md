Weryfikacja r2: `force_release`, rotacja audytu i `spawn_blocking` usuwają wskazane wcześniej scenariusze. Kontrola geometrii zamyka wyścig podczas `STATUS`, ale pozostawia lukę podczas kalibracji. Walidacja konfiguracji ma nową regresję. Przegląd był statyczny; nie uruchamiałem testów ani nie edytowałem plików.

- **P1 - [dispatch.rs:682](C:/Projekty/espmouse/host/espmouse/src/dispatch.rs:682)** - TRIGGER: po sprawdzeniu zrzutu monitor zostaje odłączony, zanim `calib()` odczyta nowy układ; SKUTEK: kalibracja działa już dla nowego ekranu, lecz klik używa współrzędnych starego zrzutu i może trafić w inne okno; KIERUNEK: sprawdź generację ponownie po kalibracji i bezpośrednio przed akcją przycisku.
- **P2 - [config.rs:65](C:/Projekty/espmouse/host/espmouse/src/config.rs:65)** - TRIGGER: uruchomienie hosta w tej samej sesji PowerShell po `firmware/build.ps1`, który ustawia `ESPMOUSE_ESPTOOL_DIR`; SKUTEK: własna zmienna projektu jest uznawana za nieznaną i cały `config.toml` zostaje zastąpiony wartościami domyślnymi; KIERUNEK: dopuść tę zmienną albo usuń ją ze środowiska po budowaniu.
- **P3 - [dispatch.rs:709](C:/Projekty/espmouse/host/espmouse/src/dispatch.rs:709)** - TRIGGER: `esp_drag` zaczyna się nad jednym oknem i kończy nad drugim; SKUTEK: `cursor_after` wskazuje koniec przeciągnięcia, a `window_under_cursor` nadal opisuje okno przy starcie; KIERUNEK: odśwież to pole po ustaleniu końcowej pozycji.


VERDICT: REJECT
