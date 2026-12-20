# Testa o executavel de distribuicao com um perfil privado e descartavel.
# A unica estrutura aberta pela DPAPI neste script e o indice de teste.
param(
    [Parameter(Mandatory=$true)][string]$Executavel,
    [string]$VersaoAnterior
)

$ErrorActionPreference = 'Stop'
if ([IO.Path]::DirectorySeparatorChar -ne '\') {
    throw 'Este teste usa o perfil protegido pela DPAPI do Windows.'
}
$Exe = (Get-Item -LiteralPath $Executavel).FullName
if ((Split-Path -Leaf $Exe) -ne 'Manga.exe') { throw 'Use o Manga.exe de distribuicao.' }
Add-Type -AssemblyName System.Security
$Criador = if ($VersaoAnterior) { (Get-Item -LiteralPath $VersaoAnterior).FullName } else { $Exe }
$Raiz = Join-Path $env:TEMP ('Manga-Perfil-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $Raiz
$Original = [IO.Path]::GetFileNameWithoutExtension($Criador)
if ($Original -notin @('Fluxo', 'Moxim', 'Manga')) { throw 'Use a Fluxo, Moxim or Manga baseline.' }
$Servidores = Join-Path $Raiz "$Original\Servidores"
$Metricas = Join-Path $Raiz "$Original\Metricas"
$Nome = 'Arena de homologacao'
$Apelido = 'Perfil temporario'

function Start-MangaPerfilTeste($Programa, $Acao, $Local, [bool]$Medir) {
    $Title = [IO.Path]::GetFileNameWithoutExtension($Programa)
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
            if ($Processo.HasExited) { throw 'O Manga encerrou antes de abrir o servidor.' }
            if ($Tempo.Elapsed.TotalSeconds -gt 18) { throw 'Servidor sem resposta.' }
        } until ($Processo.MainWindowHandle -ne 0 -and $Processo.Responding -and
                 $Processo.MainWindowTitle -like "$Title*P2P*" -and $Tempo.Elapsed.TotalSeconds -ge 2)
        if (!$Processo.CloseMainWindow() -or !$Processo.WaitForExit(12000)) {
            throw 'Falha ao fechar o perfil de teste.'
        }
        if ($Processo.ExitCode -ne 0) { throw 'Saida inesperada do Manga.' }
    } finally {
        if (!$Processo.HasExited) { $null = $Processo.CloseMainWindow() }
        $Processo.Dispose()
    }
}

function Read-MangaIndiceTeste([bool]$Medir) {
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
        $Resumo.profile.avatar -ne 2 -or $Resumo.choices.relay_only -or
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
Start-MangaPerfilTeste $Criador $Criar @{ip='127.0.0.1'; port=0} $false
$Antes = Read-MangaIndiceTeste $false
if (!$VersaoAnterior -and $Antes.icon -ne 1) {
    throw 'O indice novo perdeu o simbolo escolhido pelo proprietario.'
}
if ((Test-Path -LiteralPath $Metricas) -and @(Get-ChildItem -LiteralPath $Metricas -Filter '*.fmr').Count) {
    throw 'Metrica gravada sem consentimento.'
}
Write-Output 'OK. Servidor isolado salvo, indice protegido e nenhuma coleta.'

Start-MangaPerfilTeste $Exe @{Saved=@{server=$Antes.server}} $Antes.local $true
$Depois = Read-MangaIndiceTeste $true
if ($Antes.server -cne $Depois.server) { throw 'A identidade mudou durante a reabertura.' }
if ($Depois.icon -ne 1) { throw 'O simbolo do servidor nao foi recuperado do catalogo assinado.' }
if ($Original -ne 'Manga' -and (Test-Path -LiteralPath (Join-Path $Raiz 'Manga\Servidores'))) {
    throw 'A duplicate Manga profile was created.'
}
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
Write-Output 'OK. O Manga reabriu a identidade, protegeu o ultimo acesso e gravou a sessao autorizada.'
Start-MangaPerfilTeste $Exe @{Saved=@{server=$Depois.server}} $Depois.local $false
$SemColeta = Read-MangaIndiceTeste $false
if ($SemColeta.server -cne $Antes.server -or $SemColeta.icon -ne 1) {
    throw 'A identidade ou o simbolo mudou apos desligar a coleta.'
}
$Preservados = @(Get-ChildItem -LiteralPath $Metricas -File -Filter '*.fmr')
if ($Preservados.Count -ne 1 -or $Preservados[0].Name -cne $Relatorios[0].Name) {
    throw 'Desligar a coleta criou ou removeu o registro anterior.'
}
Write-Output 'OK. Simbolo preservado e nova abertura sem coletar ou apagar dados.'
Remove-Item -LiteralPath $Raiz -Recurse -Force
