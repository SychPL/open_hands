Poprawka `e9970a3` zamyka konkretny przypadek z r5. Wcześniejsze zgłoszenia dotyczące wydania i CI nie dały nowych uwag; wskazany przebieg CI przyjmuję jako rozstrzygnięcie uwagi o `shot.rs`. W audycie pozostają dwa warianty wycieku. Recenzja była tylko do odczytu, bez uruchamiania testów.

- **P1 | host/open-hands/src/audit.rs:118** - TRIGGER: odrzucone wywołanie `esp_control` z `operation: ["client","secret"]` albo `esp_click` z `modifiers: ["client","secret"]`; SKUTEK: tablica krótkich tokenów trafia jawnie do audytu, choć pierwszy schemat nie dopuszcza tablicy, a drugi dopuszcza tylko nazwy modyfikatorów; ZMIANA: sprawdzaj dokładny kształt pola i dozwolone wartości enum przed pozostawieniem tablicy jawnie.

- **P1 | host/open-hands/src/audit.rs:115** - TRIGGER: `per_key_ms: 123456789.5` w `esp_type`; SKUTEK: deserializacja pola całkowitego odrzuca wywołanie, lecz `allows()` uznaje każdą liczbę JSON za zgodną ze schematowym `integer` i zapisuje jej cyfry jawnie; ZMIANA: odróżniaj liczbę całkowitą od ułamkowej przed jawnym zapisem.

VERDICT: REJECT
