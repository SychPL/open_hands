**P1 | host/open-hands/src/audit.rs:54** - Audit zapisuje surowe argumenty, a `PLAIN` ufa nazwie pola: `esp_control` przyjmuje dodatkowe `key` z dowolną treścią, zaś poprawne `request_id` jest nieograniczonym ciągiem; treść trafia do logu mimo `redact_text=true`; zachowuj jawnie tylko wartości sprawdzone jako nietreściowe, pozostałe haszuj.

**P1 | host/open-hands/src/audit.rs:58** - Nieznane pole takie jak `extra: {"text":"sekret"}` jest akceptowane, a redakcja sprawdza tylko najwyższy poziom; zagnieżdżona treść zostaje w logu; redaguj rekurencyjnie obiekty i tablice.

**P1 | tools/release.ps1:20** - Po zmianie wersji źródła skrypt może spakować stary `firmware/build/open_hands.bin`, bo porównuje wersje w plikach źródłowych, nie w binarce; manifest oznaczy nieaktualny firmware nową wersją; sprawdzaj wersję artefaktu albo wymuś jego świeży build.

**P2 | .github/workflows/ci.yml:27** - `cargo test` uruchamia także nieignorowany test `shot.rs:275`, który przechwytuje prawdziwy pulpit; na runnerze bez dostępnego pulpitu bramka CI i wydanie mogą się zatrzymać; przenieś ten test do HIL lub oznacz go `#[ignore]` z powodem.

**P2 | tools/release-notes.md:12** - Dla pierwszego wydania `open_hands` nie ma poprzedniego tagu ani poprzedniego `oh.exe.old` po instalacji od zera; opisana droga powrotu nie działa; opisz osobno powrót z 0.3.1 do lokalnego `espmouse` albo podaj dostępny artefakt i kroki ręczne.

**P2 | tools/release-notes.md:7** - Na czystym profilu PowerShell polecenia `oh.exe install` i `oh status` nie uruchomią pliku z bieżącego katalogu, a instalator nie dodaje go do `PATH`; instrukcja instalacji i kontroli zatrzyma się; użyj `.\oh.exe install`, `.\oh.exe status` i `.\oh.exe selftest`.

**P3 | host/open-hands/src/audit.rs:64** - Poprawne `coords: "screen"` oraz generowane przez host `display_check` są haszowane; audit traci czytelność bez zysku dla redakcji treści; zachowuj te wartości po sprawdzeniu typu i pochodzenia.

VERDICT: REJECT
