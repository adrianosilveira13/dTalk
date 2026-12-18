# Run with Windows PowerShell -Sta and the debug client. Only the five synthetic
# windows owned by this process qualify. No microphone or screen is recorded.
param([Parameter(Mandatory=$true)][string]$Executable)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Executable).Path
if ((Split-Path $Exe -Leaf) -ne 'moxim.exe') { throw 'Use the debug executable' }
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing -TypeDefinition @'
using System.Drawing;
using System.Windows.Forms;
public class GallerySource : Form {
    protected override bool ShowWithoutActivation { get { return true; } }
    public int Frame;
    public GallerySource() { DoubleBuffered = true; }
    protected override void OnPaint(PaintEventArgs e) {
        e.Graphics.Clear(Color.RoyalBlue);
        e.Graphics.FillEllipse(Brushes.White, Frame % 380, 90, 42, 42);
    }
}
'@
$Root = Join-Path $env:TEMP ('Manga-Gallery-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $Root
$Log = Join-Path $Root 'MoximStudio-QA\navigation.jsonl'
$Forms = @()
$Client = $null
try {
    foreach ($i in 1..5) {
        $Window = New-Object GallerySource
        $Window.Text = 'Manga Gallery QA ' + [char]183 + ' Fixture ' + $i
        # Include a small, square, portrait, ultrawide and regular source.
        $Window.Size = [Drawing.Size]::new(@(240,480,308,960,640)[$i-1], @(128,480,560,260,360)[$i-1])
        $Window.StartPosition = 'CenterScreen'
        $Window.ShowInTaskbar = $false
        $Window.Show()
        $Forms += $Window
    }
    $Start = New-Object Diagnostics.ProcessStartInfo
    $Start.FileName = $Exe
    $Start.Arguments = "--qa --p2p --test=p2p-gallery --qa-gallery-process=$PID"
    $Start.WorkingDirectory = Split-Path $Exe -Parent
    $Start.UseShellExecute = $false
    $Start.RedirectStandardInput = $true
    $Start.CreateNoWindow = $true
    $Start.EnvironmentVariables['LOCALAPPDATA'] = $Root
    $Client = [Diagnostics.Process]::Start($Start)
    $Client.StandardInput.WriteLine('{"action":{"Create":{"name":"Gallery","icon":1,"policy":"isolated","channels":[{"name":"Gameplay","kind":"voice","id":3,"icon":2,"generation":46}]}},"profile":{"name":"Alex","avatar":0},"local":{"ip":"127.0.0.1","port":0},"choices":{"metrics":false}}')
    $Client.StandardInput.Close()
    $Timer = [Diagnostics.Stopwatch]::StartNew()
    $Closed = $false
    while (!$Client.HasExited) {
        if ($Timer.Elapsed.TotalSeconds -gt 50) { throw 'Gallery timed out' }
        if (!$Closed -and (Test-Path $Log) -and (Select-String -LiteralPath $Log -Pattern 'gallery-before-close' -Quiet)) {
            foreach ($Window in $Forms) { $Window.Close() }
            $Closed = $true
        }
        if (!$Closed) {
            foreach ($Window in $Forms) { $Window.Frame += 7; $Window.Invalidate() }
        }
        [Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 30
    }
    if ($Client.ExitCode -ne 0 -or !$Closed) { throw 'Gallery did not finish' }
    $State = @{}
    Get-Content -LiteralPath $Log | ForEach-Object {
        $Value = $_ | ConvertFrom-Json
        if ($Value.broadcasts -ne 0 -or $Value.quality.external) { throw 'Unexpected network activity' }
        $State[$Value.tag] = $Value.gallery
    }
    function Assert-GalleryStep([string]$Name, [hashtable]$Expected) {
        if (!$State.ContainsKey($Name)) { throw "No step $Name" }
        foreach ($Key in $Expected.Keys) {
            if ($State[$Name].$Key -ne $Expected[$Key]) { throw "$Name failed at $Key" }
        }
    }
    Assert-GalleryStep 'gallery' @{audio=$true; selected=$false; thumbnails=4; icons=4}
    Assert-GalleryStep 'gallery-select' @{selected=$true; audio=$true}
    Assert-GalleryStep 'gallery-other' @{selected=$true; audio=$false}
    Assert-GalleryStep 'gallery-search' @{filter=$true; selected=$true; icons=5}
    Assert-GalleryStep 'gallery-empty' @{filter=$true; selected=$false; thumbnails=0}
    Assert-GalleryStep 'gallery-screen' @{tab=1; audio=$true; selected=$true; thumbnails=0}
    Assert-GalleryStep 'gallery-adaptive' @{height=1440; fps=30; rate=3}
    Assert-GalleryStep 'gallery-small-test' @{tab=2; audio=$false}
    Assert-GalleryStep 'gallery-small' @{tab=0; audio=$false}
    Assert-GalleryStep 'gallery-scroll' @{thumbnails=3}
    Assert-GalleryStep 'gallery-before-close' @{selected=$true}
    Assert-GalleryStep 'gallery-source-gone' @{thumbnails=0; icons=0; selected=$false}
    if (!$State.ContainsKey('gallery-closed') -or $null -ne $State['gallery-closed']) { throw 'Picker did not close' }
    Write-Output 'PASS window previews, icons, app search, independent audio, quality, scrolling, closed source and Esc'
} finally {
    if ($Client) {
        if (!$Client.HasExited) { $Client.Kill(); $null = $Client.WaitForExit(5000) }
        $Client.Dispose()
    }
    foreach ($Window in $Forms) { $Window.Dispose() }
    Remove-Item -LiteralPath $Root -Recurse -Force
}
