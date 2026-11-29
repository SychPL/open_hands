Poprawki z r1 są obecne w kodzie: epoka USB, wynik neutralu, kontrola sesji pod `g_mu`, `exchange(false)` i kontrola anulowania po ostatnim raporcie. Dalszy audyt statyczny wykazał:

- **P1** [engine.cpp:283](/C:/Projekty/espmouse/firmware/main/engine.cpp:283) - TRIGGER: poprawny `DRAG` z `steps=1000` i `duration_ms=0`, przy obsłudze raportów HID co około 2 ms; SKUTEK: pętla trwa ponad 1 s bez odświeżenia TWDT, więc firmware resetuje się podczas przeciągania; kierunek zmiany: odświeżać TWDT także przy zerowym odstępie między krokami.
- **P1** [usb_hid.cpp:243](/C:/Projekty/espmouse/firmware/main/usb_hid.cpp:243) - TRIGGER: CDC IN przestaje odbierać, bufor TX się zapełnia, a host wysyła sześć `PING` w jednym porcjowanym odczycie; SKUTEK: sześć zapisów po około 200 ms zatrzymuje `rx_task` bez odświeżenia TWDT i powoduje reset; kierunek zmiany: odświeżać TWDT podczas oczekiwania na TX oraz między obsługiwanymi ramkami.
- **P2** [usb_hid.cpp:191](/C:/Projekty/espmouse/firmware/main/usb_hid.cpp:191) - TRIGGER: Windows zmienia Caps Lock i przesyła raport LED; SKUTEK: `STATUS` widzi nową wartość, ale wymagane `EVT_KBD_LEDS` nigdy nie jest wysyłane, więc host śledzący zmiany przez zdarzenia zachowuje nieaktualny stan; kierunek zmiany: przekazać zmianę LED z callbacku do taska wysyłającego zdarzenia.

To ocena statyczna - firmware nie był uruchomiony na płytce.

VERDICT: REJECT
