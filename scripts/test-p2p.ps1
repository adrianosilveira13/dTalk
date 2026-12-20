# Windows PowerShell 5.1, PowerShell 7.4+ no Linux. Use uma compilacao de desenvolvimento.
# Gera identidades de teste em uma pasta nova, sem ler o perfil do usuario.
param(
    [ValidateRange(0,3600)] [int]$SegundosMinimizado = 0,
    [string]$RedeLoopback,
    [string]$Executavel
)
$ErrorActionPreference = 'Stop'
$LinuxNativo = [IO.Path]::DirectorySeparatorChar -eq '/'
$Cliente = if ($LinuxNativo) { 'moxim' } else { 'moxim.exe' }
if (!$Executavel) {
    $Executavel = Join-Path (Split-Path $PSScriptRoot -Parent) "target/debug/$Cliente"
}
if ($SegundosMinimizado -gt 0 -and $SegundosMinimizado -lt 10) {
    throw 'Use de 10 a 3600 segundos para testar em segundo plano.'
}
$Exe = (Resolve-Path -LiteralPath $Executavel).Path
if ((Get-Item -LiteralPath $Exe).Name -ne $Cliente) {
    throw "Use o $Cliente gerado por cargo build."
}
$Raiz = Join-Path ([IO.Path]::GetTempPath()) ("Moxim-P2P-" + [Guid]::NewGuid().ToString('N'))
$Saida = Join-Path $Raiz 'MoximStudio-QA'
$Inicio = New-Object System.Diagnostics.ProcessStartInfo
$Inicio.FileName = $Exe
$Inicio.Arguments = '--qa --p2p --test=p2p-host'
$Inicio.WorkingDirectory = Split-Path $Exe -Parent
$Inicio.UseShellExecute = $false
$Inicio.CreateNoWindow = $true
$Inicio.RedirectStandardInput = $true
$Inicio.EnvironmentVariables['MOXIM_QA_MINIMIZED'] = [string]$SegundosMinimizado
$Inicio.EnvironmentVariables.Remove('MOXIM_QA_LOCAL_RELAY')
if ($LinuxNativo) {
    # O Wayland nao informa ao winit se uma janela esta minimizada.
    # So esta medicao opcional precisa da confirmacao real por X11/XWayland.
    if ($SegundosMinimizado -gt 0) {
        if (!$env:DISPLAY) { throw 'O ensaio de minimizacao requer X11 ou XWayland no Linux.' }
        $Inicio.EnvironmentVariables.Remove('WAYLAND_DISPLAY')
        $Inicio.EnvironmentVariables.Remove('WAYLAND_SOCKET')
        $Inicio.EnvironmentVariables['XDG_SESSION_TYPE'] = 'x11'
    }
    # Compartilhar apenas a chave efemera desta rodada permite que o painel
    # local abra as tres sessoes sem consultar o cofre da conta de desktop.
    $null = [IO.Directory]::CreateDirectory($Raiz, [IO.UnixFileMode]448)
    $Inicio.EnvironmentVariables['XDG_DATA_HOME'] = $Raiz
    $Segredo = [Security.Cryptography.RandomNumberGenerator]::GetBytes(32)
    try {
        foreach ($Pasta in @($Saida, "$Saida/p2p-host", "$Saida/p2p-source", "$Saida/p2p-sink")) {
            $null = [IO.Directory]::CreateDirectory($Pasta, [IO.UnixFileMode]448)
            $Temporario = Join-Path $Pasta '.qa-key'
            [IO.File]::WriteAllBytes($Temporario, $Segredo)
            [IO.File]::SetUnixFileMode($Temporario, [IO.UnixFileMode]384)
        }
    } finally {
        [array]::Clear($Segredo, 0, $Segredo.Length)
    }
} else {
    $null = New-Item -ItemType Directory -Path $Raiz
    $Inicio.EnvironmentVariables['LOCALAPPDATA'] = $Raiz
    $Inicio.EnvironmentVariables['PATH'] = "$env:LOCALAPPDATA\Microsoft\WinGet\Links;$env:PATH"
}
$Rede = $null
if ($RedeLoopback) {
    # Apenas credenciais sinteticas do operador local. A etapa de interface
    # confere o endereco e nao usa a area de transferencia do Windows.
    $ArquivoRede = Get-Item -LiteralPath $RedeLoopback
    if ($ArquivoRede.Length -gt 8192) { throw 'Codigo de teste longo demais.' }
    $Inicio.EnvironmentVariables['MOXIM_QA_LOCAL_RELAY'] = '1'
    $Inicio.Arguments = '--qa --test=p2p-network'
    $Bytes = [IO.File]::ReadAllBytes($ArquivoRede.FullName)
    $Importar = [Diagnostics.Process]::Start($Inicio)
    try {
        $Importar.StandardInput.BaseStream.Write($Bytes, 0, $Bytes.Length)
        $Importar.StandardInput.Close()
        if (!$Importar.WaitForExit(15000) -or $Importar.ExitCode -ne 0) {
            $null = $Importar.CloseMainWindow()
            throw 'A janela de importacao nao terminou.'
        }
    } finally {
        $Importar.Dispose()
    }
    $Marca = Join-Path $Saida 'relay-id.txt'
    if (!(Test-Path -LiteralPath $Marca)) { throw "A interface nao escolheu a rede local. Confira as capturas de teste em $Saida" }
    $Rede = [IO.File]::ReadAllText($Marca)
    $Perfis = @(Get-ChildItem -LiteralPath (Join-Path $Saida 'Redes') -Filter '*.frl')
    if ($Perfis.Count -ne 1 -or $Rede -cnotmatch '^[a-zA-Z0-9_-]{43}$') { throw 'Perfil de relay ausente.' }
    foreach ($Papel in @('host', 'source', 'sink')) {
        $Lab = Join-Path $Saida "p2p-$Papel\Redes"
        $null = New-Item -ItemType Directory -Path $Lab -Force
        Copy-Item -LiteralPath $Perfis[0].FullName -Destination $Lab
    }
    $Inicio.Arguments = '--qa --p2p --test=p2p-host'
    Write-Output 'OK. Perfil privado de loopback importado e selecionado na interface.'
}

