# Teste de interface do build de desenvolvimento. Nao usa o perfil real,
# o microfone, o mouse do Windows ou credenciais de outros participantes.
param(
    [string]$Executavel = (Join-Path (Split-Path $PSScriptRoot -Parent) 'target\debug\moxim.exe'),
    [switch]$Manter
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Executavel).Path
$Raiz = Join-Path $env:TEMP ('Moxim-Navegacao-' + [Guid]::NewGuid().ToString('N'))
$Lab = Join-Path $Raiz 'MoximStudio-QA'
$Resultados = Join-Path $Lab 'navigation.jsonl'
$null = New-Item -ItemType Directory -Path $Lab
$Inalterado = Join-Path $Lab 'salas.json'
[IO.File]::WriteAllText($Inalterado,'legacy sentinel')
$Cenarios = @{}
function Invoke-MoximNavigation([string]$Teste, [string]$Extra = '') {
    $Inicio = New-Object Diagnostics.ProcessStartInfo
    $Inicio.FileName = $Exe
    $Inicio.Arguments = "--qa --test=p2p-$Teste $Extra"
    $Inicio.WorkingDirectory = Split-Path $Exe -Parent
    $Inicio.UseShellExecute = $false
    $Inicio.CreateNoWindow = $true
    $Inicio.EnvironmentVariables['LOCALAPPDATA'] = $Raiz
    $Processo = [Diagnostics.Process]::Start($Inicio)
    $Janela = [IntPtr]::Zero
    $Tempo = [Diagnostics.Stopwatch]::StartNew()
    try {
        while (!$Processo.WaitForExit(200)) {
            $Processo.Refresh()
            if ($Tempo.Elapsed.TotalSeconds -gt 55) { throw "Tempo excedido em $Teste" }
            # A inicializacao WGL pode usar uma janela temporaria sem titulo.
            if ($Processo.MainWindowHandle -eq [IntPtr]::Zero -or $Processo.MainWindowTitle -cne 'Moxim') { continue }
            if ($Janela -eq [IntPtr]::Zero) { $Janela = $Processo.MainWindowHandle }
            if ($Processo.MainWindowHandle -ne $Janela) { throw "A janela mudou em $Teste" }
        }
        if ($Processo.ExitCode -ne 0 -or $Janela -eq [IntPtr]::Zero) {
            throw "Falha no processo de teste $Teste"
        }
        $Linhas = @(Get-Content -LiteralPath $Resultados | ForEach-Object { $_ | ConvertFrom-Json } |
            Where-Object { $_.pid -eq $Processo.Id })
        if (!$Linhas.Count) { throw "Use o executavel de desenvolvimento em $Teste" }
        foreach ($Fase in $Linhas) {
            if ($Fase.mics -or $Fase.voices -gt 1 -or $Fase.unreadable) { throw "Estado invalido em $($Fase.tag)" }
            $Cenarios[$Fase.tag] = $Fase
        }
        if ([IO.File]::ReadAllText($Inalterado) -cne 'legacy sentinel') { throw 'O arquivo antigo foi alterado' }
    } finally {
        if (!$Processo.HasExited) { $null = $Processo.CloseMainWindow() }
        $Processo.Dispose()
    }
}
function Assert-MoximState([string]$Fase, [hashtable]$Valores) {
    $Estado = $Cenarios[$Fase]
    if (!$Estado) { throw "Fase ausente em $Fase" }
    foreach ($Item in $Valores.GetEnumerator()) {
        $Atual = $Estado.($Item.Key)
        if ($null -eq $Atual -or $Atual -ne $Item.Value) {
            throw "Falha em $Fase, $($Item.Key) era $Atual, esperado $($Item.Value)"
        }
    }
}
Invoke-MoximNavigation 'nav'
Assert-MoximState inicio @{saved=0;open=0;active=0}
Assert-MoximState primeiro @{saved=1;active=1;connected=1;calling=0}
Assert-MoximState chamada @{active=1;calling=1}
Assert-MoximState outra-equipe @{saved=2;active=2;connected=2;calling=1;messages=0}
Assert-MoximState confirmar-troca @{active=2;calling=1;modal=$true}
Assert-MoximState voltar-norte @{active=1;calling=1;modal=$false}
Assert-MoximState chat-norte @{active=1;calling=1;drafts=0;messages=1}
Assert-MoximState rascunho-sul @{active=2;calling=1;drafts=1;messages=0}
Assert-MoximState mudou-chamada @{active=2;calling=2;voices=1}
Assert-MoximState inicio-em-chamada @{active=0;calling=2}
Assert-MoximState retomou-chamada @{active=2;calling=2}
Assert-MoximState saiu-da-voz @{active=2;voices=0}
$Servidores = Join-Path $Lab 'Servidores'
$Antes = @(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2' | Select-Object -ExpandProperty Name)
if ($Antes.Count -ne 2) { throw 'Perfis ausentes' }
Invoke-MoximNavigation 'resume'
Assert-MoximState salvos @{recent=2;saved=2;active=0;open=0;voices=0;modal=$false}
Assert-MoximState reabriu-sul @{active=2;connected=1;messages=0;drafts=0;modal=$false}
Assert-MoximState reabriu-norte @{active=1;connected=2;messages=1;drafts=0;modal=$false}
Assert-MoximState convites @{modal=$true}
Assert-MoximState entrar @{modal=$true}
$Depois = @(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2' | Select-Object -ExpandProperty Name)
if (Compare-Object $Antes $Depois) { throw 'As identidades mudaram depois de reabrir o Moxim' }
Invoke-MoximNavigation 'voice' '--qa-save-media'
Assert-MoximState audio-chamada @{calling=1;modal=$true;isolation=$true}
Assert-MoximState audio-direto @{calling=1;modal=$true;isolation=$false}
Assert-MoximState audio-microfone @{calling=1;modal=$true;isolation=$false}
Assert-MoximState audio-gravando @{calling=1;preview="Recording";previewIsolation=$false}
Assert-MoximState audio-amostra @{calling=1;preview="Ready"}
Assert-MoximState audio-ouvindo @{calling=1;preview="Playing";previewIsolation=$true;isolation=$false}
Assert-MoximState audio-com-filtro @{calling=1;preview="Ready"}
Assert-MoximState audio-descartado @{calling=1;preview="Idle";modal=$true}
Assert-MoximState audio-aplicado @{calling=1;modal=$false;isolation=$true}
Assert-MoximState audio-personalizado @{calling=1;modal=$true;isolation=$false}
Invoke-MoximNavigation 'voice-saved' '--qa-save-media'
Assert-MoximState audio-reaberto @{active=1;modal=$true;isolation=$false;preview="Idle"}
Assert-MoximState audio-padrao @{active=1;modal=$false;isolation=$true}
Assert-MoximState audio-outro-servidor @{active=2;isolation=$true}
Invoke-MoximNavigation 'small' '--size=930x610'
Assert-MoximState compacto-chat @{active=1;messages=1}
Assert-MoximState compacto-voz @{active=1;calling=1}
Assert-MoximState compacto-inicio @{active=0;calling=1}
Assert-MoximState compacto-avancado @{modal=$true}
if (Test-Path (Join-Path $Lab 'Metricas\*.fmr')) { throw 'Coleta ativa sem consentimento' }
Invoke-MoximNavigation 'clear'
Assert-MoximState duas-coletas @{active=0;connected=2;collectors=2;reports=2;modal=$true}
Assert-MoximState apagar-metricas @{collectors=2;reports=2;modal=$true}
Assert-MoximState metricas-apagadas @{connected=2;collectors=0;reports=0;modal=$false}
if (Test-Path (Join-Path $Lab 'Metricas\*.fmr')) { throw 'Registros recriados ao sair' }
Invoke-MoximNavigation 'manage'
Assert-MoximState opcoes-conectado @{modal=$true;connected=1;collectors=0}
Assert-MoximState desconectou @{active=0;open=0;saved=2}
Assert-MoximState preferencias @{modal=$true;open=0}
Assert-MoximState nome-invalido @{modal=$true;saved=2}
Assert-MoximState esqueceu @{modal=$false;saved=1}
Assert-MoximState restante @{active=1;connected=1;saved=1;messages=0}
if (@(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2').Count -ne 1) { throw 'Exclusao incorreta' }
if (Test-Path (Join-Path $Lab 'Metricas\*.fmr')) { throw 'Coleta ativa sem consentimento' }
Invoke-MoximNavigation 'join'
Assert-MoximState conferir-convite @{modal=$true;open=0;saved=1}
Assert-MoximState conectando @{selected=$true;open=1;saved=1;connected=0}
Assert-MoximState inicio-pendente @{selected=$false;open=1;saved=1}
Assert-MoximState retomou-pendente @{selected=$true;open=1;saved=1}
Assert-MoximState cancelou-convite @{selected=$false;open=0;saved=1}
Assert-MoximState entrou-convite @{active=2;open=1;saved=2;connected=1;voices=0}
Assert-MoximState convite-repetido @{active=2;open=1;saved=2;connected=1;modal=$false}
if (@(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2').Count -ne 2) { throw 'Entrada duplicada' }
Write-Output "OK. $($Cenarios.Count) etapas, uma janela por execucao, perfis separados, retorno, voz e remocao local."
if ($Manter) {
    Write-Output $Lab
} else {
    Remove-Item -LiteralPath $Raiz -Recurse -Force
}
