Poprawki z r2 są obecne: TWDT jest odświeżany przy każdym raporcie, podczas oczekiwania na CDC TX i po każdej ramce; `safety_task` emituje `EVT_KBD_LEDS`.

- **P1** [engine.cpp:368](/C:/Projekty/espmouse/firmware/main/engine.cpp:368) - TRIGGER: `BUTTONS(1)` kończy raport, po sprawdzeniu `alive(r)` task bezpieczeństwa wykrywa BOOT i żąda anulowania, a `exec_task` zapisuje wynik; SKUTEK: wysyła `OK` przed neutralem, więc przycisk pozostaje wciśnięty także podczas oczekiwania na CDC TX; kierunek zmiany: sprawdzać generację i zatwierdzać wynik pod jednym `g_mu`, wspólnym z `request_cancel`.
- **P2** [engine.cpp:410](/C:/Projekty/espmouse/firmware/main/engine.cpp:410) - TRIGGER: po `BUTTONS(1)` host nadal obsługuje CDC, lecz nie odbiera HID IN, i wysyła `HELLO`; SKUTEK: neutral kończy się błędem, ale firmware tworzy sesję i odpowiada `OK` bez potwierdzonego zwolnienia przycisku; kierunek zmiany: przy nieudanym `cancel_and_wait` nie potwierdzać `HELLO` statusem `OK`.

To ocena statyczna; firmware nie był uruchomiony na płytce.

VERDICT: REJECT
