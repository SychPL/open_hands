# Roadmapa espmouse - recenzja r5

Zrecenzuj `ROADMAP.md` w bieżącym katalogu. Nie zmieniaj żadnych plików.

Od r4 (`.specs/review/codex-roadmap-r4.md`, wcześniej r2 i r3):
- Poprawki twoich znalezisk r4: zatrzymanie starych procesów i powtarzalna migracja, rozpoznawanie starego wpisu MCP tylko po znanej ścieżce (inne -> manual), `install --from` tylko do pierwszej instalacji, lista dozwolonych plików w manifeście, powiązanie urządzenia ROM po MAC, zamknięty schemat kontraktu zasobnika, cudze serwery tylko do wyświetlenia, przejęcie ikony open_mess z kompletem akcji i kontrolą ui_ready, macierz M10 na Windows 10 w M9, D-1 względem tagu, nazwy w tabeli.
- Decyzja użytkownika D-4: hub to osobny program rodziny z jedną ikoną w zasobniku, pod którą dokładają się kolejne serwery MCP (także cudze), zamiast osobnej ikony każdego. L3 przebudowane: hub nie renderuje sekcji produktów i nie ma dostępu do ich uprawnień; „Ustawienia” otwiera okno produktu w jego procesie, a okna rodziny dzielą wspólny zestaw UI.

Źródła open_mess (tylko do odczytu): `I:/Projekty/open_mess/AGENTS.md` (zwłaszcza „Product name”, „One process”, „One tool registry”), `I:/Projekty/open_mess/scripts/install.ps1`, `I:/Projekty/open_mess/crates/open-mess/src/update/`, `I:/Projekty/open_mess/crates/open-mess/src/ui/`, `I:/Projekty/open_mess/crates/open-mess/Cargo.toml`, `I:/Projekty/open_mess/.specs/2026-10-27-self-update.md`, `I:/Projekty/open_mess/.specs/2026-10-30-ui-languages.md`, `I:/Projekty/open_mess/.specs/2026-10-26-open-mess-design.md` (§6, §8.6-8.8, §15). espmouse: `SPEC.md`, `host/espmouse/src/install.rs`, `host/espmouse/src/audit.rs`, `firmware/`.

Sprawdź:
1. Czy znaleziska r4 (i wcześniejsze) są zamknięte.
2. L1: czy tabela opisuje stan dzisiejszy zgodnie z kodem obu projektów, czy konwencja jest spójna i kompletna (czego brakuje: np. nazwa zadania Harmonogramu, pipe i blokada lidera, nazwa urządzenia USB, gałąź), czy migracja jest wykonalna i bezpieczna dla danych użytkownika, czy rezygnacja z prefiksu narzędzi MCP jest rozsądna.
3. L2: czy podział „biblioteka rodziny + instalator wywołujący `install` produktów” ma sens, czy przeniesienie rejestracji MCP i samoaktualizacji do wspólnego crate'a jest wykonalne bez psucia gwarancji open_mess (podpis, zgoda, okres próbny), czy „restart do bootloadera” na ESP32-S3 z natywnym USB (TinyUSB) jest realny i co oznacza dla §12 espmouse, czy kryteria są mierzalne.
4. L3: czy hub z kontraktem zasobnika jest wykonalny przy obecnej ikonie i oknie open_mess (Tauri 2 w `om.exe`, nagrywanie w menu, powiadomienia), czy granica uprawnień huba jest szczelna, czy minimalny wpis dla cudzych serwerów MCP ma sens, czy kryteria są mierzalne.
5. Kolejność całości (L1-L3 wplecione między M6-M11) i czy coś jest YAGNI albo brakuje oczywistego elementu rodziny.

To jest roadmapa, nie spec: szczegóły wykonania L1-L3 dopracują specy w repozytorium rodziny i open_mess. Zgłaszaj błędy faktu, luki zmieniające decyzję albo kolejność i dziury bezpieczeństwa, a nie brakujące szczegóły, które naturalnie należą do specu danego kamienia.

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | miejsce w ROADMAP.md** - PROBLEM; ZMIANA`. P1 = błąd faktu albo luka prowadząca do złej decyzji, utraty danych lub dziury bezpieczeństwa; P2 = istotna poprawka planu; P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
