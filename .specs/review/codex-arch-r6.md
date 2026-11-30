Uwagi r1-r5 dotyczące elekcji, strażników, watchdogów, pozycjonowania i testów są zamknięte. W ponownym przeglądzie znalazłem:

**P2 | ARCHITECTURE.md:112** - `esp_calibrate` porusza kursor, lecz zwraca dane kalibracji bez pola `outcome`; `esp_release_all` zwraca tylko `released`. Zdanie sugeruje receipt dla każdej akcji wejścia; ogranicz jego zakres albo wymień wyjątki.

**P1 | ARCHITECTURE.md:138** - Nie każdy znak jest mapowany na jeden klawisz przez `VkKeyScanExW`: tabulator i koniec wiersza mają osobną obsługę, a martwy klawisz może wymagać także spacji; opisz mapowanie tekstu na sekwencje raportów HID.

**P1 | ARCHITECTURE.md:226** - `pages.yml` pobiera firmware z *najnowszego* GitHub Release przez `gh release view`, niekoniecznie z właśnie opublikowanego wydania; zmień opis źródła paczki.

**P3 | ARCHITECTURE.md:225** - `SHA256SUMS.txt` powstaje po utworzeniu ZIP i jest dołączany do GitHub Release osobno; doprecyzuj, że nie znajduje się w archiwum.

VERDICT: REJECT
