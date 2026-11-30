**P1 | ARCHITECTURE.md:81** - Slot pamięta tylko ostatnią akcję. Po zastąpieniu go akcją o innym `seq` starsza retransmisja może wykonać się ponownie; ogranicz gwarancję deduplikacji do akcji nadal obecnej w slocie.

**P2 | ARCHITECTURE.md:103** - Opis `request_id` pomija odmowy przed wykonaniem, na przykład od strażnika: lider ich nie zapamiętuje i ponowione wywołanie sprawdza je od nowa; wskaż, że cache obejmuje tylko wyniki akcji z `outcome`.

**P1 | ARCHITECTURE.md:180** - Zdanie obejmuje także `oh selftest`, który wysyła F24 do aktualnego okna i nie uruchamia `hil_target.py`; oddziel jego zachowanie od testów kierujących kliknięcia i tekst do własnego okna.

**P2 | ARCHITECTURE.md:177** - Mapa testów sprzętowych pomija `tools/leader_e2e.py` i `tools/mcp_e2e.py`, które używają płytki i sprawdzają odpowiednio elekcję lidera oraz wywołania MCP; dopisz je do tabeli.

**P2 | ARCHITECTURE.md:184** - Znalezisko r3 pozostaje otwarte: tekst wymaga najpierw planu w issue, choć `AGENTS.md` wymaga rozpoczęcia nietrywialnej zmiany od sekcji w SPEC §16 i recenzji Codexa przed kodem; podaj tę kolejność, a issue pozostaw opcjonalne.

VERDICT: REJECT


