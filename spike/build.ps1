#Requires -Version 7
# Build / flash the S0 spike firmware using the ESP-IDF 6.1 that PlatformIO installed
# in %USERPROFILE%\.platformio (no separate ESP-IDF install needed).
#   .\build.ps1                       build variant A
#   .\build.ps1 -Variant B            build variant B (abs collection with constant buttons)
#   .\build.ps1 -Port COM5 -Flash     build + flash through the DevKitC "UART" port
# UART log: python -m serial.tools.miniterm COM5 115200
# Calls CMake/Ninja directly, the way PlatformIO does: the PlatformIO venv lacks the
# PyYAML that idf.py needs, while the CMake build and the component manager work.
param(
  [ValidateSet('A', 'B')][string]$Variant = 'A',
  [string]$Port,
  [switch]$Flash
)
$ErrorActionPreference = 'Stop'

$pio = Join-Path $env:USERPROFILE '.platformio'
$pkg = Join-Path $pio 'packages'
$venv = Get-ChildItem (Join-Path $pio 'penv') -Directory -Filter '.espidf-*' | Sort-Object Name | Select-Object -Last 1
if (-not $venv) { throw "No PlatformIO ESP-IDF venv in $pio\penv (build any ESP-IDF project in PlatformIO once)." }
$python = Join-Path $venv.FullName 'Scripts\python.exe'
$esptool = Join-Path $pkg 'tool-esptool\esptool.exe'

$env:IDF_PATH = Join-Path $pkg 'framework-espidf'
$env:IDF_PYTHON_ENV_PATH = $venv.FullName
$env:ESPMOUSE_ESPTOOL_DIR = Join-Path $pkg 'tool-esptool'
$env:ESP_ROM_ELF_DIR = Join-Path $pkg 'tool-esp-rom-elfs'  # only for the generated gdbinit
$env:ESPTOOL_WRAPPER = Join-Path $PSScriptRoot '..\tools\esptool_wrapper.py'
$env:PATH = @(
  (Join-Path $venv.FullName 'Scripts'),
  (Join-Path $pkg 'toolchain-xtensa-esp-elf\bin'),
  (Join-Path $pkg 'tool-cmake\bin'),
  (Join-Path $pkg 'tool-ninja'),
  $env:PATH
) -join ';'

$fw = Join-Path $PSScriptRoot 'firmware'
$build = Join-Path $fw "build_$($Variant.ToLower())"
$defaults = (Join-Path $fw 'sdkconfig.defaults')
if ($Variant -eq 'B') { $defaults += ';' + (Join-Path $fw 'sdkconfig.variant_b') }

if (-not (Test-Path (Join-Path $build 'build.ninja'))) {
  # PYTHON_DEPS_CHECKED: skip the idf_tools.py constraint check (PlatformIO does the same)
  cmake -G Ninja -S $fw -B $build "-DPYTHON=$python" -DPYTHON_DEPS_CHECKED=1 -DIDF_TARGET=esp32s3 `
    "-DSDKCONFIG=$build\sdkconfig" "-DSDKCONFIG_DEFAULTS=$defaults"
  if ($LASTEXITCODE) { exit $LASTEXITCODE }
}
cmake --build $build
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Write-Host "Firmware: $build\espmouse_spike.bin (wariant $Variant)"

if ($Flash) {
  if (-not $Port) { throw 'Podaj -Port COMx (port "UART" płytki DevKitC).' }
  Push-Location $build
  try { & $esptool --chip esp32s3 -p $Port -b 460800 write-flash '@flash_args' }
  finally { Pop-Location }
  exit $LASTEXITCODE
}
