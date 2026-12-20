# Exercise an actual upgrade under the isolated NSIS test identity.
# Use only test installers built by this checkout and a disposable Windows test account.
param(
    [Parameter(Mandatory=$true)][string]$Folder,
    [string]$From = "1.20.0",
    [switch]$Restart
)
$ErrorActionPreference = "Stop"
$Folder = (Resolve-Path -LiteralPath $Folder).Path
if ($From -notmatch '^\d+\.\d+\.\d+$') { throw "Expected a numeric base version" }
$Product = "MangaValidacaoInstalador"
$Previous = if (Test-Path -LiteralPath "$Folder\$From\Fluxo-Teste-Instalador.exe") { "Fluxo" }
    elseif (Test-Path -LiteralPath "$Folder\$From\Moxim-Teste-Instalador.exe") { "Moxim" }
    else { "Manga" }
$PreviousId = "$($Previous)ValidacaoInstalador"
$Install = Join-Path $env:LOCALAPPDATA "Programs\$PreviousId"
$PreviousRegistry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$PreviousId"
$Registry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$Product"
$Menu = [Environment]::GetFolderPath("Programs")
$Uninstall = Join-Path $Install "Desinstalar.exe"
$Test = Join-Path $Folder "lib-tests.exe"
$Setup = Join-Path $Folder "Manga-Teste-Instalador.exe"
$Base = Join-Path $Folder "$From\$Previous-Teste-Instalador.exe"
$Marker = Join-Path $Install "retained.txt"
$Token = [Guid]::NewGuid().ToString()
$Staging = Join-Path $Folder "staging-$Token"
$Meta = (Get-Content -LiteralPath (Join-Path $Folder "windows-x64.json") -Raw | ConvertFrom-Json).signed | ConvertFrom-Json
if ($Meta.product -ne "org.example.dtalk.fixture" -or $Meta.repository -ne "test/fixture" -or
    $Meta.version -notmatch '^\d+\.\d+\.\d+$' -or [Version]$Meta.version -le [Version]$From -or
    $Meta.sha256 -ne (Get-FileHash -LiteralPath $Setup -Algorithm SHA256).Hash) {
    throw "Expected an isolated, newer fixture matching the test setup"
}
$Targets = @($Install, $Registry, "$Menu\$Product.lnk", "$Menu\Guia-$Product.lnk",
    "$env:LOCALAPPDATA\Programs\$Product", $PreviousRegistry, "$Menu\$PreviousId.lnk", "$Menu\Guia-$PreviousId.lnk")
