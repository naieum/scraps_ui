# Build standalone Windows x64 consumers with MinGW-w64.
param(
    [string]$Library = 'lib',
    [string]$Output = 'build'
)
$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
$LibPath = (Resolve-Path -LiteralPath $Library).Path
$BuildPath = (New-Item -ItemType Directory -Force -Path $Output).FullName
$Import = Join-Path $LibPath 'libscraps_ui_ffi.dll.a'
Copy-Item -LiteralPath (Join-Path $LibPath 'scraps_ui_ffi.dll') -Destination $BuildPath
$Common = @('-Wall', '-Wextra', '-Werror', "-I$Root/include", '-static')
foreach ($Example in 'embedded', 'document') {
    $Binary = Join-Path $BuildPath "$Example.exe"
    & gcc.exe -std=c11 @Common "$Root/ffi/tests/$Example.c" $Import -o $Binary
    if ($LASTEXITCODE -ne 0) { throw "C compilation failed for $Example" }
    & $Binary
    if ($LASTEXITCODE -ne 0) { throw "Host test failed for $Example" }
}
$Binary = Join-Path $BuildPath 'counter.exe'
& g++.exe -std=c++17 @Common "$Root/ffi/examples/counter.cpp" $Import -o $Binary
if ($LASTEXITCODE -ne 0) { throw 'C++ compilation failed' }
& $Binary (Join-Path $BuildPath 'count.ppm')
if ($LASTEXITCODE -ne 0) { throw 'C++ counter test failed' }

