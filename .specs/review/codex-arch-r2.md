**P1 | ARCHITECTURE.md:114** - Strażnik nie rozpoznaje wszystkich okien administratora. Porównuje poziom integralności okna z poziomem procesu lidera, więc podwyższony lider nie odrzuci okna o tym samym poziomie; opisz warunek jako wyższy poziom integralności niż lider lub brak możliwości jego odczytu. Popraw też skrót w linii 32.

**P1 | ARCHITECTURE.md:147** - Kontrola układu monitorów po pozycjonowaniu działa tylko wtedy, gdy front przekazał `display_check` dla współrzędnych zrzutu. Dla zwykłych `x, y` nie ma tej kontroli przed `CLICK`; ogranicz twierdzenie do `coords=screenshot`.

**P1 | ARCHITECTURE.md:170** - Nie wszystkie testy hosta działają na symulatorze: `shot.rs::capture_a_scaled_screenshot` przechwytuje rzeczywisty pulpit przez GDI; rozdziel w tabeli testy dispatchera na symulatorze od testów korzystających z pulpitu.

**P2 | ARCHITECTURE.md:180** - Znalezisko r1 dotyczące planu zmiany pozostaje częściowo otwarte. Tekst dopuszcza issue lub draft PR zamiast wymaganej sekcji w SPEC §16; wskaż tę sekcję i recenzję przed kodem jako wymagany krok.

**P2 | ARCHITECTURE.md:183** - Wskazówka dla nowego narzędzia MCP sugeruje, że każde wymaga metody w `dispatch.rs`, choć `esp_screenshot` i `esp_input_status` są obsługiwane we froncie `mcp.rs`; rozróżnij narzędzia frontu od narzędzi dispatchera.

**P2 | ARCHITECTURE.md:193** - Lista prac przy porcie na Linux/macOS pomija `audit.rs` z Windows `BCryptHash` oraz ścieżki `%APPDATA%` i `%LOCALAPPDATA%` w `config.rs` i `dispatch.rs`; dodaj te zależności.

**P2 | ARCHITECTURE.md:177** - Mapa dla kontrybutorów pomija drogę wydania firmware do instalatora przeglądarkowego: `tools/release.ps1` tworzy manifest i paczkę, a `pages.yml` pobiera paczkę do `site/`; dodaj krótkie wskazanie tych plików i kolejności.

Pozostałe znaleziska r1 są zamknięte. Plików nie zmieniono.

VERDICT: REJECT
