# Windows (GNU/LLVM toolchain) 環境で llvm-rc / llvm-ar から windres / ar シムを自動用意して起動するスクリプト
$ErrorActionPreference = "Stop"
$shimDir = Join-Path $PSScriptRoot ".cargo\tools"
if (-not (Test-Path $shimDir)) {
    New-Item -ItemType Directory -Force $shimDir | Out-Null
}

$llvmRc = Get-Command llvm-rc -ErrorAction SilentlyContinue
if ($llvmRc -and -not (Get-Command windres -ErrorAction SilentlyContinue)) {
    Copy-Item $llvmRc.Source (Join-Path $shimDir "windres.exe") -Force
}

$llvmAr = Get-Command llvm-ar -ErrorAction SilentlyContinue
if ($llvmAr -and -not (Get-Command ar -ErrorAction SilentlyContinue)) {
    Copy-Item $llvmAr.Source (Join-Path $shimDir "ar.exe") -Force
}

$env:PATH = "$shimDir;$env:PATH"
cargo run @args
