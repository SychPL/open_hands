Cztery P2 z r2 są zamknięte. Znalazłem dwa nowe błędy symulatora:

- **P2 - `host/proto/src/device.rs:256`** - TRIGGER: `CLICK(button=1, hold_ms=2000)` w chwili 0, potem `STATUS` po 100 ms; SKUTEK: symulator zwraca `buttons=0`, choć zgodny firmware trzyma wtedy przycisk; zmiana: odwzorować fazy `down` i `up` akcji w stanie HID.
- **P2 - `host/proto/src/device.rs:279`** - TRIGGER: `HELLO(wd_ms=1500)`, `CLICK(count=3, hold_ms=2000, gap_ms=2000)` bez `PING`, następnie `tick(12000)`; SKUTEK: symulator zwraca `OK`, choć watchdog firmware przerwałby akcję około 1500 ms z `ABORTED` (reason 3); zmiana: przy skoku czasu rozstrzygać terminy watchdoga i zakończenia akcji w kolejności ich wystąpienia.

To przegląd statyczny; podanych wyników testów nie uruchamiałem ponownie.

VERDICT: REJECT
