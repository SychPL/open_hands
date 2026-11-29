- **P1 - `host/proto/src/device.rs:141`** - TRIGGER: po `BUTTONS(1)` host wysyła co sekundę `HELLO` z `wd_ms=499`; SKUTEK: odrzucone żądania odnawiają `last_rx`, więc watchdog nie zwalnia przycisku po 1500 ms; zmiana: odnawiać watchdog wyłącznie po poprawnej ramce bieżącej sesji.
- **P1 - `host/proto/src/device.rs:281`** - TRIGGER: `BUTTONS(1)` w chwili 0, regularne `PING`, a w 29. sekundzie 12-sekundowy `CLICK` prawym przyciskiem; SKUTEK: max hold nie działa podczas akcji, lewy przycisk pozostaje wciśnięty do 41. sekundy, a `CLICK` dostaje `OK` zamiast `ABORTED` z powodem 4; zmiana: sprawdzać max hold także podczas akcji i zapisywać jej przerwanie w slocie.
- **P2 - `host/proto/src/device.rs:380`** - TRIGGER: po akcji z `seq=2` następują 65534 żądania `PING` i nowa akcja; SKUTEK: `Host::next` ponownie nadaje `seq=2`, więc symulator zwraca `SEQ_REUSE` albo stary wynik `DUPLICATE`; zmiana: przy nadawaniu numeru nowej akcji pomijać `seq` ostatniej akcji sesji.

Testów nie uruchamiałem w środowisku tylko do odczytu.

VERDICT: REJECT
