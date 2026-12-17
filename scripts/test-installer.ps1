# Requer o pacote exclusivo de teste gerado por installer.py --teste.
param(
    [string]$Pasta = (Join-Path (Split-Path $PSScriptRoot -Parent) "dist"),
    [switch]$ComAvulso,
    [switch]$AtualizarDe111,
    [switch]$AtualizarDe120
)
$ErrorActionPreference = "Stop"
if ($AtualizarDe111 -and $AtualizarDe120) { throw 'Escolha uma versao de origem.' }
$Origem = if ($AtualizarDe120) { '1.2.0' } elseif ($AtualizarDe111) { '1.1.1' } else { $null }
$IdTeste = "FluxoValidacaoInstalador"
$Pasta = (Resolve-Path -LiteralPath $Pasta).Path
$Exe = Join-Path $Pasta 'Fluxo-Teste-Instalador.exe'
$Raiz = Join-Path $env:LOCALAPPDATA "Programs\$IdTeste"
$Aplicativo = if ($ComAvulso) { Join-Path $Raiz "App" } else { $Raiz }
$Registro = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$IdTeste"
$Atalho = Join-Path ([Environment]::GetFolderPath('Programs')) "$IdTeste.lnk"
$AtalhoGuia = Join-Path ([Environment]::GetFolderPath('Programs')) "Guia-$IdTeste.lnk"
$Extra = Join-Path $Aplicativo 'manter-arquivo-do-usuario.txt'
$Desinstalador = Join-Path $Aplicativo "Desinstalar.exe"
foreach ($Item in @($Registro, $Atalho, $AtalhoGuia, $Raiz)) {
    if (Test-Path -LiteralPath $Item) { throw "Alvo de teste ocupado. Interrompendo." }
}
function Test-InstalacaoFluxo([int]$Esperado, [string]$Instalador = $Exe) {
    $p = Start-Process -FilePath $Instalador -WorkingDirectory $Pasta -ArgumentList '/S' -PassThru -Wait
    if ($p.ExitCode -ne $Esperado) { throw "Instalador retornou $($p.ExitCode), esperado $Esperado" }
}
function Test-ArquivosFluxo {
    $Dados = Get-ItemProperty -LiteralPath $Registro
    if ($Dados.InstallLocation -ne $Aplicativo -or $Dados.UninstallString -ne ('"' + $Desinstalador + '"')) {
        throw "Registro incorreto"
    }
    $Destino = (New-Object -ComObject WScript.Shell).CreateShortcut($Atalho).TargetPath
    if ($Destino -ne "$Aplicativo\Fluxo.exe") { throw "Atalho ausente ou errado" }
    $DestinoGuia = (New-Object -ComObject WScript.Shell).CreateShortcut($AtalhoGuia).TargetPath
    if ($DestinoGuia -ne "$Aplicativo\GuiaFluxo.exe") { throw "Atalho do guia ausente ou errado" }
    $Zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $Pasta "Fluxo-Windows-$($Dados.DisplayVersion)-x64.zip"))
    try {
        foreach ($Entrada in $Zip.Entries) {
            $Relativo = $Entrada.FullName.Substring(6)
            if (!$Entrada.FullName.StartsWith("Fluxo/") -or $Relativo.Contains('..')) { throw 'ZIP incorreto' }
            $Arquivo = Join-Path $Aplicativo $Relativo
            if (!(Test-Path -LiteralPath $Arquivo -PathType Leaf)) {throw "Falta $Relativo"}
            if ($Relativo -eq 'LEIA-ME.txt') {
                if (!(Select-String -Path $Arquivo -SimpleMatch 'menu Iniciar' -Quiet)) {throw "Guia errado"}
                continue
            }
            $Stream = $Entrada.Open()
            try {
                $Hash = (Get-FileHash -InputStream $Stream -Algorithm SHA256).Hash
            } finally { $Stream.Dispose() }
            if ((Get-FileHash -LiteralPath $Arquivo -Algorithm SHA256).Hash -ne $Hash) {throw "Arquivo divergente $Relativo"}
        }
    } finally { $Zip.Dispose() }
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$Token = [guid]::NewGuid().ToString()
if ($ComAvulso) {
    [void][IO.Directory]::CreateDirectory($Raiz)
    Set-Content -LiteralPath "$Raiz\Fluxo.exe" -Value $Token -Encoding Ascii
}
try {
    if ($Origem) {
        $Anterior = Join-Path $Pasta "$Origem\Fluxo-Teste-Instalador.exe"
        Test-InstalacaoFluxo 0 $Anterior
        $Antes = Get-ItemProperty -LiteralPath $Registro
        if ($Antes.DisplayVersion -ne $Origem -or $Antes.InstallLocation -ne $Aplicativo) {
            throw "Instalacao de origem incorreta"
        }
        if ((Test-Path -LiteralPath $AtalhoGuia) -ne [bool]$AtualizarDe120) { throw "Guia incorreto na versao de origem" }
        Set-Content -LiteralPath $Extra -Value $Token -Encoding Ascii
        $HashAnterior = (Get-FileHash -LiteralPath "$Aplicativo\Fluxo.exe").Hash
        $Ocupado = [IO.File]::Open("$Aplicativo\Fluxo.exe", 'Open', 'Read', 'Read')
        try { Test-InstalacaoFluxo 32 } finally { $Ocupado.Dispose() }
        if ((Get-ItemProperty -LiteralPath $Registro).DisplayVersion -ne $Origem -or
            (Get-FileHash -LiteralPath "$Aplicativo\Fluxo.exe").Hash -ne $HashAnterior) {
            throw "Instalacao anterior alterada durante uma tentativa bloqueada"
        }
    }
    Test-InstalacaoFluxo 0
    Test-ArquivosFluxo
    if ($Origem) {
        if ((Get-Content -LiteralPath $Extra) -ne $Token) { throw "Arquivo perdido durante a atualizacao" }
        if ((Get-ItemProperty -LiteralPath $Registro).DisplayVersion -eq $Origem) { throw "Versao antiga" }
        Write-Output "OK - atualizacao da versao $Origem com arquivo local preservado"
    } else {
        Set-Content -LiteralPath $Extra -Value $Token -Encoding Ascii
    }
    Set-Content -LiteralPath "$Aplicativo\LEIA-ME.txt" -Value 'teste de reparo' -Encoding Ascii
    foreach ($ArquivoBloqueado in @("ffmpeg.exe", "GuiaFluxo.exe", "Fluxo.exe")) {
        $Ocupado = [IO.File]::Open("$Aplicativo\$ArquivoBloqueado", 'Open', 'Read', 'Read')
        try { Test-InstalacaoFluxo 32 } finally { $Ocupado.Dispose() }
        if ((Get-Content -LiteralPath "$Aplicativo\LEIA-ME.txt") -ne 'teste de reparo') { throw "Bloqueio ignorado" }
    }
    Test-InstalacaoFluxo 0
    Test-ArquivosFluxo
} finally {
    if ((Test-Path -LiteralPath $Desinstalador) -and (Test-Path -LiteralPath $Registro)) {
        $p = Start-Process -FilePath $Desinstalador -WorkingDirectory $Pasta -ArgumentList '/S' -PassThru -Wait
        if ($p.ExitCode -ne 0) { throw "Falha na remocao" }
    }
}
foreach ($Item in @($Registro, $Atalho, $AtalhoGuia, $Desinstalador, "$Aplicativo\GuiaFluxo.exe", "$Aplicativo\Fluxo.exe", "$Aplicativo\ffmpeg.exe")) {
    if (Test-Path -LiteralPath $Item) {throw "Residuos do instalador de teste"}
}
if ((Get-Content -LiteralPath $Extra) -ne $Token) {throw "Arquivo fora do pacote nao foi preservado"}
Remove-Item -LiteralPath $Extra
[IO.Directory]::Delete($Aplicativo, $false)
if ($ComAvulso) {
    if ((Get-Content -LiteralPath "$Raiz\Fluxo.exe") -ne $Token) { throw "Aplicativo anterior alterado" }
    Remove-Item -LiteralPath "$Raiz\Fluxo.exe"
    [IO.Directory]::Delete($Raiz, $false)
}
Write-Output 'OK - instalacao, atalhos, registro, SHA-256, bloqueio, reparo, remocao e preservacao de dados'
