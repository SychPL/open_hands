Znaleziska r1-r7 są zamknięte. W ponownym przeglądzie znalazłem:

**P2 | ARCHITECTURE.md:109** - „Whatever its tool” sugeruje, że `request_id` działa także dla `esp_button` i `esp_calibrate`, choć te narzędzia go nie przyjmują; wymień narzędzia objęte cache i doprecyzuj, że ponowne użycie ID między nimi zwraca stary wynik.

**P2 | ARCHITECTURE.md:218** - Polecenie PowerShell pozostawia `UPDATE_VECTORS` w bieżącej sesji. Późniejszy test regeneruje wtedy wektory zamiast sprawdzić ich aktualność; uruchom polecenie w osobnej powłoce albo pokaż przywrócenie zmiennej po teście.

VERDICT: REJECT
