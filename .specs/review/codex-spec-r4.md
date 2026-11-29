**R3:** oba P2 są zamknięte w specyfikacji: przerwanie USB zachowuje wynik w slocie, a okno o wyższym poziomie integralności jest domyślnie blokowane. **F1-F16 z r0:** nie znalazłem punktu, który pozostał otwarty, ani konkretnego błędu w rebutalach §15.

## Znaleziska

- **P2 - §7.4, §8:** TRIGGER: po kalibracji aplikacja ogranicza kursor przez `ClipCursor`, a agent wywołuje `esp_scroll` z `x,y` poza dostępnym obszarem; SKUTEK: spec nie wymaga wstrzymania `WHEEL` po nieudanym ruchu, więc przewinięty może zostać niewłaściwy panel; kierunek: przed przewinięciem wymagać potwierdzenia pozycji z tolerancją, jak przy `esp_click`.

## Uwagi do implementacji

- W S0 nadać testowi przełączenia na secure desktop warunek zaliczenia: zmierzyć, czy zdarzenie dociera i czy neutral zwalnia przycisk na czas. Zachowanie Windows wymaga pomiaru.
- W bramce S0 zapisać wynik wymagany dla callbacku ostatniego raportu i `keydown`/`keyup`; obecna lista je mierzy, lecz nie określa skutku niepowodzenia.
- W S0 sprawdzić suspend z otwartym COM, DTR i retransmisję. W M1 przetestować, że kończący się wykonawca starej sesji nie zapisze wyniku do slotu po nowym `HELLO`.
- W M3 sprawdzić przejście na okno podwyższone w trakcie długiego dragu bez fizycznego wejścia. Jeśli jest osiągalne, strażnik powinien przerwać akcję.
- Pełne testy Caps Lock zostawić w M4; w S0 wystarczy ustalić, czy i kiedy pojawia się pierwszy raport LED.

VERDICT: REJECT
