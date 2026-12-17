# Teste de interface do build de desenvolvimento. Nao usa o perfil real,
# o microfone, o mouse do Windows ou credenciais de outros participantes.
param(
    [string]$Executavel = (Join-Path (Split-Path $PSScriptRoot -Parent) 'target\debug\fluxo.exe'),
    [switch]$Manter
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Executavel).Path
$Raiz = Join-Path $env:TEMP ('Fluxo-Navegacao-' + [Guid]::NewGuid().ToString('N'))
$Lab = Join-Path $Raiz 'FluxoStudio-QA'
$Resultados = Join-Path $Lab 'navigation.jsonl'
$null = New-Item -ItemType Directory -Path $Lab
$Inalterado = Join-Path $Lab 'salas.json'
[IO.File]::WriteAllText($Inalterado,'legacy sentinel')
$Cenarios = @{}
function Invoke-FluxoNavigation([string]$Teste, [string]$Extra = '') {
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
            if ($Processo.MainWindowHandle -eq [IntPtr]::Zero -or $Processo.MainWindowTitle -cne 'Fluxo') { continue }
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
function Assert-FluxoState([string]$Fase, [hashtable]$Valores) {
    $Estado = $Cenarios[$Fase]
    if (!$Estado) { throw "Fase ausente em $Fase" }
    foreach ($Item in $Valores.GetEnumerator()) {
        $Atual = $Estado.($Item.Key)
        if ($null -eq $Atual -or $Atual -ne $Item.Value) {
            throw "Falha em $Fase, $($Item.Key) era $Atual, esperado $($Item.Value)"
        }
    }
}
Invoke-FluxoNavigation 'nav'
Assert-FluxoState inicio @{saved=0;open=0;active=0}
Assert-FluxoState primeiro @{saved=1;active=1;connected=1;calling=0}
Assert-FluxoState chamada @{active=1;calling=1}
Assert-FluxoState outra-equipe @{saved=2;active=2;connected=2;calling=1;messages=0}
Assert-FluxoState confirmar-troca @{active=2;calling=1;modal=$true}
Assert-FluxoState voltar-norte @{active=1;calling=1;modal=$false}
Assert-FluxoState chat-norte @{active=1;calling=1;drafts=0;messages=1}
Assert-FluxoState rascunho-sul @{active=2;calling=1;drafts=1;messages=0}
Assert-FluxoState mudou-chamada @{active=2;calling=2;voices=1}
Assert-FluxoState inicio-em-chamada @{active=0;calling=2}
Assert-FluxoState retomou-chamada @{active=2;calling=2}
Assert-FluxoState saiu-da-voz @{active=2;voices=0}
$Servidores = Join-Path $Lab 'Servidores'
$Antes = @(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2' | Select-Object -ExpandProperty Name)
if ($Antes.Count -ne 2) { throw 'Perfis ausentes' }
Invoke-FluxoNavigation 'resume'
Assert-FluxoState salvos @{recent=2;saved=2;active=0;open=0;voices=0;modal=$false}
Assert-FluxoState reabriu-sul @{active=2;connected=1;messages=0;drafts=0;modal=$false}
Assert-FluxoState reabriu-norte @{active=1;connected=2;messages=1;drafts=0;modal=$false}
Assert-FluxoState convites @{modal=$true}
Assert-FluxoState entrar @{modal=$true}
$Depois = @(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2' | Select-Object -ExpandProperty Name)
if (Compare-Object $Antes $Depois) { throw 'As identidades mudaram depois de reabrir o Fluxo' }
Invoke-FluxoNavigation 'small' '--size=930x610'
Assert-FluxoState compacto-chat @{active=1;messages=1}
Assert-FluxoState compacto-voz @{active=1;calling=1}
Assert-FluxoState compacto-inicio @{active=0;calling=1}
Assert-FluxoState compacto-avancado @{modal=$true}
if (Test-Path (Join-Path $Lab 'Metricas\*.fmr')) { throw 'Coleta ativa sem consentimento' }
Invoke-FluxoNavigation 'clear'
Assert-FluxoState duas-coletas @{active=0;connected=2;collectors=2;reports=2;modal=$true}
Assert-FluxoState apagar-metricas @{collectors=2;reports=2;modal=$true}
Assert-FluxoState metricas-apagadas @{connected=2;collectors=0;reports=0;modal=$false}
if (Test-Path (Join-Path $Lab 'Metricas\*.fmr')) { throw 'Registros recriados ao sair' }
Invoke-FluxoNavigation 'manage'
Assert-FluxoState opcoes-conectado @{modal=$true;connected=1;collectors=0}
Assert-FluxoState desconectou @{active=0;open=0;saved=2}
Assert-FluxoState preferencias @{modal=$true;open=0}
Assert-FluxoState nome-invalido @{modal=$true;saved=2}
Assert-FluxoState esqueceu @{modal=$false;saved=1}
Assert-FluxoState restante @{active=1;connected=1;saved=1;messages=0}
if (@(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2').Count -ne 1) { throw 'Exclusao incorreta' }
if (Test-Path (Join-Path $Lab 'Metricas\*.fmr')) { throw 'Coleta ativa sem consentimento' }
Invoke-FluxoNavigation 'join'
Assert-FluxoState conferir-convite @{modal=$true;open=0;saved=1}
Assert-FluxoState conectando @{selected=$true;open=1;saved=1;connected=0}
Assert-FluxoState inicio-pendente @{selected=$false;open=1;saved=1}
Assert-FluxoState retomou-pendente @{selected=$true;open=1;saved=1}
Assert-FluxoState cancelou-convite @{selected=$false;open=0;saved=1}
Assert-FluxoState entrou-convite @{active=2;open=1;saved=2;connected=1;voices=0}
Assert-FluxoState convite-repetido @{active=2;open=1;saved=2;connected=1;modal=$false}
if (@(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2').Count -ne 2) { throw 'Entrada duplicada' }
Write-Output "OK. $($Cenarios.Count) etapas, uma janela por execucao, perfis separados, retorno, voz e remocao local."
if ($Manter) {
    Write-Output $Lab
} else {
    Remove-Item -LiteralPath $Raiz -Recurse -Force
}
