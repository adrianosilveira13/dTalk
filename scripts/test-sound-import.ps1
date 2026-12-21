# Use the debug binary test executable and a developer FFmpeg with audio encoders.
# All fixtures are synthetic and are decoded in memory without opening speakers.
param(
    [Parameter(Mandatory=$true)][string]$Tests,
    [string]$FFmpeg = 'ffmpeg.exe'
)
$ErrorActionPreference = 'Stop'
$TestExe = (Resolve-Path -LiteralPath $Tests).Path
$Root = Join-Path $env:TEMP ('Manga-Import-' + [guid]::NewGuid().ToString('N'))
$Previous = $env:MANGA_TEST_SOUNDS
$null = New-Item -ItemType Directory -Path $Root
try {
    $env:MANGA_TEST_SOUNDS = $Root
    $Formats = @{ 'wav'='pcm_s24le'; 'mp3'='libmp3lame'; 'vorbis.ogg'='libvorbis'; 'opus.ogg'='libopus' }
    foreach ($Ext in $Formats.Keys) {
        $Rate = if ($Ext -eq 'opus.ogg') { 48000 } else { 44100 }
        foreach ($Seconds in @('1.25', '60', '60.001', '105')) {
            $Path = Join-Path $Root "$Seconds.$Ext"
            $Source = "sine=frequency=440:sample_rate=$Rate`:duration=$Seconds"
            & $FFmpeg -nostdin -loglevel error -f lavfi -i $Source -ac 2 -c:a $Formats[$Ext] $Path
            if ($LASTEXITCODE -ne 0) { throw "Cannot create $Seconds.$Ext" }
        }
    }
    $Test = 'platform::peers::files::sounds::import::tests::real_import_boundaries'
    if (!(& $TestExe --list | Select-String -SimpleMatch $Test)) { throw 'Use the moxim binary test executable.' }
    & $TestExe --exact $Test --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'Sound import tests failed' }
} finally {
    $env:MANGA_TEST_SOUNDS = $Previous
    Remove-Item -LiteralPath $Root -Recurse -Force
}