$Servidor = @{
    name = 'Noite de teste'
    icon = 1
    policy = 'isolated'
    channels = @(
        @{ name='geral'; kind='text'; id=2; icon=0; generation=45 }
        @{ name='Gameplay'; kind='voice'; id=3; icon=2; generation=46 }
    )
}
$Opcoes = @{ metrics=$true }
if ($Rede) {
    $Servidor.policy = 'hybrid'
    $Opcoes.internet = $true
    $Opcoes.relay_only = $true
}
$Pedido = @{
    action = @{ Create = $Servidor }
    profile = @{ name='Alex'; avatar=0 }
    local = @{ ip='127.0.0.1'; port=0 }
    choices = $Opcoes
    network = $Rede
} | ConvertTo-Json -Depth 8 -Compress
$Processo = [Diagnostics.Process]::Start($Inicio)
try {
    $Dados = [Text.Encoding]::UTF8.GetBytes($Pedido)
    $Processo.StandardInput.BaseStream.Write($Dados, 0, $Dados.Length)
    $Processo.StandardInput.Close()
    if (!$Processo.WaitForExit(50000)) {
        $null = $Processo.CloseMainWindow()
        throw 'A janela do proprietario ficou aberta. Confira se usou a versao de desenvolvimento.'
    }
    if ($Processo.ExitCode -ne 0) { throw 'O proprietario nao iniciou corretamente.' }
    if (Test-Path -LiteralPath (Join-Path $Saida 'p2p-host\qa-timeout')) { throw 'Tempo excedido aguardando o receptor de video.' }
} finally {
    $Processo.Dispose()
}

