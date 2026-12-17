# Run in a developer PowerShell with Rust for Windows x64.
param([ValidateSet("x86_64-pc-windows-msvc","x86_64-pc-windows-gnu")]
      [string]$Target = "x86_64-pc-windows-msvc")
$ErrorActionPreference = "Stop"
$PreviousFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { throw "Formatting check failed" }
    cargo test --locked --workspace --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Tests failed" }
    cargo clippy --locked --workspace --all-targets --target $Target -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "Clippy failed" }
    $Options = @($PreviousFlags,"--remap-path-prefix=$env:USERPROFILE=build") | Where-Object { $_ }
    $env:CARGO_ENCODED_RUSTFLAGS = $Options -join [char]31
    cargo build --locked --release --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Build failed" }
    Get-Item "target\$Target\release\moxim.exe"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $PreviousFlags
    Pop-Location
}
