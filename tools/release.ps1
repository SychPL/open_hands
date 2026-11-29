#Requires -Version 7
# Release bundle (SPEC 13 M4): dist\espmouse-<version>\ with
#   espmouse.exe, README.md         host (cargo build --release) and its manual
#   firmware\*.bin + manifest.json  firmware parts at their offsets, for ESP Web Tools
#   firmware\flash.txt              the same as an esptool command line
# and a zip next to it. The firmware is taken from firmware\build (run firmware\build.ps1 first).
#   .\tools\release.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$fwBuild = Join-Path $root 'firmware\build'
$args_ = Get-Content (Join-Path $fwBuild 'flasher_args.json') -Raw | ConvertFrom-Json

Push-Location (Join-Path $root 'host')
try { cargo build --release -p espmouse; if ($LASTEXITCODE) { throw 'cargo build failed' } }
finally { Pop-Location }

$version = (Select-String -Path (Join-Path $root 'host\espmouse\Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$fwVersion = (Select-String -Path (Join-Path $root 'firmware\main\engine.cpp') -Pattern 'kFwVersion\[3\] = \{(\d+), (\d+), (\d+)\}').Matches[0].Groups[1..3].Value -join '.'
$out = Join-Path $root "dist\espmouse-$version"
Remove-Item $out -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $out 'firmware') | Out-Null
Copy-Item (Join-Path $root 'host\target\release\espmouse.exe') $out
Copy-Item (Join-Path $root 'README.md') $out

$parts = @()
$flash = @()
foreach ($p in $args_.flash_files.PSObject.Properties | Sort-Object { [Convert]::ToInt32($_.Name, 16) }) {
  $name = Split-Path $p.Value -Leaf
  Copy-Item (Join-Path $fwBuild $p.Value) (Join-Path $out "firmware\$name")
  $parts += [ordered]@{ path = $name; offset = [Convert]::ToInt32($p.Name, 16) }
  $flash += "$($p.Name) $name"
}
$manifest = [ordered]@{
  name = 'espmouse'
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
Write-Host "host $version, firmware $fwVersion -> $zip"
