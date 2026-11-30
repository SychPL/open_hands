open_hands {version}: host `oh.exe` and ESP32-S3 firmware {version}, built from this tag by the release workflow. Check the download against `SHA256SUMS.txt`.

## Install or update

1. Unpack `open_hands-{version}.zip`.
2. **Firmware.** If the board already runs firmware 0.4.0 or newer: after step 3, run `.\oh.exe update-firmware` in the same folder and, when the LED blinks white, press `BOOT` twice quickly like a double click (once cancels). Otherwise put the board in download mode (hold `BOOT`, press `RESET`, release `BOOT`; the port 303A:1001 appears) and run the line from `firmware/flash.txt` in the `firmware` folder, with `--port COMx` added (esptool: `pip install esptool`). Then press `RESET`.
3. **Host.** Close the MCP clients, run `.\oh.exe install` in the unpacked folder (PowerShell), restart the clients.
4. Check, in the same folder: `.\oh.exe status` shows firmware {version} and `"armed": true`; `.\oh.exe selftest` (with no MCP client running) ends with `0 failed`.

## Going back

Download an earlier release from this page and repeat both steps with it. After an update, `oh install` also keeps the previous `oh.exe` as `oh.exe.old` in `%LOCALAPPDATA%\open_hands\bin`. The first open_hands release (0.3.1) has nothing earlier to go back to.

## Tested

Windows 11, one monitor, ESP32-S3-DevKitC-1. Windows 10 and several monitors (absolute positioning outside the main monitor) are not verified yet.