function Read-MoximTrial([string]$Papel) {
    $Arquivo = Join-Path $Saida "p2p-$Papel\ui-events.log"
    if (Test-Path -LiteralPath $Arquivo -PathType Leaf) {
        # O app pode estar adicionando uma nova linha durante a leitura.
        $Moxim = [IO.File]::Open($Arquivo, [IO.FileMode]::Open, [IO.FileAccess]::Read,
            [IO.FileShare]::ReadWrite)
        try {
            $Leitor = [IO.StreamReader]::new($Moxim, [Text.Encoding]::UTF8)
            try { return $Leitor.ReadToEnd() } finally { $Leitor.Dispose() }
        } finally {
            $Moxim.Dispose()
        }
    }
    return ''
}

$Aguardar = [Diagnostics.Stopwatch]::StartNew()
do {
    Start-Sleep -Milliseconds 200
    $Fonte = Read-MoximTrial source
    $Receptor = Read-MoximTrial sink
    if ($Aguardar.Elapsed.TotalSeconds -gt 25) {
        throw "Nao foi possivel confirmar as tres janelas. Confira a compilacao e o FFmpeg. Pasta $Saida"
    }
} until ($Fonte.Contains('p2p-source stable') -and $Receptor.Contains('p2p-sink stable'))

if ((Read-MoximTrial host) -notmatch 'p2p-host before-close .*people=3 connected=true live=Some') {
    throw 'O proprietario nao observou os tres participantes na transmissao.'
}
if ((Read-MoximTrial host) -notmatch 'mutual=1 pairs=1') {
    throw 'A consulta de contatos entre os dois convidados nao foi confirmada na interface.'
}
if ($Fonte -notmatch 'p2p-source stable .*people=2 connected=true live=Some') {
    throw 'A transmissao do convidado foi interrompida.'
}
$Passos = Get-Content -LiteralPath (Join-Path $Saida 'p2p-sink\navigation.jsonl') | ForEach-Object { $_ | ConvertFrom-Json }
$InicioFora = $Passos | Where-Object { $_.tag -eq 'vendo-inicio' }
$FimFora = $Passos | Where-Object { $_.tag -eq 'video-em-segundo-plano' }
$Voltou = $Passos | Where-Object { $_.tag -eq 'continued' }
if (!$InicioFora -or !$FimFora -or !$Voltou -or $InicioFora.active -or $FimFora.active -or
    $InicioFora.calling -ne 1 -or $FimFora.calling -ne 1 -or $Voltou.active -ne 1 -or
    $FimFora.decoded -le $InicioFora.decoded -or $Voltou.decoded -le $FimFora.decoded) {
    throw 'A chamada ou a recepcao do video parou ao voltar para o Inicio.'
}
Write-Output "OK. $($FimFora.decoded - $InicioFora.decoded) quadros recebidos no Inicio durante a saida do proprietario."
$MinhaRede = $Passos | Where-Object { $_.tag -eq 'member-network' }
$Limite = $Passos | Where-Object { $_.tag -eq 'member-limit' }
$Retomou = $Passos | Where-Object { $_.tag -eq 'member-viewing' }
$SemCota = $Passos | Where-Object { $_.tag -eq 'member-uncapped' }
foreach ($Passo in @($MinhaRede, $Limite, $Retomou, $SemCota)) {
    if (!$Passo -or $Passo.owner -or $Passo.adminPanel -or $Passo.settings -ne 'network' -or
        !$Passo.metrics -or $Passo.calling -ne 1 -or $Passo.watching -ne 1080) {
        throw 'Falha ao abrir a rede pessoal de um participante na chamada.'
    }
}
if ($Rede) {
    if ($MinhaRede.help -ne 'viewing' -or $MinhaRede.upload -ne 20 -or $MinhaRede.quota -ne 1024 -or
        $Limite.help -ne 'never' -or $Limite.upload -ne 15 -or $Limite.quota -ne 512 -or
        $Retomou.help -ne 'viewing' -or $Retomou.upload -ne 15 -or $Retomou.quota -ne 512 -or
        !$SemCota.unlimitedQuota -or $SemCota.upload -ne 15 -or $SemCota.help -ne 'viewing' -or
        $SemCota.sharePercent -ne $MinhaRede.sharePercent) {
        throw 'O participante nao conseguiu reduzir a banda, desativar ou retomar o repasse.'
    }
} elseif ($SemCota.unlimitedQuota -or $Retomou.help -ne 'never' -or $Retomou.upload -ne 20 -or $Retomou.quota -ne 1024) {
    throw 'O modo isolado recebeu alteracoes de repasse.'
}
$Anterior = 0
$Relatorio = foreach ($Etapa in @('before-drop', 'after-drop', 'stable')) {
    $Padrao = "p2p-sink $Etapa .*people=(\d+) connected=true live=Some\(Quality \{ height: 1080, fps: 60 \}\).*decoded: ([0-9.]+).*decoded_total: (\d+)"
    if ($Receptor -notmatch $Padrao) { throw "Nenhuma imagem recebida na etapa $Etapa." }
    $Pessoas = [int]$Matches[1]
    $FPS = [double]::Parse($Matches[2], [Globalization.CultureInfo]::InvariantCulture)
    $Total = [int]$Matches[3]
    $Esperado = if ($Etapa -eq 'before-drop') { 3 } else { 2 }
    if ($Pessoas -ne $Esperado -or $FPS -le 0 -or $Total -le $Anterior) {
        throw "Falha de continuidade na etapa $Etapa."
    }
    $Anterior = $Total
    [pscustomobject]@{ Etapa=$Etapa; Pessoas=$Pessoas; FPS=[Math]::Round($FPS,2); Decodificados=$Total }
}
$Relatorio | Format-Table -AutoSize
Write-Output "OK. Voz conectada e video sintetico ativo apos a saida do proprietario. Pasta de teste $Saida"

