#Requires -Version 7
# Release bundle (SPEC 13 M4, ROADMAP M6): dist\open_hands-<version>\ with
#   oh.exe, README.md, LICENSE-*, SECURITY.md   host (cargo build --release) and its manual
#   firmware\*.bin + manifest.json  firmware parts at their offsets, for ESP Web Tools
#   firmware\flash.txt              the same as an esptool command line
# and a zip next to it, with dist\SHA256SUMS.txt. The firmware is taken from firmware\build (run
# firmware\build.ps1 first, or the CI artifact). Host and firmware versions must match (and the
# tag, when given: the release workflow passes it).
#   .\tools\release.ps1 [-Tag v0.3.1]
param([string]$Tag)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$fwBuild = Join-Path $root 'firmware\build'
$args_ = Get-Content (Join-Path $fwBuild 'flasher_args.json') -Raw | ConvertFrom-Json

Push-Location (Join-Path $root 'host')
try { cargo build --release -p open-hands; if ($LASTEXITCODE) { throw 'cargo build failed' } }
finally { Pop-Location }

$version = (Select-String -Path (Join-Path $root 'host\open-hands\Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$fwVersion = (Select-String -Path (Join-Path $root 'firmware\main\engine.cpp') -Pattern 'kFwVersion\[3\] = \{(\d+), (\d+), (\d+)\}').Matches[0].Groups[1..3].Value -join '.'
if ($version -ne $fwVersion) { throw "host $version and firmware $fwVersion differ" }
# the built image must be this version (a stale build would ship under the new number):
# esp_app_desc_t.version, 32 bytes at 0x30 of the app image (PROJECT_VER, firmware/CMakeLists.txt)
$app = [IO.File]::ReadAllBytes((Join-Path $fwBuild 'open_hands.bin'))
$built = [Text.Encoding]::ASCII.GetString($app, 0x30, 32).TrimEnd([char]0)
if ($built -ne $fwVersion) { throw "firmware\build\open_hands.bin is version '$built', not ${fwVersion}: rebuild it" }
if ($Tag -and $Tag -ne "v$version") { throw "tag $Tag does not match version $version" }
$out = Join-Path $root "dist\open_hands-$version"
Remove-Item $out -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $out 'firmware') | Out-Null
Copy-Item (Join-Path $root 'host\target\release\oh.exe') $out
foreach ($f in 'README.md', 'LICENSE-MIT', 'LICENSE-APACHE', 'SECURITY.md') { Copy-Item (Join-Path $root $f) $out }

$parts = @()
$flash = @()
foreach ($p in $args_.flash_files.PSObject.Properties | Sort-Object { [Convert]::ToInt32($_.Name, 16) }) {
  $name = Split-Path $p.Value -Leaf
  Copy-Item (Join-Path $fwBuild $p.Value) (Join-Path $out "firmware\$name")
  $parts += [ordered]@{ path = $name; offset = [Convert]::ToInt32($p.Name, 16) }
  $flash += "$($p.Name) $name"
}
# OTA needs otadata in the first flash (SPEC 16 M12): without it the board would not boot ota_0
if (-not ($parts | Where-Object { $_.path -eq 'ota_data_initial.bin' -and $_.offset -eq 0xD000 })) { throw 'ota_data_initial.bin at 0xd000 missing from flasher_args.json' }
$manifest = [ordered]@{
  name = 'open_hands'
  version = $fwVersion
  new_install_prompt_erase = $true
  builds = @([ordered]@{ chipFamily = 'ESP32-S3'; parts = $parts })
}
$manifest | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $out 'firmware\manifest.json') -Encoding utf8
$s = $args_.flash_settings
"esptool --chip esp32s3 write-flash --flash-mode $($s.flash_mode) --flash-size $($s.flash_size) --flash-freq $($s.flash_freq) $($flash -join ' ')" |
  Set-Content (Join-Path $out 'firmware\flash.txt') -Encoding utf8

$zip = "$out.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path "$out\*" -DestinationPath $zip
"$((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower())  $(Split-Path $zip -Leaf)" | Set-Content (Join-Path $root 'dist\SHA256SUMS.txt') -Encoding ascii
Write-Host "host $version, firmware $fwVersion -> $zip"
