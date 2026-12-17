# Testa o executavel de distribuicao com um perfil privado e descartavel.
# A unica estrutura aberta pela DPAPI neste script e o indice de teste.
param(
    [Parameter(Mandatory=$true)][string]$Executavel,
    [string]$VersaoAnterior
)

$ErrorActionPreference = 'Stop'
$Exe = (Get-Item -LiteralPath $Executavel).FullName
if ((Split-Path -Leaf $Exe) -ne 'Fluxo.exe') { throw 'Use o Fluxo.exe de distribuicao.' }
Add-Type -AssemblyName System.Security
$Criador = if ($VersaoAnterior) { (Get-Item -LiteralPath $VersaoAnterior).FullName } else { $Exe }
$Raiz = Join-Path $env:TEMP ('Fluxo-Perfil-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $Raiz
$Servidores = Join-Path $Raiz 'Fluxo\Servidores'
$Metricas = Join-Path $Raiz 'Fluxo\Metricas'
$Nome = 'Arena de homologacao'
$Apelido = 'Perfil temporario'

function Start-FluxoPerfilTeste($Programa, $Acao, $Local, [bool]$Medir) {
    $Info = New-Object Diagnostics.ProcessStartInfo
    $Info.FileName = $Programa
    $Info.WorkingDirectory = Split-Path $Programa -Parent
    $Info.Arguments = '--p2p'
    $Info.CreateNoWindow = $true
    $Info.UseShellExecute = $false
    $Info.RedirectStandardInput = $true
    $Info.EnvironmentVariables['LOCALAPPDATA'] = $Raiz
    $Pedido = @{
        action = $Acao
        profile = @{name=$Apelido; avatar=2}
        choices = @{internet=$false; metrics=$Medir}
        local = $Local
    } | ConvertTo-Json -Depth 8 -Compress
    $Processo = [Diagnostics.Process]::Start($Info)
    try {
        $Buffer = [Text.Encoding]::UTF8.GetBytes($Pedido)
        $Processo.StandardInput.BaseStream.Write($Buffer, 0, $Buffer.Length)
        $Processo.StandardInput.Close()
        $Tempo = [Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 180
            $Processo.Refresh()
            if ($Processo.HasExited) { throw 'O Fluxo encerrou antes de abrir o servidor.' }
            if ($Tempo.Elapsed.TotalSeconds -gt 18) { throw 'Servidor sem resposta.' }
        } until ($Processo.MainWindowHandle -ne 0 -and $Processo.Responding -and
                 $Processo.MainWindowTitle -like 'Fluxo*P2P*' -and $Tempo.Elapsed.TotalSeconds -ge 2)
        if (!$Processo.CloseMainWindow() -or !$Processo.WaitForExit(12000)) {
            throw 'Falha ao fechar o perfil de teste.'
        }
        if ($Processo.ExitCode -ne 0) { throw 'Saida inesperada do Fluxo.' }
    } finally {
        if (!$Processo.HasExited) { $null = $Processo.CloseMainWindow() }
        $Processo.Dispose()
    }
}

function Read-FluxoIndiceTeste([bool]$Medir) {
    $Arquivos = @(Get-ChildItem -LiteralPath $Servidores -File -Filter '*.fp2')
    if ($Arquivos.Count -ne 1) { throw 'Esperado um unico servidor temporario.' }
    $Dados = [IO.File]::ReadAllBytes($Arquivos[0].FullName)
    $Texto = [Text.Encoding]::UTF8.GetString($Dados)
    if ($Texto.Contains($Nome) -or $Texto.Contains($Apelido)) { throw 'Perfil em texto legivel.' }
    $Tamanho = [BitConverter]::ToUInt32($Dados, 4)
    if ($Texto.Substring(0,3) -ne 'FP2' -or $Dados[3] -ne 1 -or
        $Tamanho -lt 1 -or $Tamanho -gt 16384 -or $Dados.Length -le 8 + $Tamanho) {
        throw 'Indice de teste invalido.'
    }
    $Indice = [Security.Cryptography.ProtectedData]::Unprotect(
        [byte[]]$Dados[8..(7+$Tamanho)], [Text.Encoding]::UTF8.GetBytes('Fluxo/P2P/index/1'),
        [Security.Cryptography.DataProtectionScope]::CurrentUser)
    $Resumo = [Text.Encoding]::UTF8.GetString($Indice) | ConvertFrom-Json
    if ($Resumo.name -ne $Nome -or !$Resumo.owner -or $Resumo.profile.name -ne $Apelido -or
        $Resumo.local.ip -ne '127.0.0.1' -or $Resumo.local.port -lt 1024 -or
        $Resumo.policy -ne 'isolated' -or $Resumo.choices.internet -or
        $Resumo.choices.metrics -ne $Medir -or !$Resumo.server) {
        throw 'O indice nao corresponde a sessao de teste.'
    }
    return $Resumo
}

$Criar = @{Create=@{
    name=$Nome; icon=1; policy='isolated'
    channels=@(@{name='Gameplay'; kind='voice'; id=4; icon=2; generation=23})
}}
Start-FluxoPerfilTeste $Criador $Criar @{ip='127.0.0.1'; port=0} $false
$Antes = Read-FluxoIndiceTeste $false
if ((Test-Path -LiteralPath $Metricas) -and @(Get-ChildItem -LiteralPath $Metricas -Filter '*.fmr').Count) {
    throw 'Metrica gravada sem consentimento.'
}
Write-Output 'OK. Servidor isolado salvo, indice protegido e nenhuma coleta.'

Start-FluxoPerfilTeste $Exe @{Saved=@{server=$Antes.server}} $Antes.local $true
$Depois = Read-FluxoIndiceTeste $true
if ($Antes.server -cne $Depois.server) { throw 'A identidade mudou durante a reabertura.' }
$Relatorios = @(Get-ChildItem -LiteralPath $Metricas -File -Filter '*.fmr')
if ($Relatorios.Count -ne 1) { throw 'Falha ao gravar as metricas autorizadas.' }
if (@(Get-ChildItem -LiteralPath $Raiz -File -Recurse -Filter '*.tmp').Count) {
    throw 'Gravacao de teste incompleta.'
}
$Atalho = Join-Path $Servidores 'ultimo.fpr'
if (!(Test-Path -LiteralPath $Atalho -PathType Leaf)) { throw 'Atalho local ausente.' }
$Chave = [Security.Cryptography.ProtectedData]::Unprotect(
    [IO.File]::ReadAllBytes($Atalho), [Text.Encoding]::UTF8.GetBytes('Fluxo/P2P/recent/1'),
    [Security.Cryptography.DataProtectionScope]::CurrentUser)
if ($Chave.Length -ne 32) { throw 'Atalho protegido incorreto.' }
Write-Output 'OK. O Fluxo reabriu a identidade, protegeu o ultimo acesso e gravou a sessao autorizada.'
Remove-Item -LiteralPath $Raiz -Recurse -Force
