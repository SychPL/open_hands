**R1 - 4/4 zamknięte dla zgłoszonych scenariuszy:** pomijanie numeru zajętego slotu przy zawinięciu `seq`, sygnał `held_input_released`, losowa nazwa pipe'a chroniona profilem oraz kontrola fizycznie przytrzymanego Ctrl przed akcją.

**R0 - F1-F16:** nie widzę niezamkniętych punktów ani konkretnego błędu w rebutalach R1-R8. Założenia o deskryptorze HID i zachowaniu USB nadal wymagają potwierdzenia w S0.

## Znaleziska

- **P2 - §5.6, §7.4, §8:** TRIGGER: po kalibracji aplikacja włącza `ClipCursor` bez zmiany geometrii monitorów, a agent wywołuje `esp_drag` z końcami w `reachable_rect`; SKUTEK: firmware naciska i puszcza przycisk bez sprawdzenia rzeczywistej pozycji kursora, więc może przeciągnąć niewłaściwy obiekt lub upuścić go w złym miejscu; kierunek: określić kontrolę pozycji przed naciśnięciem i sposób przerwania dragu przy rozbieżności.
- **P2 - §5.6, §7.3, §8:** TRIGGER: ten sam właściciel wykona `esp_button(left, down)`, a następnie `esp_click(left)`; SKUTEK: raporty `down/up` nie tworzą nowego kliknięcia, za to zwalniają wcześniej przytrzymany przycisk, mimo że wywołanie może otrzymać wynik ukończenia; kierunek: zdefiniować i walidować konflikt `CLICK` lub `DRAG` z już przytrzymanym przyciskiem.

## Uwagi do implementacji

- W S0 uczynić sprawdzonym warunkiem bramki także zastępczą reenumerację po nieudanym neutralu na USB resume; sama deklaracja tej ścieżki nie potwierdza zwolnienia klawisza w Windows.
- Do S0 przenieść minimalny test `EVENT_SYSTEM_DESKTOPSWITCH` podczas długiego dragu i promptu UAC. Obecny pełny test dopiero w M4 jest późny dla założenia bezpieczeństwa D12.
- W S0 sprawdzić fizyczny Ctrl wciśnięty *po* przytrzymaniu Ctrl przez espmouse, lecz *przed* kolejną akcją. Wpływ na wynik wpisywania wymaga pomiaru; [GetAsyncKeyState](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getasynckeystate) podaje stan klawisza, a [Raw Input](https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input) pozwala rozróżnić urządzenia.
- W M1 sprawdzić anulowanie tuż po ostatnim raporcie oraz dopuścić akcję nowej sesji dopiero po potwierdzeniu neutralu.
- Test LED/Caps Lock z S0 można przenieść do M4; enumeracja, zbocza przycisków, resume i ruch na drugim monitorze powinny pozostać bramką przed M1.

VERDICT: REJECT
