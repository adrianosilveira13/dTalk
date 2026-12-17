# Exercise an actual upgrade under the isolated NSIS test identity.
# Use only test installers built by this checkout and a disposable Windows test account.
param(
    [Parameter(Mandatory=$true)][string]$Folder,
    [string]$From = "1.3.0",
    [switch]$Restart
)
$ErrorActionPreference = "Stop"
$Folder = (Resolve-Path -LiteralPath $Folder).Path
if ($From -notmatch '^\d+\.\d+\.\d+$') { throw "Expected a numeric base version" }
$Product = "FluxoValidacaoInstalador"
$Install = Join-Path $env:LOCALAPPDATA "Programs\$Product"
$Registry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$Product"
$Menu = [Environment]::GetFolderPath("Programs")
$Uninstall = Join-Path $Install "Desinstalar.exe"
$Test = Join-Path $Folder "lib-tests.exe"
$Setup = Join-Path $Folder "Fluxo-Teste-Instalador.exe"
$Base = Join-Path $Folder "$From\Fluxo-Teste-Instalador.exe"
$Marker = Join-Path $Install "retained.txt"
$Token = [Guid]::NewGuid().ToString()
$Staging = Join-Path $Folder "staging-$Token"
$Meta = (Get-Content -LiteralPath (Join-Path $Folder "windows-x64.json") -Raw | ConvertFrom-Json).signed | ConvertFrom-Json
if ($Meta.product -ne "org.example.dtalk.fixture" -or $Meta.repository -ne "test/fixture" -or
    $Meta.version -notmatch '^\d+\.\d+\.\d+$' -or [Version]$Meta.version -le [Version]$From -or
    $Meta.sha256 -ne (Get-FileHash -LiteralPath $Setup -Algorithm SHA256).Hash) {
    throw "Expected an isolated, newer fixture matching the test setup"
}
$Targets = @($Install, $Registry, "$Menu\$Product.lnk", "$Menu\Guia-$Product.lnk")
foreach ($Path in $Targets) {
    if (Test-Path -LiteralPath $Path) { throw "The installer test identity is already in use" }
}
function Invoke-TestSetup([string]$File, [int]$Expected) {
    $Process = Start-Process -FilePath $File -WorkingDirectory $Folder -ArgumentList "/S" -PassThru -Wait
    if ($Process.ExitCode -ne $Expected) { throw "Installer returned $($Process.ExitCode), expected $Expected" }
}
function Get-TestClient {
    Get-Process -Name Fluxo -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq (Join-Path $Install "Fluxo.exe") } |
        Select-Object -First 1
}
function Close-TestClient($Client) {
    if ($Client -and !$Client.HasExited) {
        [void]$Client.WaitForInputIdle(10000)
        $Client.Refresh()
        if (!$Client.Responding -or !$Client.CloseMainWindow() -or !$Client.WaitForExit(20000)) {
            throw "The restarted test client did not exit normally"
        }
    }
}
function Assert-InstalledBuild([string]$Version, [string]$Directory) {
    $State = Get-ItemProperty -LiteralPath $Registry
    if ($State.DisplayVersion -ne $Version -or $State.InstallLocation -ne $Install) {
        throw "Unexpected installed version or installation path"
    }
    $Zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $Directory "Fluxo-Windows-$Version-x64.zip"))
    try {
        foreach ($Name in @("Fluxo.exe", "GuiaFluxo.exe", "ffmpeg.exe")) {
            $Stream = $Zip.GetEntry("Fluxo/$Name").Open()
            try { $Expected = (Get-FileHash -InputStream $Stream -Algorithm SHA256).Hash }
            finally { $Stream.Dispose() }
            $Actual = (Get-FileHash -LiteralPath (Join-Path $Install $Name) -Algorithm SHA256).Hash
            if ($Expected -ne $Actual) { throw "Incorrect contents for $Name" }
        }
    } finally { $Zip.Dispose() }
    if ((Get-Content -LiteralPath $Marker) -ne $Token) { throw "The local sentinel changed" }
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
try {
    Invoke-TestSetup $Base 0
    if ((Get-ItemProperty -LiteralPath $Registry).InstallLocation -ne $Install) {
        throw "The disposable installer did not register the expected directory"
    }
    Set-Content -LiteralPath $Marker -Value $Token -Encoding Ascii
    Assert-InstalledBuild $From (Join-Path $Folder $From)
    Write-Output "PASS: established isolated installation $From"
    $Locked = [IO.File]::Open((Join-Path $Install "GuiaFluxo.exe"), "Open", "Read", "Read")
    try { Invoke-TestSetup $Setup 32 } finally { $Locked.Dispose() }
    Assert-InstalledBuild $From (Join-Path $Folder $From)
    Write-Output "PASS: a locked guide left the existing build intact"
    $env:DTALK_TEST_DIRECTORY = $Folder
    $env:DTALK_TEST_STAGING = "staging-$Token"
    $env:DTALK_TEST_FROM = $From
    $env:DTALK_TEST_RESTART = if ($Restart) { "1" } else { "0" }
    # Capture the test process exit code even on Windows PowerShell 5.1. Start-Process
    # without -Wait can lose it, while -Wait also waits for the restarted GUI.
    $Start = New-Object System.Diagnostics.ProcessStartInfo
    $Start.FileName = $Test
    $Start.WorkingDirectory = $Folder
    $Start.UseShellExecute = $false
    $Start.Arguments = "--ignored --exact updates::tests::windows_installer_handoff --test-threads=1"
    $Process = [System.Diagnostics.Process]::Start($Start)
    if (!$Process.WaitForExit(90000) -or $Process.ExitCode -ne 0) { throw "The signed handoff test failed" }
    $End = [DateTime]::UtcNow.AddSeconds(60)
    while ((Get-ItemProperty -LiteralPath $Registry).DisplayVersion -ne $Meta.version) {
        if ([DateTime]::UtcNow -ge $End) { throw "Timed out waiting for the upgrade" }
        Start-Sleep -Milliseconds 300
    }
    # NSIS registers the version before it launches the new client and releases its mutex.
    while (Get-Process -Name setup -ErrorAction SilentlyContinue |
           Where-Object { $_.Path -eq (Join-Path $Staging "setup.exe") }) {
        if ([DateTime]::UtcNow -ge $End) { throw "Timed out waiting for NSIS" }
        Start-Sleep -Milliseconds 300
    }
    if ($Restart) {
        $End = [DateTime]::UtcNow.AddSeconds(25)
        do {
            $Client = Get-TestClient
            if ([DateTime]::UtcNow -ge $End) { throw "The new test build did not restart" }
            Start-Sleep -Milliseconds 200
        } until ($Client -and $Client.MainWindowHandle -ne 0)
        Close-TestClient $Client
        if ($Client.ExitCode -gt 0) { throw "Unexpected client exit code" }
        Write-Output "PASS: the updated client restarted in a separate profile and exited normally"
    } else {
        if (Get-TestClient) { throw "The update reopened a client without a restart request" }
        Write-Output "PASS: the update left the client closed"
    }
    Assert-InstalledBuild $Meta.version $Folder
    Write-Output "PASS: signed HTTPS handoff $From -> $($Meta.version), verified client, guide, codec and user file"
} finally {
    $env:DTALK_TEST_DIRECTORY = $null
    $env:DTALK_TEST_STAGING = $null
    $env:DTALK_TEST_FROM = $null
    $env:DTALK_TEST_RESTART = $null
    Close-TestClient (Get-TestClient)
    if ((Test-Path -LiteralPath $Uninstall) -and (Test-Path -LiteralPath $Registry) -and
        (Get-ItemProperty -LiteralPath $Registry).InstallLocation -eq $Install) {
        Invoke-TestSetup $Uninstall 0
    }
    if (!(Test-Path -LiteralPath $Registry) -and (Test-Path -LiteralPath $Marker) -and
        (Get-Content -LiteralPath $Marker) -eq $Token) {
        $RestartProfile = Join-Path $Install "RestartProfile"
        if ($Restart -and (Test-Path -LiteralPath $RestartProfile)) {
            Remove-Item -LiteralPath $RestartProfile -Recurse -Force
        }
        Remove-Item -LiteralPath $Marker
        [IO.Directory]::Delete($Install, $false)
    }
    if (Test-Path -LiteralPath $Staging) {
        Remove-Item -LiteralPath $Staging -Recurse -Force
    }
}
foreach ($Path in $Targets) {
    if (Test-Path -LiteralPath $Path) { throw "Disposable installation left a test resource" }
}
Write-Output "PASS: disposable installation removed"
