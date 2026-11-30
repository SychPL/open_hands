**P1 | [ROADMAP.md:76](/C:/Projekty/espmouse/ROADMAP.md:76)** - Podpisy paczek produktów nie chronią czystej instalacji, jeśli pobrany z wydań `open_setup.exe` może zostać podmieniony przed uruchomieniem i pominąć weryfikację; dodać niezależnie weryfikowany punkt startowy dla instalatora oraz test odmowy uruchomienia podmienionego instalatora.

**P2 | [ROADMAP.md:62](/C:/Projekty/espmouse/ROADMAP.md:62)** - Migracja zostawia starą binarkę i stare foldery, a nierozpoznane wpisy MCP pozostają aktywne. Późniejszy start starej binarki użyje osobnej blokady `leader.lock`, więc gwarancja jednego lidera nie utrzyma się po migracji; wyłączyć starą ścieżkę uruchamiania z zachowaniem danych i sprawdzić późny start starego klienta.

**P2 | [ROADMAP.md:73](/C:/Projekty/espmouse/ROADMAP.md:73)** - `install --from` odmawia dla już zainstalowanego produktu, lecz rejestr L2 powstaje dopiero przez instalator rodziny. Obecne instalacje open_mess i espmouse nie mają ścieżki przejęcia do aktualizacji ani huba; dodać wykrycie i bezpieczne włączenie istniejącej instalacji do rejestru oraz test na używanym profilu.

**P2 | [ROADMAP.md:91](/C:/Projekty/espmouse/ROADMAP.md:91)** - Zastąpienie `ui_ready` samą gotowością demona osłabia warunek okresu próbnego open_mess: aktualizacja może zostać uznana za udaną bez działającej ikony i dostępu do okna; wymagać działającej ścieżki UI przez hub albo własny zasobnik i sprawdzić awarię huba podczas okresu próbnego.

**P2 | [ROADMAP.md:84](/C:/Projekty/espmouse/ROADMAP.md:84)** - Dla cudzych serwerów hub tylko wyświetla istniejący wpis i nie steruje ich ikonami, więc obietnica jednej ikony zamiast ikon wszystkich serwerów MCP jest niewykonalna; ograniczyć ją do produktów z kontraktem huba i jasno opisać zachowanie cudzych ikon.

VERDICT: REJECT
