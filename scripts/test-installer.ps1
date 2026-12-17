# Requer o pacote exclusivo de teste gerado por installer.py --teste.
param(
    [string]$Pasta = (Join-Path (Split-Path $PSScriptRoot -Parent) "dist"),
    [switch]$ComAvulso,
    [switch]$AtualizarDe111,
    [switch]$AtualizarDe120,
    [switch]$FromFluxo131
)
$ErrorActionPreference = "Stop"
if (([int]$AtualizarDe111.IsPresent + [int]$AtualizarDe120.IsPresent + [int]$FromFluxo131.IsPresent) -gt 1) { throw 'Escolha uma versao de origem.' }
$Origem = if ($FromFluxo131) { '1.3.1' } elseif ($AtualizarDe120) { '1.2.0' } elseif ($AtualizarDe111) { '1.1.1' } else { $null }
$IdTeste = "MoximValidacaoInstalador"
$BaseId = if ($Origem) { "FluxoValidacaoInstalador" } else { $IdTeste }
$Standalone = if ($Origem) { "Fluxo.exe" } else { "Moxim.exe" }
$Pasta = (Resolve-Path -LiteralPath $Pasta).Path
$Exe = Join-Path $Pasta 'Moxim-Teste-Instalador.exe'
$Raiz = Join-Path $env:LOCALAPPDATA "Programs\$BaseId"
$Aplicativo = if ($ComAvulso) { Join-Path $Raiz "App" } else { $Raiz }
$Registro = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$IdTeste"
$BaseRegistry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$BaseId"
$Programs = [Environment]::GetFolderPath('Programs')
$Atalho = Join-Path ([Environment]::GetFolderPath('Programs')) "$IdTeste.lnk"
$AtalhoGuia = Join-Path ([Environment]::GetFolderPath('Programs')) "Guia-$IdTeste.lnk"
$Extra = Join-Path $Aplicativo 'manter-arquivo-do-usuario.txt'
$Desinstalador = Join-Path $Aplicativo "Desinstalar.exe"
foreach ($Item in @($Registro, $Atalho, $AtalhoGuia, $Raiz, $BaseRegistry, "$Programs\$BaseId.lnk",
                    "$Programs\Guia-$BaseId.lnk", "$env:LOCALAPPDATA\Programs\$IdTeste")) {
    if (Test-Path -LiteralPath $Item) { throw "Alvo de teste ocupado. Interrompendo." }
}
function Test-InstalacaoMoxim([int]$Esperado, [string]$Instalador = $Exe) {
    $p = Start-Process -FilePath $Instalador -WorkingDirectory $Pasta -ArgumentList '/S' -PassThru -Wait
    if ($p.ExitCode -ne $Esperado) { throw "Instalador retornou $($p.ExitCode), esperado $Esperado" }
}
function Test-ArquivosMoxim {
    $Dados = Get-ItemProperty -LiteralPath $Registro
    if ($Dados.InstallLocation -ne $Aplicativo -or $Dados.UninstallString -ne ('"' + $Desinstalador + '"')) {
        throw "Registro incorreto"
    }
    $Destino = (New-Object -ComObject WScript.Shell).CreateShortcut($Atalho).TargetPath
    if ($Destino -ne "$Aplicativo\Moxim.exe") { throw "Atalho ausente ou errado" }
    $DestinoGuia = (New-Object -ComObject WScript.Shell).CreateShortcut($AtalhoGuia).TargetPath
    if ($DestinoGuia -ne "$Aplicativo\GuiaMoxim.exe") { throw "Atalho do guia ausente ou errado" }
    $Zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $Pasta "Moxim-Windows-$($Dados.DisplayVersion)-x64.zip"))
    try {
        foreach ($Entrada in $Zip.Entries) {
            $Relativo = $Entrada.FullName.Substring("Moxim/".Length)
            if (!$Entrada.FullName.StartsWith("Moxim/") -or $Relativo.Contains('..')) { throw 'ZIP incorreto' }
            $Arquivo = Join-Path $Aplicativo $Relativo
            if (!(Test-Path -LiteralPath $Arquivo -PathType Leaf)) {throw "Falta $Relativo"}
            if ($Relativo -eq 'LEIA-ME.txt') {
                if (!(Select-String -Path $Arquivo -SimpleMatch 'menu Iniciar' -Quiet) -or
                    (Select-String -Path $Arquivo -SimpleMatch 'Extraia a pasta inteira' -Quiet)) {throw "Guia errado"}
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
    Set-Content -LiteralPath "$Raiz\$Standalone" -Value $Token -Encoding Ascii
}
try {
    if ($Origem) {
        $Anterior = Join-Path $Pasta "$Origem\Fluxo-Teste-Instalador.exe"
        Test-InstalacaoMoxim 0 $Anterior
        $Antes = Get-ItemProperty -LiteralPath $BaseRegistry
        if ($Antes.DisplayVersion -ne $Origem -or $Antes.InstallLocation -ne $Aplicativo) {
            throw "Instalacao de origem incorreta"
        }
        if ((Test-Path -LiteralPath "$Programs\Guia-$BaseId.lnk") -ne (!$AtualizarDe111)) { throw "Guia incorreto na versao de origem" }
        Set-Content -LiteralPath $Extra -Value $Token -Encoding Ascii
        $HashAnterior = (Get-FileHash -LiteralPath "$Aplicativo\Fluxo.exe").Hash
        $Ocupado = [IO.File]::Open("$Aplicativo\Fluxo.exe", 'Open', 'Read', 'Read')
        try { Test-InstalacaoMoxim 32 } finally { $Ocupado.Dispose() }
        if ((Get-ItemProperty -LiteralPath $BaseRegistry).DisplayVersion -ne $Origem -or
            (Get-FileHash -LiteralPath "$Aplicativo\Fluxo.exe").Hash -ne $HashAnterior) {
            throw "Instalacao anterior alterada durante uma tentativa bloqueada"
        }
    }
    Test-InstalacaoMoxim 0
    Test-ArquivosMoxim
    if ($Origem) {
        foreach ($Old in @($BaseRegistry, "$Programs\$BaseId.lnk", "$Programs\Guia-$BaseId.lnk",
                            "$Aplicativo\Fluxo.exe", "$Aplicativo\GuiaFluxo.exe")) {
            if (Test-Path -LiteralPath $Old) { throw "Previous product still installed" }
        }
        if ((Get-Content -LiteralPath $Extra) -ne $Token) { throw "Arquivo perdido durante a atualizacao" }
        if ((Get-ItemProperty -LiteralPath $Registro).DisplayVersion -eq $Origem) { throw "Versao antiga" }
        Write-Output "OK - atualizacao da versao $Origem com arquivo local preservado"
    } else {
        Set-Content -LiteralPath $Extra -Value $Token -Encoding Ascii
    }
    Set-Content -LiteralPath "$Aplicativo\LEIA-ME.txt" -Value 'teste de reparo' -Encoding Ascii
    foreach ($ArquivoBloqueado in @("ffmpeg.exe", "GuiaMoxim.exe", "Moxim.exe", "dfn3_ll.nnef.tar")) {
        $Ocupado = [IO.File]::Open("$Aplicativo\$ArquivoBloqueado", 'Open', 'Read', 'Read')
        try { Test-InstalacaoMoxim 32 } finally { $Ocupado.Dispose() }
        if ((Get-Content -LiteralPath "$Aplicativo\LEIA-ME.txt") -ne 'teste de reparo') { throw "Bloqueio ignorado" }
    }
    Test-InstalacaoMoxim 0
    Test-ArquivosMoxim
} finally {
    $Active = if (Test-Path -LiteralPath $Registro) { $Registro } else { $BaseRegistry }
    if ((Test-Path -LiteralPath $Desinstalador) -and (Test-Path -LiteralPath $Active) -and
        (Get-ItemProperty -LiteralPath $Active).InstallLocation -eq $Aplicativo) {
        # Simulate a closing client. The uninstaller must wait for a short lock
        # before deleting any files. The launcher can exit ahead of its child.
        $Start = New-Object System.Diagnostics.ProcessStartInfo
        $Start.FileName = $Desinstalador
        $Start.WorkingDirectory = $Pasta
        $Start.Arguments = '/S'
        $Start.UseShellExecute = $false
        $Held = $null
        if ($Active -eq $Registro -and !$ComAvulso -and (Test-Path -LiteralPath "$Aplicativo\Moxim.exe")) {
            $Held = [IO.File]::Open("$Aplicativo\Moxim.exe", 'Open', 'Read', 'Read')
        }
        try {
            $p = [Diagnostics.Process]::Start($Start)
            if ($Held) { Start-Sleep -Milliseconds 650 }
        } finally {
            if ($Held) { $Held.Dispose() }
        }
        if (!$p.WaitForExit(15000) -or $p.ExitCode -ne 0) { throw "Falha na remocao" }
        $CleanupDeadline = [DateTime]::UtcNow.AddSeconds(15)
        while ((Test-Path -LiteralPath $Active) -or (Test-Path -LiteralPath $Desinstalador) -or
               (Test-Path -LiteralPath $Atalho) -or (Test-Path -LiteralPath $AtalhoGuia)) {
            if ([DateTime]::UtcNow -ge $CleanupDeadline) { throw "The test uninstaller did not finish" }
            Start-Sleep -Milliseconds 200
        }
    }
}
foreach ($Item in @($Registro, $Atalho, $AtalhoGuia, $Desinstalador, "$Aplicativo\GuiaMoxim.exe", "$Aplicativo\Moxim.exe",
                    "$Aplicativo\ffmpeg.exe", "$Aplicativo\dfn3_ll.nnef.tar", "$Aplicativo\licencas\DeepFilterNet3.txt")) {
    if (Test-Path -LiteralPath $Item) {throw "Residuos do instalador de teste"}
}
if ((Get-Content -LiteralPath $Extra) -ne $Token) {throw "Arquivo fora do pacote nao foi preservado"}
Remove-Item -LiteralPath $Extra
[IO.Directory]::Delete($Aplicativo, $false)
if ($ComAvulso) {
    if ((Get-Content -LiteralPath "$Raiz\$Standalone") -ne $Token) { throw "Aplicativo anterior alterado" }
    Remove-Item -LiteralPath "$Raiz\$Standalone"
    [IO.Directory]::Delete($Raiz, $false)
}
Write-Output 'OK - instalacao, atalhos, registro, SHA-256, bloqueio, reparo, remocao e preservacao de dados'
