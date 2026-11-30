Znaleziska r1-r6 są zamknięte. Ponowny przegląd wykazał:

**P1 | ARCHITECTURE.md:129** - Zmiana okna między krokami `esp_keys` nie zawsze kończy się `focus_changed`: `allow_focus_change=true` ją dopuszcza; dopisz ten wyjątek.

**P1 | ARCHITECTURE.md:143** - `ToUnicodeEx` nie weryfikuje całej sekwencji: Tab i Enter są obsługiwane osobno, a spacja dodawana po martwym klawiszu nie przechodzi tej weryfikacji; ogranicz twierdzenie do mapowanych znaków.

**P2 | ARCHITECTURE.md:109** - Cache `request_id` nie porównuje narzędzia ani argumentów. Ponowne użycie ID dla innej akcji na tym samym połączeniu zwróci stary wynik; opisz klucz cache i skutek ponownego użycia ID.

**P2 | ARCHITECTURE.md:145** - „`esp_paste` pastes those” sugeruje użycie sekwencji klawiszy z `esp_type`, choć wklejanie przyjmuje tekst niezależnie od mapowania klawiatury, także znaki odrzucane przez `esp_type`; opisz te drogi osobno.

**P2 | ARCHITECTURE.md:205** - Wskazówka dla nowego narzędzia sterującego wejściem kończy się na teście dispatchera. Symulator nie porusza kursorem ani nie modeluje faz naciśnięcia i zwolnienia wewnątrz akcji; dopisz weryfikację sprzętową, gdy zmiana dotyczy tych zachowań.

VERDICT: REJECT
