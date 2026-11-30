#Requires -Version 7
# Build / flash the open_hands firmware with the ESP-IDF that PlatformIO installed in
# %USERPROFILE%\.platformio (CMake + Ninja directly: the PlatformIO venv has no PyYAML
# for idf.py, while the CMake build and the component manager work).
#   .\build.ps1                     build
#   .\build.ps1 -Port COM12 -Flash  build + flash. Once open_hands owns the USB port, flashing
#                                   needs download mode: hold BOOT, press RESET, use the
#                                   port that appears (303A:1001).
param(
  [string]$Port,
  [switch]$Flash,
  [switch]$Clean
)
$ErrorActionPreference = 'Stop'

$pio = Join-Path $env:USERPROFILE '.platformio'
$pkg = Join-Path $pio 'packages'
$venv = Get-ChildItem (Join-Path $pio 'penv') -Directory -Filter '.espidf-*' | Sort-Object Name | Select-Object -Last 1
if (-not $venv) { throw "No PlatformIO ESP-IDF venv in $pio\penv" }
$python = Join-Path $venv.FullName 'Scripts\python.exe'
$esptool = Join-Path $pkg 'tool-esptool\esptool.exe'

$env:IDF_PATH = Join-Path $pkg 'framework-espidf'
$env:IDF_PYTHON_ENV_PATH = $venv.FullName
$env:OPEN_HANDS_ESPTOOL_DIR = Join-Path $pkg 'tool-esptool'
$env:ESP_ROM_ELF_DIR = Join-Path $pkg 'tool-esp-rom-elfs'  # only for the generated gdbinit
$env:ESPTOOL_WRAPPER = Join-Path $PSScriptRoot '..\tools\esptool_wrapper.py'
$env:PATH = @(
  (Join-Path $venv.FullName 'Scripts'),
  (Join-Path $pkg 'toolchain-xtensa-esp-elf\bin'),
  (Join-Path $pkg 'tool-cmake\bin'),
  (Join-Path $pkg 'tool-ninja'),
  $env:PATH
) -join ';'

$build = Join-Path $PSScriptRoot 'build'
if ($Clean -and (Test-Path $build)) { Remove-Item -Recurse -Force $build }
if (-not (Test-Path (Join-Path $build 'build.ninja'))) {
  cmake -G Ninja -S $PSScriptRoot -B $build "-DPYTHON=$python" -DPYTHON_DEPS_CHECKED=1 -DIDF_TARGET=esp32s3 `
    "-DSDKCONFIG=$build\sdkconfig" "-DSDKCONFIG_DEFAULTS=$(Join-Path $PSScriptRoot 'sdkconfig.defaults')"
  if ($LASTEXITCODE) { exit $LASTEXITCODE }
}
cmake --build $build
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Write-Host "Firmware: $build\open_hands.bin"

if ($Flash) {
  if (-not $Port) { throw 'Podaj -Port COMx' }
  Push-Location $build
  # watchdog reset: an RTS reset over native USB would leave the chip in download mode
  try { & $esptool --chip esp32s3 -p $Port -b 460800 --after watchdog-reset write-flash '@flash_args' }
  finally { Pop-Location }
  exit $LASTEXITCODE
}