# A tela inicial pode selecionar os resultados dos tres perfis sinteticos
# criados na mesma conta de teste, sem consultar os dados do usuario.
$Arquivos = Join-Path $Saida 'Metricas'
$null = New-Item -ItemType Directory -Path $Arquivos
foreach ($Papel in @('host', 'source', 'sink')) {
    $Perfil = Join-Path $Saida "p2p-$Papel"
    while ($true) {
        if (Test-Path -LiteralPath (Join-Path $Perfil 'qa-timeout')) { throw "Tempo excedido em $Papel." }
        if (Test-Path -LiteralPath (Join-Path $Perfil 'qa-server-closed')) { break }
        if ($Aguardar.Elapsed.TotalSeconds -gt (55 + $SegundosMinimizado)) { throw "A janela $Papel nao terminou a gravacao." }
        Start-Sleep -Milliseconds 200
    }
    if ($SegundosMinimizado -gt 0 -and $Papel -ne 'host') {
        $Eventos = Read-MoximTrial $Papel
        if ($Eventos -notmatch 'minimized_ms=(\d+) frames=(\d+) restored=true') {
            throw "Sem medicao da janela $Papel em segundo plano."
        }
        $Tempo = [long]$Matches[1]
        $Quadros = [long]$Matches[2]
        if ($Tempo -lt 1000 * $SegundosMinimizado -or $Quadros -le 0) {
            throw "Manga interrompido em segundo plano em $Papel."
        }
        if ($Eventos -notmatch "p2p-$Papel restored .*people=2 connected=true live=Some") {
            throw "Chamada perdida em segundo plano em $Papel."
        }
        $Taxa = [Math]::Round(1000.0 * $Quadros / $Tempo, 2)
        Write-Output "Segundo plano $Papel em $Tempo ms, $Quadros quadros, $Taxa FPS."
    }
    $Registros = @(Get-ChildItem -LiteralPath (Join-Path $Perfil 'Metricas') -Filter '*.fmr')
    if ($Registros.Count -ne 1) { throw "Esperava uma sessao protegida de $Papel." }
    Copy-Item -LiteralPath $Registros[0].FullName -Destination $Arquivos
}

