# L1 open_hands - recenzja specu r2

Od r1 (`.specs/review/codex-l1-spec-r1.md`) zmieniona jest migracja (kolejność: klienci przed zmianą nazwy starej binarki, znacznik na końcu, audit do legacy\ od nowa, zatrzymanie też procesów z nowego bin, kontrola portu jako ostrzeżenie), stara blokada (nowa -> stara, zwolnienie nowej przy porażce), `--purge-legacy`, Kconfig (przerwanie buildu przy starych symbolach), wersja 0.3.1 w ROADMAP i testy w piaskownicy. Sprawdź też, czy znaleziska r1 są zamknięte.

Zrecenzuj sekcję `### L1 - nazwa open_hands` w `SPEC.md` (§16). Nie zmieniaj żadnych plików.

Kontekst: `ROADMAP.md` (sekcja L1, przeszła 10 rund twojej recenzji), `SPEC.md` (§7.3 lider i blokada, §9 konfiguracja, §9.1 instalator, §12 model zagrożeń, §5.2 deskryptor). Kod: `host/espmouse/src/install.rs`, `config.rs`, `leader.rs`, `dispatch.rs` (`data_dir`), `audit.rs`, `main.rs`, `mcp.rs`, `win.rs`; firmware `firmware/main/usb_hid.cpp`, `engine.cpp`, `Kconfig.projbuild`, `firmware/components/protocol/`; skrypty `tools/*.py`, `tools/release.ps1`, `firmware/build.ps1`.

Sprawdź:
1. Czy spec jest zgodny z L1 w ROADMAP.md, a odstępstwa (np. brak pracy na starych folderach po nieudanej migracji, migracja tylko w `oh install`) są bezpieczne i uzasadnione.
2. Migracja: kolejność kroków, zatrzymanie starych procesów (rozpoznawanie po ścieżce obrazu, uprawnienia, procesy innych użytkowników), wzięcie starej blokady (czy to rzeczywiście wyklucza dostęp starego procesu do płytki przy obecnym `leader.rs`), kopia bez nadpisywania i ze znacznikiem, powtarzalność, brak utraty danych.
3. Stara blokada w nowej wersji: czy da się to zrobić w obecnej elekcji bez wyścigów i zakleszczeń (kolejność brania dwóch blokad, klienci pipe, tymczasowy lider CLI).
4. Wpisy klientów: reguła „nasz tylko przy dokładnej starej ścieżce i `["mcp"]`”, `manual` dla cudzych, zachowanie w Claude Code (CLI), JSON i Codex.
5. Zmienne środowiska, firmware (`bcdDevice`, napisy, Kconfig), zgodność wersji 0.3.1/0.3.0.
6. Czy testy pokrywają ryzyka i czy test w piaskownicy nie dotknie prawdziwego profilu (np. `claude` z PATH, ścieżki Claude Desktop MSIX w `%LOCALAPPDATA%\Packages`).

Format: lista znalezisk po polsku, każde jako `**P1|P2|P3 | miejsce** - TRIGGER; SKUTEK; ZMIANA`. P1 = utrata danych, dziura bezpieczeństwa albo spec niewykonalny; P2 = istotna luka; P3 = drobiazg. Zamiast półpauzy i pauzy pisz zwykły łącznik "-".

Ostatnia linia odpowiedzi to dokładnie `VERDICT: APPROVE` (brak P1 i P2) albo `VERDICT: REJECT`.
