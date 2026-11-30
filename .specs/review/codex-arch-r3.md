**P1 | ARCHITECTURE.md:103** - `request_id` jest zapamiętywany dla pary `(połączenie, request_id)` tylko w pamięci bieżącego lidera, więc gwarancja 5 minut nie obejmuje innego klienta ani zmiany lidera; podaj ten zakres.

**P1 | ARCHITECTURE.md:105** - Wynik `esp_type` nie zawiera wysłanych klawiszy, tylko m.in. liczbę znaków i postęp (`steps_done`); popraw przykład pól wyniku.

**P1 | ARCHITECTURE.md:115** - `user_input_active` sprawdza przytrzymane modyfikatory i przyciski myszy, nie dowolny klawisz; zawęź opis strażnika.

**P1 | ARCHITECTURE.md:188** - `esp_input_status` nie jest narzędziem czytającym wyłącznie lokalny pulpit: część danych pobiera przez lidera z `esp_status` i może wywołać elekcję; opisz je jako przypadek mieszany, a `esp_screenshot` pozostaw jako przykład lokalny.

**P2 | ARCHITECTURE.md:117** - Tabela pomija `esp_paste`: sprawdza zmianę okna przed skrótem, a hook może przerwać akcję po zmianie okna; dopisz ten moment działania `focus_changed`.

**P2 | ARCHITECTURE.md:181** - Uwaga z r2 pozostaje otwarta: tekst każe zacząć od planu w issue i dopiero później umieścić go w SPEC §16, choć instrukcja projektu wymaga sekcji w SPEC §16 i recenzji Codexa przed kodem; wskaż tę kolejność wprost.

VERDICT: REJECT