$Inicio.Arguments = '--qa --test=p2p-summary'
$Inicio.RedirectStandardInput = $false
$Processo = [Diagnostics.Process]::Start($Inicio)
try {
    if (!$Processo.WaitForExit(15000) -or $Processo.ExitCode -ne 0) {
        $null = $Processo.CloseMainWindow()
        throw 'A janela de metricas nao concluiu o teste.'
    }
} finally {
    $Processo.Dispose()
}
$Pacote = @(Get-ChildItem (Join-Path $Saida 'Exportacoes\Manga-*\metricas.json'))
if ($Pacote.Count -ne 1) { throw 'Exportacao de teste ausente ou em duplicidade.' }
$Json = [IO.File]::ReadAllText($Pacote[0].FullName) | ConvertFrom-Json
$Tabela = @(Import-Csv -LiteralPath (Join-Path $Pacote[0].DirectoryName 'metricas.csv'))
if ($Json.Count -ne 3 -or @($Tabela[0].PSObject.Properties).Count -ne 55) {
    throw 'O numero de sessoes ou de colunas mudou.'
}
$Sessao = 0
foreach ($Arquivo in @($Pacote[0].FullName, (Join-Path $Pacote[0].DirectoryName 'metricas.csv'))) {
    $Texto = [IO.File]::ReadAllText($Arquivo)
    if (($Rede -and $Texto.Contains($Rede)) -or
        $Texto -cmatch 'P2P(?:N|R)?[12]-|127\.0\.0\.1|Noite de teste|Alex|Marina|Caio') {
        throw 'Informacao privada encontrada no relatorio.'
    }
}
foreach ($Grupo in $Json) {
    $Sessao++
    if ($Grupo.report.run -isnot [string] -or $Grupo.report.run -cne [string]$Sessao) {
        throw 'O identificador de sessao nao foi substituido pelo numero local da exportacao.'
    }
    $Amostras = $Grupo.report.samples
    if ($Rede) {
        if (@($Amostras | Where-Object { $_.gauges.direct -gt 0 }).Count -ne 0 -or
            @($Amostras | Where-Object { $_.gauges.relay -gt 0 }).Count -eq 0) {
            throw 'A sessao nao ficou restrita ao relay de teste.'
        }
    }
    $Linhas = @($Tabela | Where-Object { $_.run -ceq $Grupo.report.run })
    if ($Amostras.Count -lt 1 -or $Linhas.Count -ne $Amostras.Count) { throw 'CSV divergente do JSON.' }
    for ($i = 0; $i -lt $Amostras.Count; $i++) {
        $Video = $Amostras[$i].gauges.video
        $Linha = $Linhas[$i]
        if ([long]$Linha.video_displayed -gt [long]$Linha.video_received) {
            throw 'Contagem de quadros acima dos recebidos.'
        }
        if ($Linha.video_role -eq 'source' -and [long]$Linha.video_displayed -gt 0) {
            throw 'A previa local entrou na contagem do espectador.'
        }
        if ($Linha.video_role -cne [string]$Video.role -or $Linha.video_height -ne [string]$Video.height -or
            $Linha.video_target_fps -ne [string]$Video.target_fps -or $Linha.viewers -ne [string]$Video.viewers -or
            $Linha.first_frame_max_ms -ne [string]$Amostras[$i].first_frame_max_ms -or
            $Linha.decode_interval_max_ms -ne [string]$Amostras[$i].decode_interval_max_ms -or
            $Linha.voice_interval_max_ms -ne [string]$Amostras[$i].voice_interval_max_ms -or
            $Linha.path_to_relay -ne [string]$Amostras[$i].totals.path_to_relay -or
            $Linha.path_to_direct -ne [string]$Amostras[$i].totals.path_to_direct -or
            $Linha.helpers -ne [string]$Video.helpers -or $Linha.elapsed_ms -ne [string]$Amostras[$i].elapsed_ms) {
            throw 'As colunas de midia, rotas ou tempo divergiram do JSON.'
        }
    }
}
$Transmitindo = @($Tabela | Where-Object { $_.video_role -eq 'source' -and [int]$_.viewers -ge 1 -and [long]$_.video_source_bytes -gt 0 })
$Recebendo = @($Tabela | Where-Object { $_.video_role -eq 'viewer' -and [long]$_.video_displayed -gt 0 })
if ($Transmitindo.Count -lt 2 -or $Recebendo.Count -lt 2) { throw 'Faltam amostras de video em atividade.' }
$Continua = @($Recebendo | Where-Object { [int]$_.handovers -ge 1 -and [int]$_.peers -eq 1 })
if ($Continua.Count -lt 2) { throw 'Faltam amostras do convidado apos a saida do proprietario.' }
$IdReceptor = $Continua[0].run
$InicioVideo = @($Tabela | Where-Object { $_.run -ceq $IdReceptor -and $_.first_frame_max_ms -ne '' })
$Intervalos = @($Continua | Where-Object { [long]$_.decode_interval_max_ms -gt 0 })
if ($InicioVideo.Count -ne 1 -or $Intervalos.Count -lt 1) { throw 'Medicoes de decodificacao incompletas.' }
$Maior = ($Intervalos | ForEach-Object { [long]$_.decode_interval_max_ms } | Measure-Object -Maximum).Maximum
Write-Output "Receptor com primeira imagem em $($InicioVideo[0].first_frame_max_ms) ms. Maior intervalo nas amostras apos a saida em $Maior ms."
$Primeira = $Continua[0]
$Ultima = $Continua[-1]
$Duracao = [long]$Ultima.elapsed_ms - [long]$Primeira.elapsed_ms
$Taxa = 1000.0 * ([long]$Ultima.video_displayed - [long]$Primeira.video_displayed) / $Duracao
if ($Duracao -lt 5000 -or $Taxa -le 0) { throw 'Intervalo sem imagens decodificadas.' }
Write-Output "Contagem do decodificador apos a saida do proprietario em $Duracao ms, $([Math]::Round($Taxa,2)) FPS."
Write-Output "OK. Exportacao com 3 sessoes, $($Tabela.Count) amostras e 55 campos. $($Pacote[0].FullName)"

if ($Rede) {
    $Inicio.Arguments = '--qa --test=p2p-sink-saved'
    $Processo = [Diagnostics.Process]::Start($Inicio)
    try {
        if (!$Processo.WaitForExit(25000) -or $Processo.ExitCode -ne 0) {
            $null = $Processo.CloseMainWindow()
            throw 'Falha ao reabrir o perfil de teste.'
        }
    } finally {
        $Processo.Dispose()
    }
    $Reabriu = Get-Content -LiteralPath (Join-Path $Saida 'p2p-sink\navigation.jsonl') |
        ForEach-Object { $_ | ConvertFrom-Json } | Where-Object { $_.tag -eq 'member-reopened' }
    if (!$Reabriu -or $Reabriu.owner -or $Reabriu.settings -ne 'network' -or !$Reabriu.unlimitedQuota -or
        $Reabriu.upload -ne 15 -or $Reabriu.help -ne 'viewing' -or $Reabriu.sharePercent -ne $MinhaRede.sharePercent) {
        throw 'A cota ou a velocidade do participante mudou ao reabrir o servidor.'
    }
    Write-Output 'OK. Sem limite na cota e 15 Mbps no servidor, preservados ao reabrir o Manga.'
}
