**P1 | host/open-hands/src/audit.rs:85** - TRIGGER: `esp_move` z poprawnymi argumentami i podanym przez klienta `display_check: "sekret123"` przechodzi ścieżkę MCP bez nadpisania tego pola; SKUTEK: deserializacja ignoruje pole, wynik nie jest `bad_args`, a audit zapisuje jego krótką wartość jawnie przy `redact_text=true`; ZMIANA: haszuj `display_check` pochodzące z argumentów klienta albo przekazuj wartość wygenerowaną przez host osobną, zaufaną ścieżką.

Przypadki zgłoszone w r1-r6 są zamknięte. Uwagę o teście `shot.rs` traktuję jako odrzuconą na podstawie wskazanego przebiegu CI. W pozostałym sprawdzonym zakresie nie znalazłem usterek. Plików nie zmieniono.

VERDICT: REJECT
