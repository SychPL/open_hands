# Contributing

Issues and pull requests are welcome. Security problems: see [SECURITY.md](SECURITY.md), not a
public issue.

## Build and test

- Host (Windows, Rust stable): `cd host && cargo build`. All checks CI runs on Windows:
  `pwsh tools/ci.ps1`. The dispatcher tests run on the firmware simulator but read the real
  desktop, so do not hold a mouse button while they run.
- Firmware: `firmware\build.ps1` with the ESP-IDF that PlatformIO installs, or `idf.py build` in
  `firmware/` with ESP-IDF 6.1 (CI uses the `espressif/idf:v6.1` image).
- Hardware tests need the board and a desktop you do not touch for a few minutes; they click and
  type only into their own window. See "Development" in the [README](README.md).

## Changes

- Read the part of [SPEC.md](SPEC.md) (in Polish) that your change touches. A change to a tool,
  the protocol, the guards or the installer updates the spec in the same pull request.
- New behaviour comes with a test that fails without it. Protocol changes regenerate the test
  vectors: `UPDATE_VECTORS=1 cargo test -p open-hands-proto --test vectors`.
- Commit messages in plain English, imperative subject. No em dashes, plain hyphens.

By contributing you agree that your work is licensed under MIT OR Apache-2.0, as the project.
