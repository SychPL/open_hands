# espmouse - spike S0

Minimalny firmware i skrypt pomiarowy, które sprawdzają na prawdziwym sprzęcie założenia z `SPEC.md` (§16, S0), zanim powstanie protokół. Firmware nie ma żadnych zabezpieczeń (watchdog, stop awaryjny). Służy tylko do pomiarów i nie powinien zostać wpięty na stałe.

> **Gdy coś pójdzie nie tak** (zawieszony przycisk albo klawisz): skrypt przy każdym wyjściu, także po Ctrl+C, wysyła `n` (zwolnij wszystko). Jeśli to nie zadziała, **wyjmij kabel z portu `USB` płytki**. Windows zwalnia wtedy wszystkie przyciski i klawisze urządzenia.

## Czego potrzebujesz

- ESP32-S3-DevKitC-1 i dwa kable USB-C.
- Windows 10 i/lub 11. Najlepiej 2 monitory z różnym skalowaniem, gdzie monitor główny **nie** jest skrajnie po lewej (żeby wystąpiły ujemne współrzędne).
- PlatformIO z ESP-IDF (jest w `%USERPROFILE%\.platformio`; `build.ps1` korzysta z niego bezpośrednio).
- Python z `pyserial` (`pip install pyserial`).

## Budowanie i flashowanie

Port `UART` płytki (mostek USB-UART) służy do flashowania i logów. Port `USB` (natywny) to badane urządzenie.

```powershell
.\build.ps1                              # wariant A: kolekcja abs tylko z X/Y
.\build.ps1 -Port COM5 -Flash            # COM5 = port "UART" płytki
python -m serial.tools.miniterm COM5 115200   # log (opcjonalnie)
```

**Płytka z jednym USB-C (np. ESP32-S3-Zero):** nie ma portu `UART`, więc flashujesz przez natywny port. Pierwszy raz płytka zgłasza się jako `303A:1001` (USB-Serial-JTAG). Gdy nie, przytrzymaj BOOT i wciśnij RESET. Po wgraniu spike'a ten sam kabel jest już badanym urządzeniem (`303A:4E53`). Każde kolejne wgranie wymaga trybu download: BOOT + RESET, potem `.\build.ps1 -Port COMx -Flash` z portem, który się wtedy pojawi.

Wariant B (kolekcja abs z przyciskami zawsze 0) budujesz tylko wtedy, gdy pomiar 3 nie przejdzie:

```powershell
.\build.ps1 -Variant B -Port COM5 -Flash
```

Po flashowaniu podłącz port `USB` płytki do badanego PC. `python s0.py ports` powinien pokazać port `303A:4E53 <- espmouse`.

## Kolejność pomiarów

Numery odpowiadają liście w `SPEC.md` §16 S0. Każdy test zapisuje JSON do `results\`.

| Krok | Polecenie | Co sprawdza |
|---|---|---|
| 0 | `python s0.py selftest` | obliczenia skryptu (bez sprzętu) |
| 1 | `python s0.py ports` + Menedżer urządzeń / USBTreeView | enumeracja CDC + HID bez błędów, zrzut deskryptorów |
| 2, 3 | `python s0.py map` | czy wariant przyjęty jako mysz absolutna; mapowanie na monitor główny czy pulpit wirtualny; liniowość |
| 4 | `python s0.py buttons` | dokładnie jedno down/up na klik, brak teleportu przy drag abs/rel, R/M/back/forward, scroll V/H |
| 5 | `python s0.py uac` | `EVENT_SYSTEM_DESKTOPSWITCH` przy prompcie UAC (10 rund, klikaj „Nie”) i puszczenie przycisku |
| 6, 7 | `python s0.py throughput` | raporty/s i jeden callback ukończenia na raport |
| 7 | `python s0.py suspend` | uśpienie PC z wciśniętym przyciskiem (bez neutralu i z neutralem po resume), DTR, re-enumeracja |
| 8 | `python s0.py keys` | keydown/keyup F24, raporty LED (Caps Lock), raport LED po enumeracji |
| 9 | `python s0.py rel` | regulator P na 20 celach (próg: 19/20, `residual ≤ 2 px`, ≤500 ms) |

Testy `map` i `rel` przez chwilę ruszają kursorem. Testy `buttons`, `uac` i `suspend` klikają w miejscu, które wskażesz na pustym pulpicie (Win+D). Zaznaczenie prostokątem i menu kontekstowe są normalne; skrypt zamyka menu klawiszem Esc. Test `uac` otwiera prompt UAC dla `cmd.exe /c exit`, kliknij w nim „Nie”.

Pomiary 2–9 powtórz na Windows 10 i 11, o ile masz oba. Wyniki opisz w `RESULTS.md`.

## Protokół testowy (CDC, linie tekstu)

| Komenda | Działanie |
|---|---|
| `a X Y` | raport 1: pozycja abs `0..32767` |
| `r DX DY` | raport 2: ruch względny z bieżącymi przyciskami |
| `b MASK` | raport 2: przyciski (b0 L, b1 R, b2 M, b3 back, b4 forward), ruch 0 |
| `w V H` | raport 2: wheel / AC Pan |
| `k MODS KEY` | raport 3: stan klawiatury (`k 0 0` puszcza) |
| `n` | neutral: przyciski 0, klawiatura pusta |
| `N 0\|1` | automatyczny neutral po mount/resume |
| `p N` | N raportów bez ruchu: przepustowość i callbacki ukończenia |
| `x MS` | re-enumeracja: `tud_disconnect`, MS ms, `tud_connect` |
| `s` | status: USB, DTR, LED, liczniki |

Każda komenda dostaje jedną linię odpowiedzi `ok ...` albo `err ...`.
