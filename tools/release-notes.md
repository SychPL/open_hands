open_hands {version}: host `oh.exe` and ESP32-S3 firmware {version}, built from this tag by the release workflow. Check the download against `SHA256SUMS.txt`.

## Install or update

1. Unpack `open_hands-{version}.zip`.
2. **Firmware.** Put the board in download mode (hold `BOOT`, press `RESET`, release `BOOT`; the port 303A:1001 appears) and run the line from `firmware/flash.txt` in the `firmware` folder, with `--port COMx` added (esptool: `pip install esptool`). Then press `RESET`.
3. **Host.** Close the MCP clients, run `oh.exe install` from the unpacked folder, restart the clients.
4. Check: `oh status` shows firmware {version} and `"armed": true`; `oh selftest` (with no MCP client running) ends with `0 failed`.

## Going back

Download the previous release and repeat both steps with it. `oh install` keeps the previous `oh.exe` as `oh.exe.old` in `%LOCALAPPDATA%\open_hands\bin`.

## Tested

Windows 11, one monitor, ESP32-S3-DevKitC-1. Windows 10 and several monitors (absolute positioning outside the main monitor) are not verified yet.