foreach ($Path in $Targets) {
    if (Test-Path -LiteralPath $Path) { throw "The installer test identity is already in use" }
}
function Invoke-TestSetup([string]$File, [int]$Expected) {
    $Process = Start-Process -FilePath $File -WorkingDirectory $Folder -ArgumentList "/S" -PassThru -Wait
    if ($Process.ExitCode -ne $Expected) { throw "Installer returned $($Process.ExitCode), expected $Expected" }
}
function Get-TestClient {
    Get-Process -Name Manga -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq (Join-Path $Install "Manga.exe") } |
        Select-Object -First 1
}
# WM_CLOSE now keeps the desktop running. Invoke its explicit tray Quit command.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class MangaExit {
    [DllImport("user32.dll")]
    public static extern bool PostMessageW(IntPtr window, uint message, IntPtr command, IntPtr data);
}
'@
function Close-TestClient($Client) {
    if ($Client -and !$Client.HasExited) {
        [void]$Client.WaitForInputIdle(10000)
        $Client.Refresh()
        if (!$Client.Responding -or ![MangaExit]::PostMessageW($Client.MainWindowHandle,0x111,[IntPtr]0x4D02,[IntPtr]::Zero) -or !$Client.WaitForExit(20000)) {
            throw "The restarted test client did not exit normally"
        }
    }
}
function Assert-InstalledBuild([string]$Version, [string]$Directory) {
    $Brand = if ($Version -eq $From) { $Previous } else { "Manga" }
    $Identity = "$($Brand)ValidacaoInstalador"
    $State = Get-ItemProperty -LiteralPath "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$Identity"
    if ($State.DisplayVersion -ne $Version -or $State.InstallLocation -ne $Install) {
        throw "Unexpected installed version or installation path"
    }
    $Shell = New-Object -ComObject WScript.Shell
    if ($Shell.CreateShortcut("$Menu\$Identity.lnk").TargetPath -ne "$Install\$Brand.exe" -or
        $Shell.CreateShortcut("$Menu\Guia-$Identity.lnk").TargetPath -ne "$Install\Guia$Brand.exe" -or
        $State.DisplayIcon -ne "$Install\$Brand.exe,0") { throw "Incorrect shortcuts or icon" }
    $Zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $Directory "$Brand-Windows-$Version-x64.zip"))
    try {
        $Files = @("$Brand.exe", "Guia$Brand.exe", "ffmpeg.exe")
        if ([Version]$Version -ge [Version]"1.5.0") {
            $Files += @("dfn3_ll.nnef.tar", "licencas/DeepFilterNet3.txt")
        }
        if ([Version]$Version -ge [Version]"2.0.0") {
            $Files += @("licencas/DroidSansFallback.txt", "Quickstart.txt")
        }
        foreach ($Name in $Files) {
            $Stream = $Zip.GetEntry("$Brand/$Name").Open()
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
    if ((Get-ItemProperty -LiteralPath $PreviousRegistry).InstallLocation -ne $Install) {
        throw "The disposable installer did not register the expected directory"
    }
    Set-Content -LiteralPath $Marker -Value $Token -Encoding Ascii
    Assert-InstalledBuild $From (Join-Path $Folder $From)
    Write-Output "PASS: established isolated installation $From"
    $Locked = [IO.File]::Open((Join-Path $Install "Guia$Previous.exe"), "Open", "Read", "Read")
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
    while ((Get-ItemProperty -LiteralPath $Registry -ErrorAction SilentlyContinue).DisplayVersion -ne $Meta.version) {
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
    & $Test --ignored --exact updates::tests::windows_after_installer --test-threads=1
    if ($LASTEXITCODE) { throw "The first post-install update check failed" }
    Write-Output "PASS: the next check kept the verified manifest and cleared the installer and retry marker"
    if ($Previous -ne "Manga") {
        foreach ($Old in @("$Install\$Previous.exe", "$Install\Guia$Previous.exe", $PreviousRegistry,
                            "$Menu\$PreviousId.lnk", "$Menu\Guia-$PreviousId.lnk")) {
            if (Test-Path -LiteralPath $Old) { throw "The previous product was left behind" }
        }
        Write-Output "PASS: replaced $Previous executables, registered Manga and updated Start menu shortcuts"
    }
    Write-Output "PASS: signed HTTPS handoff $From -> $($Meta.version), verified client, guide, codec, voice model and user file"
} finally {
    $env:DTALK_TEST_DIRECTORY = $null
    $env:DTALK_TEST_STAGING = $null
    $env:DTALK_TEST_FROM = $null
    $env:DTALK_TEST_RESTART = $null
    Close-TestClient (Get-TestClient)
    $Active = if (Test-Path -LiteralPath $Registry) { $Registry } else { $PreviousRegistry }
    if ((Test-Path -LiteralPath $Uninstall) -and (Test-Path -LiteralPath $Active) -and
        (Get-ItemProperty -LiteralPath $Active).InstallLocation -eq $Install) {
        Invoke-TestSetup $Uninstall 0
        # A successful launcher exit need not mean the NSIS child is done.
        $CleanupDeadline = [DateTime]::UtcNow.AddSeconds(15)
        while ((Test-Path -LiteralPath $Active) -or (Test-Path -LiteralPath $Uninstall) -or
               (Test-Path -LiteralPath "$Menu\$Product.lnk") -or (Test-Path -LiteralPath "$Menu\Guia-$Product.lnk")) {
            if ([DateTime]::UtcNow -ge $CleanupDeadline) { throw "The test uninstaller did not finish" }
            Start-Sleep -Milliseconds 200
        }
    }
    if (!(Test-Path -LiteralPath $Active) -and (Test-Path -LiteralPath $Marker) -and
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
    if (Test-Path -LiteralPath $Path) { throw "Disposable installation left $([IO.Path]::GetFileName($Path))" }
}
Write-Output "PASS: disposable installation removed"
