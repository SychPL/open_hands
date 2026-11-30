- **P2 | host/open-hands/src/dispatch.rs:1254** - TRIGGER: `OTA_ABORT` nie dostaje `OK`, a stare połączenie nadal ma klon `Device` używany przez równoległe wywołanie lub wątki portu; SKUTEK: `self.dev = None` usuwa wpis z pamięci hosta, ale nie gwarantuje spadku DTR przed zdjęciem `firmware_updating`, więc host może zgłosić anulowanie, gdy płytka nadal czeka na gest; ZMIANA: jawnie opuść DTR i potwierdź zakończenie sesji przed zdjęciem blokady, także gdy opuszczenie DTR zawiedzie. Dodaj test braku odpowiedzi na `OTA_ABORT` przy utrzymanym klonie portu.

Pozostałe znaleziska r3 są zamknięte: bramka dopuszcza neutralne sprawdzenie hosta, a `RELEASE_ALL` i sekwencja neutralna działają poza nią. Nie stwierdziłem odwrócenia kolejności blokad `S` i `ota`. To recenzja statyczna; plików nie zmieniałem.

VERDICT: REJECT
