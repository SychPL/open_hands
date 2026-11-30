# M6 - recenzja kodu r9

Zrecenzuj commit `29a85dd` (poprawka znaleziska r8 z `.specs/review/codex-m6-r8.md`: `display_check` usunięty z list tokenów, więc tablica i każdy inny kształt jest haszowany). Sprawdź całą funkcję `logged`/`redact`/`redact_known` w `audit.rs` systematycznie (każda gałąź `match`, każde pole każdego narzędzia), a nie tylko poprzedni przypadek, oraz czy r1-r8 są zamknięte, w kontekście commitów 34f1968..29a85dd. Odrzucone: P2 o teście `shot.rs` na CI - runner `windows-latest` ma pulpit i ten test przeszedł w przebiegu CI 46440610554 w bieżącym repozytorium; kontekst: `ROADMAP.md` (M6), `SPEC.md` §7.3 (audit), §9, §12. Nie zmieniaj żadnych plików.

Zakres:
- `host/open-hands/src/audit.rs`: redakcja argumentów (lista `PLAIN`, haszowanie pól z tekstem). Czy jakieś pole narzędzia z treścią (sprawdź struktury `*Args` w `dispatch.rs` i `shot.rs`, także `#[serde(flatten)]`) przechodzi bez haszowania, czy coś niepotrzebnie traci czytelność.
- `.github/workflows/ci.yml`, `release.yml`: poprawność (kontener ESP-IDF i `export.sh`, artefakt firmware i ścieżki z `flasher_args.json`, `workflow_call` z artefaktem w tym samym przebiegu, uprawnienia `GITHUB_TOKEN`, wydanie tylko z tagu zgodnego z wersjami).
- `tools/release.ps1`: kontrole wersji, pliki w paczce, `SHA256SUMS.txt`.
- `tools/release-notes.md`: czy instrukcja flashowania i powrotu jest prawdziwa dla tej płytki (natywne USB, tryb pobierania, `flash.txt`, `oh install` z `.old`).
- `main.rs` (`--version`), `dispatch.rs` (`host` w `esp_status`).

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | plik:linia** - TRIGGER; SKUTEK; ZMIANA`. P1 = błąd, wyciek treści, wydanie z niewłaściwego źródła; P2 = istotna luka; P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
