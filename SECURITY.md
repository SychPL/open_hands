# Security

open_hands gives an AI agent a hardware mouse and keyboard that Windows treats as physical
input, so security bugs here are serious.

## Reporting

Please report vulnerabilities privately through the repository's private vulnerability reporting
(Security tab, "Report a vulnerability"), not in a public issue. Include the version or commit
(host and firmware), steps to reproduce and the impact you see. Never include screenshots or
typed text that contain your own data; redact them.

## In scope

- A guard that does not hold: an action that runs on the secure desktop (UAC, lock screen) or over
  an elevated window while the policy forbids it, input that continues after the user moved the
  mouse or keyboard, a button or key left held after an abort, a reset or a lost USB link.
- Another Windows account reaching the leader's named pipe or the device through it.
- The firmware frame parser: a byte sequence that crashes, hangs or corrupts the firmware.
- Text that reaches the audit log or other files although `redact_text` is on.
- `esp_paste` pasting content other than the agent's text, or leaving the clipboard in history or
  cloud sync.
- `oh install` / `uninstall` damaging or overwriting MCP client configuration it does not own.

## Out of scope

The threat model is in [SPEC.md](SPEC.md), section 12 (in Polish). In short:

- Other processes of the same Windows user: they are trusted. They can open the COM port and send
  input directly, which is the residual risk described in the README.
- Physical access to the device or the PC, malicious firmware, attacks at the USB level and bot
  detection.
- Prompt injection from content on screen: that is the agent's problem; the guards limit the
  damage but do not judge what the agent wants to do.
- A device plugged into someone else's computer: a HID keyboard is BadUSB by definition.
