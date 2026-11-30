# Roadmapa espmouse - propozycja Codex

Jesteś współautorem roadmapy projektu espmouse (repozytorium w bieżącym katalogu). Nie zmieniaj żadnych plików.

## Kontekst

Przeczytaj `SPEC.md`: §1 i §1.1 (cel, non-goals), §12 (model zagrożeń, wiążący), §13 (dotychczasowa roadmapa), §15 (rejestr decyzji R1-R12), §16 (plan i statusy S0-M5, w tym punkty "otwarte", "pominięte świadomie", "do zrobienia z użytkownikiem") oraz tabelę "Ryzyka". Przeczytaj `README.md`. Kod (`host/`, `firmware/`, `tools/`) czytaj w razie potrzeby.

Stan na 2026-11-30: S0 i M1-M5 zrobione i przetestowane na płytce pod Windows 11 (firmware 0.3.0, host 0.3.0, paczka `dist\espmouse-0.3.0.zip`). Repozytorium trafia właśnie na GitHub jako prywatne. Nie ma CI. Jeden użytkownik, jeden zestaw: Windows 11, jeden monitor 5120x1440, ESP32-S3. Windows 10 jest dostępny tylko przez użytkownika.

## Zadanie

Zaproponuj roadmapę od dziś: kolejne kamienie milowe (M6, M7, ...) i to, co zostaje na później (v2 / pomysły). Dla każdego kamienia:
- cel w jednym zdaniu,
- zakres (konkretne punkty, z odwołaniem do sekcji SPEC tam, gdzie to dług z wcześniejszych etapów),
- mierzalne kryterium ukończenia (jak w §16: które testy, na czym),
- zależności i ryzyka,
- co wymaga udziału użytkownika (sprzęt, drugie konto, Windows 10, decyzje).

Uwzględnij co najmniej:
- długi otwarte z S0-M5 (Windows 10, weryfikacja SID na dwóch kontach, Claude Desktop jako drugi host, regulator rel poza zasięgiem abs, neutral po resume / re-enumeracja z S0 7b/7c, pominięte `lab/`, CI, parametr `cursor` zrzutu);
- wydanie i dystrybucję teraz, gdy jest GitHub (Releases, flasher ESP Web Tools, podpis `.exe` i SmartScreen, aktualizacja firmware przez użytkownika);
- punkty v2 z §13 i odłożone pozycje rejestru (R12 i inne);
- jakość: co z testów da się uruchomić w CI na GitHub Actions (runner Windows bez interaktywnego pulpitu, build firmware w kontenerze ESP-IDF), a co zostaje HIL.

Oceń krytycznie, z perspektywy wartości dla użytkownika (agent AI sterujący jego PC przez sprzętową mysz i klawiaturę): co ma realną wartość, co wyciąć jako YAGNI, w jakiej kolejności i dlaczego. Model zagrożeń §12 obowiązuje - nie proponuj hardeningu, którego §12 nie uzasadnia.

## Format odpowiedzi

Markdown po polsku. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".
1. Tabela priorytetów: kamień, wartość dla użytkownika, koszt, ryzyko, udział użytkownika.
2. Sekcja na każdy kamień w kolejności realizacji.
3. Lista rzeczy świadomie odrzuconych, każda z jednym zdaniem uzasadnienia.

Ostatnia linia odpowiedzi to dokładnie: VERDICT: APPROVE
