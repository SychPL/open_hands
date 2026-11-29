#Requires -Version 7
# Builds and runs the protocol host test with MSVC + AddressSanitizer.
# Linux/macOS/CI: run_tests.sh (g++ or clang++).
$ErrorActionPreference = 'Stop'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'MSVC (Visual Studio Build Tools with C++) not found' }
$vcvars = Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat'
$env:PATH = "$(Split-Path $vswhere);$env:PATH"  # vcvars64.bat calls vswhere itself

$comp = Split-Path $PSScriptRoot -Parent
$root = Resolve-Path (Join-Path $comp '..\..\..')
$out = Join-Path $PSScriptRoot 'build'
New-Item -ItemType Directory -Force $out | Out-Null

$cl = "cl /nologo /std:c++17 /W4 /WX /EHsc /Zi /fsanitize=address " +
      "/I`"$comp\include`" /I`"$root\testvectors`" " +
      "`"$comp\src\protocol.cpp`" `"$PSScriptRoot\test_protocol.cpp`" " +
      "/Fo`"$out\\`" /Fd`"$out\\`" /Fe`"$out\test_protocol.exe`""
# run inside the same cmd so the ASan runtime from vcvars is on PATH
cmd /c "`"$vcvars`" >nul && $cl && `"$out\test_protocol.exe`""
exit $LASTEXITCODE
