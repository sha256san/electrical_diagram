# Rust コアを WebAssembly (docs/kairozu_web.wasm) にビルドするスクリプト
$ErrorActionPreference = "Stop"

if (-not ((rustup target list --installed) -contains "wasm32-unknown-unknown")) {
    rustup target add wasm32-unknown-unknown
}

$sysroot = (rustc --print sysroot).Trim()
$mingwGcc = "$sysroot\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained\x86_64-w64-mingw32-gcc.exe"
$prevLinker = $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER
try {
    if (Test-Path $mingwGcc) {
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $mingwGcc
    }
    cargo build --lib --target wasm32-unknown-unknown --profile release-wasm
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    if ($null -eq $prevLinker) {
        Remove-Item Env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $prevLinker
    }
}

$docsDir = Join-Path $PSScriptRoot "docs"
New-Item -ItemType Directory -Force $docsDir | Out-Null
Copy-Item (Join-Path $PSScriptRoot "target\wasm32-unknown-unknown\release-wasm\kairozu.wasm") (Join-Path $docsDir "kairozu_web.wasm") -Force
Write-Host "Built docs/kairozu_web.wasm ($([math]::Round((Get-Item (Join-Path $docsDir 'kairozu_web.wasm')).Length / 1KB, 1)) KB)"
