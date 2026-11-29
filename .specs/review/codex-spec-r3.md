**P2 z r2: 2/2 zamknięte.** Host sprawdza pozycję przed naciśnięciem i przed puszczeniem przycisku w `esp_drag`; klik i drag przyciskiem już przytrzymanym są odrzucane. Spośród F1-F16 z r0 otwarty pozostaje tylko F2 w poniższym scenariuszu. Dla pozostałych nie znalazłem niezamkniętej luki ani konkretnego błędu w rebutalach §15.

## Znaleziska

- **P2 - §5.5, §6.2, §6.5 (F2/R5):** TRIGGER: USB przechodzi w suspend podczas akcji, firmware czyści slot, a po wznowieniu host z nadal ważną sesją retransmituje akcję bez otrzymanej odpowiedzi; SKUTEK: ta sama akcja może wykonać się ponownie lub od początku; kierunek: przy czyszczeniu slotu unieważniać sesję albo zachować deduplikację do nowego `HELLO`. [Dokumentacja Windows potwierdza obsługę suspend przez Usbser.sys](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/usb-driver-installation-based-on-compatible-ids); zachowanie DTR i otwartego portu w tym przebiegu wymaga pomiaru w S0.

- **P2 - §7.3 (D12):** TRIGGER: użytkownik trzyma fizyczny `Ctrl` przed `esp_type` w oknie o podwyższonych uprawnieniach, a [`GetAsyncKeyState` zwraca 0 z powodu UIPI](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getasynckeystate); SKUTEK: strażnik uznaje klawisz za zwolniony, więc litery mogą uruchomić skróty; kierunek: nie uznawać wyniku 0 za wystarczający dowód braku fizycznego wejścia, gdy odczyt może być zablokowany.

## Uwagi do implementacji

- W S0 sprawdzić suspend i wznowienie z otwartym COM, zachowanie DTR oraz retransmisję akcji bez odpowiedzi. To rozstrzyga osiągalność pierwszego znaleziska na docelowych Windows 10/11.
- W S0 sprawdzić strażnika z fizycznie trzymanym `Ctrl` i oknem administratora na pierwszym planie. Dokumentacja wskazuje możliwą porażkę API, lecz jej wystąpienia w tej konfiguracji nie potwierdziłem pomiarem.
- Do bramki S0 dodać rzeczywiste `keydown`/`keyup` z raportu ID 3. Sama enumeracja HID nie potwierdza działania klawiatury.
- W M1 przetestować utratę odpowiedzi i czyszczenie slotu przy suspend. W M3 przenieść minimalne `keymap.rs` do prac nad `esp_keys`, które plan obecnie umieszcza przed M4.
- Fallback Caps Lock przez `GetKeyState` sprawdzić przed wydaniem: [stan tej funkcji zależy od komunikatów odczytanych przez jej wątek](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getkeystate), więc wynik w tle może być nieaktualny. S0 powinno ustalić, czy Windows zawsze wysyła początkowy raport LED.

VERDICT: REJECT
