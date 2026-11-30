# open_hands - instructions for agents

open_hands gives an AI agent a hardware USB mouse and keyboard: ESP32-S3 firmware (`firmware/`, C++
on ESP-IDF) plus a Windows host (`host/`, Rust) that is an MCP server and a CLI (`oh`). It is meant
to join open_tools, a shared gateway for local MCP servers; the plan is `ROADMAP.md`.

The specification is `SPEC.md`: read the sections a change touches before changing
anything, and §12 (threat model) and §15 (decision register) before arguing with a design choice.

## Product name

open_hands everywhere: the repository and docs, crates `open-hands` and `open-hands-proto`, the
binary `oh`, `OPEN_HANDS_*` environment variables, `%APPDATA%\open_hands\` (configuration),
`%LOCALAPPDATA%\open_hands\` (data and program), the MCP server name `open_hands`, the USB
strings. The MCP tools keep the `esp_*` prefix.

## Non-negotiables

- **It is the user's real desktop.** Tests may move the cursor, but click, drag and type only
  into their own windows (`tools/hil_target.py`), and use F24 where a key must be pressed. Never
  touch the user's data, windows, clipboard or audio state without restoring it.
- **Never re-arm the board for the user.** Re-arming is holding `BOOT` for 2 s, by a person.
- **The guards are the product.** Secure desktop, elevated foreground, user input and Raw Input
  interruption, max hold and the neutral sequence (SPEC §5.5, §7.3) are never weakened to make a
  test pass.
- **The frame parser takes any bytes.** Bounded buffers, no undefined behaviour; the protocol
  test vectors are generated from Rust (`UPDATE_VECTORS=1 cargo test -p open-hands-proto --test
  vectors`) and checked in both languages.
- **The audit log has no content** while `redact_text` is on: text, keys and task descriptions
  are stored as length + SHA-256.

## Specs and reviews

A non-trivial change (a tool, a protocol command, anything in the guards or the installer)
starts as a section in `SPEC.md` §16 with goal, names, steps, tests and status, and gets an
external review (e.g. Codex) before code. Review transcripts stay out of the repository
(`.specs/` is ignored); rejected findings go to the register in §15 with the reason.

## Commits

- Before a commit: `pwsh tools/ci.ps1` (clippy with `-D warnings`, host tests, C++ protocol
  tests). Hardware tests (`tools/hil_*.py`, `oh selftest`) before a release or when the change
  touches what they cover.
- Plain English, imperative subject, body says why. No AI attribution trailers.
- Branch `main`; CI (`.github/workflows/ci.yml`) must be green. A tag `v<version>` releases.

## Style

- Plain hyphen "-" instead of an em dash, in code, comments, docs and commits.
- Everything in English: code, comments and every document, SPEC and ROADMAP included.
- Docs describe the system as it is now. No project history (former names, review rounds, when
  something changed): the commit log keeps it.
- Do not tie the docs to other projects; the only family reference is open_tools (ROADMAP).
- Match the surrounding code; no abstraction with one implementation, no scaffolding for later.
  The code is not formatted with `cargo fmt`; do not run it over whole files.
