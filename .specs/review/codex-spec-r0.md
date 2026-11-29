# Codex review r0 (SPEC v0.1)

1. [BLOCKER] §5.3, §5.5, §6.2, §7.3 - dwa transporty nie maja wspolnego wlasciciela wejscia. CDC i UART moga rownoczesnie kolejkowac akcje; dowolna poprawna ramka odswieza watchdog. Zmiana: jedna sesja sterujaca, tylko jej heartbeat podtrzymuje stan, przejecie przez atomowy ABORT + release + nowa sesja.
2. [BLOCKER] §6.1-6.5, §8 - retransmisja nie daje idempotencji. Bufor 32 seq wypierany przez PING; brak stanu "w trakcie"; brak boot_id; ten sam seq z inna trescia niezdefiniowany. Zmiana: boot_id, session_id, dedupe (session, seq, hash), jedna nierozstrzygnieta akcja, outcome uncertain, DUPLICATE jako flaga.
3. [BLOCKER] §5.4-5.6, §6.5 - release_all moze przegrac wyscig z wykonawca albo z USB. Zmiana: jeden wlasciciel stanu HID, licznik generacji anulowania, raport neutralny po wznowieniu USB, blad wysylki = disarm, HIL ABORT miedzy down i up, tud_hid_ready.
4. [BLOCKER] §4, §7.3, §12 - tryb zdalny omija polityke secure desktop; zmiana pulpitu w trakcie dlugiego TYPE. Zmiana: wylaczyc zdalne akcje w v1 albo komponent na A.
5. [BLOCKER] §5.5, §12 - BOOT nie jest niezaleznym sprzetowym kill switchem; BOOT_ARMED po restarcie. Zmiana: nazwac stopem firmware, start disarmed, opisac odzyskanie.
6. [MAJOR] §5.2 - dwa raporty myszy nie tworza jednego stanu przyciskow w Windows. Zmiana: pelne bajty deskryptora, test down(abs)-move(rel)-up(abs), potwierdzic przed M1.
7. [MAJOR] §2.2, §7.4 - cel 0 px i kalibracja z 4 punktow za mocne. Zmiana: 0 px jako wynik testowy, siatka pomiarow, receipt z bledem i obszarem osiagalnym.
8. [MAJOR] §5.1-5.2, §13 - M1 zaklada niewykazany wariant composite; nieprzypiete wersje. Zmiana: spike CDC + docelowy HID przed protokolem.
9. [MAJOR] §7.3, §8 - lease niejawny nie gwarantuje wylacznosci; esp_release_all przerywa cudza akcje. Zmiana: jawny control_id dla sekwencji, lease nie wygasa w trakcie, awaryjne zwolnienie daje wlascicielowi aborted.
10. [MAJOR] §6.2, §6.5, §8 - OK i receipt mieszaja przyjecie ramki z dostarczeniem HID. Zmiana: rozdzielic stany, boot_id/session_id/generation, outcome uncertain.
11. [MAJOR] §7.3, §12 - token IPC nie chroni przed procesem tego samego uzytkownika; squatting portu. Zmiana: poprawic model zagrozen, nazwany pipe z ACL i weryfikacja serwera.
12. [MAJOR] §7.3, Q9 - fallback auto-startu bez breakaway moze zabic daemon. Zmiana: wykrywac albo Task Scheduler.
13. [MAJOR] §7.2 - reczny MCP to zbedne ryzyko. Zmiana: rmcp z przypieta wersja.
14. [MAJOR] §7.5-7.6, §8 - niejednoznaczne parametry: click x,y, esp_media bez control_id, nieaktualny zrzut z LRU, scale dla regionu, paste nadpisuje schowek. Zmiana: schematy per wariant, generacja ukladu w screenshot_id, paste opt-in z kontrola schowka.
15. [MINOR] §6.1-6.5 - brak limitu zakodowanej ramki, resynchronizacji, scislych dlugosci; wd_ms=300 vs PING 400 ms. Zmiana: tabela walidacji, drop przy zlym CRC, heartbeat < wd_ms/3.
16. [MINOR] §13 - bramka sprzetowa za pozno, zakres za szeroki. Zmiana: HIL spike najpierw; v1 = Windows, CDC, ruch/klik/klawisze, jawny lease, safety.

Q1 pomiar, abs+rel po potwierdzeniu przyciskow, bez digitizera w v1. Q2 jeden interfejs ok, HIL. Q3 regulator P, bez krzywej. Q4 rmcp. Q5 kompensacja Shiftem tylko zweryfikowana, nie przelaczac Caps. Q6 HMAC nie w v1. Q7 jawny lease. Q8 12 ms to parametr testowy, wolniejszy profil. Q9 Task Scheduler albo wykrywanie.
