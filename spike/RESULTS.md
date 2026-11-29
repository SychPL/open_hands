# Wyniki S0

Szczegóły w `results\*.json`. Bramka i ścieżki zastępcze: `SPEC.md` §16 S0.

**Środowisko:** Windows 11 (10.0.26300), jeden monitor 5120×1440 @ 96 DPI (główny = pulpit wirtualny), płytka ESP32-S3 (QFN56 rev 0.2, 8 MB PSRAM, natywne USB), firmware: wariant A, ESP-IDF 6.1.0, esp_tinyusb 2.4.0, tinyusb 0.21.0~6.

| # | Pomiar | Wynik | Plik | Uwagi |
|---|---|---|---|---|
| 1 | Enumeracja CDC + HID (Win11) | ✅ | – | kompozyt OK; `COM14`; HID z 3 kolekcjami: 2× „Mysz zgodna z HID” (COL01 abs, COL02 rel) + klawiatura (COL03), wszystkie Status OK. Win10 nie sprawdzony |
| 2 | Mapowanie abs | ✅ (1 monitor) | `map-20261129-164924.json` | zasięg `[0,0,5119,1439]` = cały ekran, liniowe, residuum ≤0,38 px. Przy jednym monitorze nie da się odróżnić „monitor główny” od „pulpit wirtualny” – potrzebny drugi monitor |
| 3 | Wariant A przyjęty jako mysz absolutna | ✅ | jw. | kolekcja abs bez przycisków działa |
| 3a | **Raport abs (0,0) ignorowany przez Windows** | ⚠️ odkrycie | `map-20261129-164800.json` | kursor nie rusza się na `a 0 0` z żadnej pozycji, także jako pierwszy raport po enumeracji; `a 1 0` / `a 0 1` trafiają w piksel (0,0). Ponowny `a` na te same współrzędne po ruchu rel działa normalnie. → SPEC §5.6: firmware wysyła (0,0) jako (1,0) |
| 3b | Opóźnienie raport abs → ruch kursora | 1,3 ms mediana, 2,2 ms max | `map-20261129-164924.json` | od odpowiedzi CDC; wcześniejsze ~15 ms było artefaktem zegara Pythona 3.10 (naprawione `timeBeginPeriod(1)`) |
| 4 | Jedno down/up na klik, brak teleportu, R/M/X, scroll | ✅ 10/10 | `buttons-20261129-165241.json` | klik i double-click dokładnie 1/2 zbocza; drag rel/abs/abs→rel bez skoku przy puszczeniu (0 px); pierwszy raport rel po abs idzie od pozycji abs (+65,+43 px dla 30,20 counts); R, M, back/forward, scroll V/H |
| 5 | `EVENT_SYSTEM_DESKTOPSWITCH` 10/10 + przycisk puszczony | ✅ 10/10 | `uac-20261129-165350.json` | zdarzenie 165–268 ms po wywołaniu UAC, `b 0` wysłane 2,8–3,0 ms po zdarzeniu, przy otwartym prompcie |
| 6 | Przepustowość raportów | ✅ 1002 /s | `throughput-20261129-164953.json` | jeden raport na każdy 1 ms odpytywania |
| 7a | Callback ukończenia dla każdego raportu | ✅ 1000/1000 | jw. | znaczenie `OK` z §5.4 zostaje |
| 7b | Suspend/resume: neutral puszcza przycisk; port COM i DTR | ⚠️ przerwany | – | po uśpieniu i wybudzeniu (przypadek „bez neutralu”: lewy przycisk trzymany przez sen) konto było zablokowane już przy pierwszym logowaniu (`0xC0000234`), winlogon zrestartował PC, 10 min czekania. **Przyczyna: Chrome, nie espmouse.** Dziennik zabezpieczeń: 19× 4625 (`chrome.exe` przez `LogonUser`, typ 2, `0xC000006A` – złe hasło w oknie Chrome proszącym o hasło Windows) i 2× 4740: blokady o 16:30:50 (przed pierwszym wgraniem płytki z HID) i 16:54:16 (27 s przed uśpieniem). Konto było po prostu nadal zablokowane po wybudzeniu. Pomiar 7b do powtórzenia (opcjonalnie); przypadek „bez neutralu” i tak usunięty z testu, bo trzymał przycisk przez ekran blokady |
| 7c | Re-enumeracja puszcza przycisk | ☐ | `suspend-*.json` | |
| 8 | Klawiatura: jedno keydown/keyup; LED po Caps Lock; LED po enumeracji | ✅ | `keys-20261129-165303.json` | F24: dokładnie 1 keydown + 1 keyup; Caps Lock ×2 → +2 raporty LED; raport LED po enumeracji: TAK → `caps_state_unknown` praktycznie nie wystąpi |
| 9 | Regulator rel 19/20 (`≤2 px`, ≤500 ms) | ☐ | `rel-*.json` | przy jednym monitorze tylko test kontrolny (wszystko w zasięgu abs) |

**Obserwacja:** `r 200 0` przesuwa kursor o 314 px (akceleracja Windows, wzmocnienie ~1,57). Potwierdza, że ruch względny wymaga pętli zamkniętej, a abs jej nie potrzebuje.

**Decyzje po S0** (aktualizacja `SPEC.md` §5.2 / §7.4 / §16):

- Deskryptor: wariant A (abs bez przycisków) → `testvectors/hid_descriptor.hex` (do wygenerowania w M1)
- Mapowanie abs: liniowe na cały ekran przy 1 monitorze; zachowanie przy wielu monitorach nadal otwarte
- (0,0) → (1,0) w firmware (SPEC §5.6, dopisane)
- Neutral po resume / re-enumeracja: ___
- Znaczenie `OK` akcji: bez zmian (callback dla każdego raportu)
- Raport LED po enumeracji: tak
- Regulator rel: ___
