# Run in a developer PowerShell with Visual Studio or MinGW-w64.
param([ValidateSet("x86_64-pc-windows-msvc","x86_64-pc-windows-gnu")]
      [string]$Target = "x86_64-pc-windows-msvc", [switch]$Test)
$ErrorActionPreference = "Stop"
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    python scripts/render_guide.py
    if ($LASTEXITCODE -ne 0) { throw "Could not render the guide" }
    $Options = @("docs/pt-BR/guide/main.rs", "--edition", "2024", "--target", $Target,
                "-C", "opt-level=s", "-C", "strip=symbols", "--remap-path-prefix=$env:USERPROFILE=build")
    $OutputFile = "dist/GuiaMoxim.exe"
    if ($Test) {
        $Options += @("--cfg", "guia_teste")
        $OutputFile = "dist/Guia-Teste.exe"
    }
    if ($Target -eq "x86_64-pc-windows-msvc") {
        $ResourceFile = "dist\guia.res"
        rc.exe /nologo /fo $ResourceFile "dist\guia\guia.rc"
    } else {
        $ResourceFile = "dist\guia.o"
        windres.exe -i "dist\guia\guia.rc" -O coff -o $ResourceFile
    }
    if ($LASTEXITCODE -ne 0) { throw "Could not compile guide resources" }
    $Options += @("-C", "link-arg=$((Resolve-Path -LiteralPath $ResourceFile).Path)", "-o", $OutputFile)
    rustc @Options
    if ($LASTEXITCODE -ne 0) { throw "Could not build the guide" }
    Get-Item -LiteralPath $OutputFile
} finally {
    Pop-Location
}
