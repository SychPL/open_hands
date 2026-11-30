# Roadmapa espmouse - recenzja r2

Zrecenzuj `ROADMAP.md` w bieżącym katalogu. Nie zmieniaj żadnych plików.

Powstał ze scalenia twojej propozycji (`.specs/review/codex-roadmap-r1.md`) z nową sekcją: espmouse i open_mess jako jedna linia produktów. Użytkownik pyta, jak spiąć oba projekty, żeby tworzyły spójną linię.

Kontekst:
- espmouse: `SPEC.md` (§1, §5.5, §7.3, §12, §13, §15, §16), `README.md`, kod w `host/` w razie potrzeby.
- open_mess (osobne repozytorium, tylko do odczytu): `I:/Projekty/open_mess/README.md`, `I:/Projekty/open_mess/AGENTS.md`, `I:/Projekty/open_mess/.specs/2026-10-26-open-mess-design.md` (zwłaszcza §6, §8.1, §8.3, §8.6, §8.7, §12, §15), `I:/Projekty/open_mess/.specs/2026-10-28-local-transcription.md`.

Sprawdź:
1. Czy fakty o obu projektach w `ROADMAP.md` są zgodne ze źródłami (procesy, zasady, model uprawnień, transkrypcja, licencje, statusy).
2. M10: czy opisana ścieżka ataku (wyzwalacz open_mess, prompt injection, agent klika „Zatwierdź” w toaście przez espmouse) jest realna, czy strażnik „chronione okna” ją zamyka i czy da się go zbudować (identyfikacja okna toastu i centrum powiadomień na Windows 11 i 10, okno pod kursorem vs pierwszy plan, skróty klawiszowe). Czy czegoś brakuje (np. inne drogi do zatwierdzenia), albo czy to jest przesada względem §12 espmouse.
3. Kolejność i priorytety kamieni, kryteria ukończenia (mierzalne?), zależności.
4. Sekcję o linii produktów: czy rekomendacja „dwa osobne programy, wspólne zasady i punkty styku” jest dobra, czy M11 (głos przez open_mess) ma sens, czy coś jest YAGNI, czy brakuje oczywistego punktu styku.
5. Decyzje użytkownika D-1..D-3: czy są właściwe i kompletne.

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | miejsce w ROADMAP.md** - PROBLEM; ZMIANA`. P1 = błąd faktu albo luka, która prowadzi do złej decyzji lub dziury bezpieczeństwa; P2 = istotna poprawka planu; P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
