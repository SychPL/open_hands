Siedem zgłoszeń z r1 jest zamkniętych dla opisanych tam scenariuszy. `python spike/s0.py selftest` przechodzi. Nie stwierdziłem nowego błędu deskryptora HID ani wywołań ctypes.

- **P2 - [spike/s0.py:636](/C:/Projekty/espmouse/spike/s0.py:636)** - TRIGGER: uruchomienie `uac --rounds 0` lub `--rounds 1`; SKUTEK: skrypt może wypisać `ZALICZONE` bez wymaganych przez SPEC 16 dziesięciu udanych prób; ZMIANA: dopuszczać werdykt bramki tylko dla 10 prób.
- **P2 - [spike/s0.py:690](/C:/Projekty/espmouse/spike/s0.py:690)** - TRIGGER: komputer odcina zasilanie USB podczas uśpienia, więc ESP uruchamia się ponownie, a Windows zwalnia przycisk przy ponownej enumeracji; SKUTEK: przypadek „neutral po resume” może zostać zaliczony mimo braku resume i bez potwierdzenia działania neutralu; ZMIANA: uzależnić ten werdykt od potwierdzonego suspend/resume bez resetu firmware.
- **P2 - [spike/s0.py:520](/C:/Projekty/espmouse/spike/s0.py:520)** - TRIGGER: użytkownik wybiera pusty punkt przy prawej krawędzi zasięgu abs, gdzie `hx + 150*i` jest obcinane do `32767`; SKUTEK: „drag abs” może zostać zaliczony bez żadnego przeciągnięcia; ZMIANA: wymagać zmierzonego przemieszczenia i dobrać kierunek ruchu z zapasem do krawędzi.
- **P2 - [spike/s0.py:522](/C:/Projekty/espmouse/spike/s0.py:522)** - TRIGGER: przy badanym przejściu abs→rel kursor przeskakuje już na raporcie `r` (nie potwierdzam, że Windows tak robi); SKUTEK: `MARK` zapisuje pozycję dopiero po możliwym skoku, więc test może fałszywie zaliczyć „brak teleportu”; ZMIANA: porównać pozycję bezpośrednio przed i po pierwszym `r`.

VERDICT: REJECT
