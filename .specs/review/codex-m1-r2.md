Poprawki zamykają oba P1 i P2 z r1 dla wskazanych tam scenariuszy. W r2 znalazłem cztery nowe błędy:

- **P2 - [host/proto/src/device.rs:93](<C:/Projekty/espmouse/host/proto/src/device.rs:93>)** - TRIGGER: `BUTTONS(1)` w chwili 0, potem `BUTTONS(2)` po 20 s i regularne `PING`; SKUTEK: symulator zwalnia prawy przycisk po 10 s jego trzymania, choć §5.5 liczy max hold od najstarszego *nadal trzymanego* wejścia; zmiana: śledzić czas rozpoczęcia trzymania osobno dla wejść.
- **P2 - [host/proto/src/device.rs:252](<C:/Projekty/espmouse/host/proto/src/device.rs:252>)** - TRIGGER: poprawna akcja rozpoczyna się tuż przed zawinięciem licznika milisekund `u32`; SKUTEK: `now + estimated_ms` powoduje panikę w buildzie debug albo przedwczesne `OK` w release; zmiana: użyć arytmetyki czasu odpornej na zawinięcie.
- **P2 - [host/proto/src/device.rs:277](<C:/Projekty/espmouse/host/proto/src/device.rs:277>)** - TRIGGER: przytrzymanie zaczyna się tuż przed zawinięciem `u32`, po czym upływa czas watchdoga lub max hold; SKUTEK: `saturating_sub` zwraca 0 i symulator nie zwalnia wejścia zgodnie z §5.5; zmiana: obliczać upływ czasu z uwzględnieniem zawinięcia także w kontroli max hold.
- **P2 - [host/proto/src/device.rs:397](<C:/Projekty/espmouse/host/proto/src/device.rs:397>)** - TRIGGER: po akcji host wysyła odrzucony `HELLO`, pozostaje w starej sesji i po około 65 tys. `PING` nadaje nowej akcji dawny `seq`; SKUTEK: symulator zwraca `SEQ_REUSE` lub `DUPLICATE` zamiast wykonać akcję; zmiana: czyścić `last_action_seq` dopiero po potwierdzeniu nowej sesji.

To przegląd statyczny; testów nie uruchamiałem, a ich wyniki przyjmuję z opisu.

VERDICT: REJECT
