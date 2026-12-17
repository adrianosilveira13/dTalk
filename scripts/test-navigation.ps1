# Teste de interface do build de desenvolvimento. Nao usa o perfil real,
# o microfone, o mouse do Windows ou credenciais de outros participantes.
# Coloque ffmpeg.exe na mesma pasta do executavel para o video sintetico.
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
            # Only the quick-menu trial enables its synthetic tone.
            if (($Fase.mics -and $Teste -ne 'quick') -or $Fase.voices -gt 1 -or $Fase.unreadable) { throw "Estado invalido em $($Fase.tag)" }
            if ($Teste -eq 'quick' -and ($Fase.voices -ne 1 -or $Fase.calling -ne 1 -or $Fase.reconnects -ne 0)) {
                throw "Chamada interrompida em $($Fase.tag)"
            }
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
Invoke-MoximNavigation 'filters' '--qa-save-media --size=930x610'
foreach ($Tag in @('voz-focada','voz-direta','voz-sem-eco','voz-sem-ganho','voz-padrao','voz-personalizada','voz-teste','voz-mantida')) {
    Assert-MoximState $Tag @{calling=1;voices=1;reconnects=0;mics=0}
}
Assert-MoximState voz-focada @{settings='voice';voiceMode='Focused';isolation=$true;echo=$true;gain=$true}
Assert-MoximState voz-direta @{voiceMode='Direct';isolation=$false;echo=$false;gain=$false}
Assert-MoximState voz-sem-eco @{voiceMode='Custom';isolation=$true;echo=$false;gain=$true}
Assert-MoximState voz-sem-ganho @{voiceMode='Custom';isolation=$true;echo=$false;gain=$false}
Assert-MoximState voz-padrao @{voiceMode='Focused';isolation=$true;echo=$true;gain=$true}
Assert-MoximState voz-personalizada @{voiceMode='Custom';isolation=$true;echo=$false;gain=$false}
Assert-MoximState voz-teste @{settings='mic';preview='Idle'}
Assert-MoximState voz-mantida @{modal=$false}
Invoke-MoximNavigation 'filters-saved' '--qa-save-media --size=930x610'
Assert-MoximState voz-salva @{settings='voice';voiceMode='Custom';isolation=$true;echo=$false;gain=$false}
Assert-MoximState voz-restaurada @{voiceMode='Focused';isolation=$true;echo=$true;gain=$true}
Invoke-MoximNavigation 'talk' '--qa-save-media --size=930x610'
Assert-MoximState tecla-inicio @{settings='keys';calling=1;pushToTalk=$false;talkChanged=$false;gameKeys=$false}
Assert-MoximState tecla-ativa @{settings='keys';calling=1;pushToTalk=$true;talkChanged=$true;gameKeys=$false}
Assert-MoximState tecla-chamada @{calling=1;pushToTalk=$true;talkChanged=$true;modal=$false;reconnects=0}
Assert-MoximState tecla-outro @{active=2;calling=1;pushToTalk=$true;talkChanged=$true;reconnects=0}
Invoke-MoximNavigation 'talk-saved' '--qa-save-media'
Assert-MoximState tecla-salva @{settings='keys';pushToTalk=$true;talkChanged=$true}
Assert-MoximState tecla-desligada @{settings='keys';pushToTalk=$false;talkChanged=$false}
Invoke-MoximNavigation 'quick' '--qa-save-media --size=930x610'
Assert-MoximState rapido-barra @{mics=0;deaf=$false;quickAudio='closed'}
Assert-MoximState rapido-entrada @{quickAudio='input';inputVolume=100;outputVolume=100;inputLevel=$false;mics=0;modal=$false}
Assert-MoximState rapido-dispositivos @{quickAudio='inputs';mics=0}
Assert-MoximState rapido-perfis @{quickAudio='profiles';mics=0;inputSelected=$true}
Assert-MoximState rapido-direto @{quickAudio='input';voiceMode='Direct';mics=0}
Assert-MoximState rapido-nivel @{quickAudio='input';inputLevel=$true;mics=1}
Assert-MoximState rapido-entrada-zero @{inputVolume=0;outputVolume=100;mics=1;inputLevel=$false}
Assert-MoximState rapido-entrada-dupla @{inputVolume=200;outputVolume=100;mics=1;inputLevel=$true}
Assert-MoximState rapido-entrada-meio @{inputVolume=100;outputVolume=100;mics=1}
Assert-MoximState rapido-trocou-ativo @{quickAudio='input';inputSelected=$false;mics=1;inputLevel=$true}
Assert-MoximState rapido-saida @{quickAudio='output';mics=1;inputSelected=$true;deaf=$false}
Assert-MoximState rapido-saidas @{quickAudio='outputs';outputSelected=$false}
Assert-MoximState rapido-saida-zero @{quickAudio='output';inputVolume=100;outputVolume=0;mics=1;deaf=$false;outputSelected=$true}
Assert-MoximState rapido-saida-dupla @{inputVolume=100;outputVolume=200;mics=1;voiceVolume=100;gameVolume=80}
Assert-MoximState rapido-saida-meio @{inputVolume=100;outputVolume=100;mics=1}
Assert-MoximState rapido-painel-saida @{settings='output';quickAudio='closed';outputVolume=50;mics=1}
Assert-MoximState rapido-sem-som @{deaf=$true;mics=0;outputVolume=50;quickAudio='closed'}
Assert-MoximState rapido-perfil-mic @{quickAudio='input';deaf=$false;mics=1;inputLevel=$true}
Assert-MoximState rapido-painel-mic @{settings='mic';quickAudio='closed';mics=1}
Assert-MoximState rapido-perfil-fone @{quickAudio='output';outputVolume=50;inputVolume=200;mics=0}
Assert-MoximState rapido-perfil-entrada @{quickAudio='input';inputLevel=$false;mics=0}
Assert-MoximState rapido-duplo-clique @{quickAudio='input';inputVolume=100;outputVolume=50}
Assert-MoximState rapido-teclado @{quickAudio='input';inputVolume=101;outputVolume=50}
Assert-MoximState rapido-inicio @{quickAudio='input';inputVolume=0;outputVolume=50}
Assert-MoximState rapido-fechado @{quickAudio='closed';inputVolume=200;outputVolume=50;mics=0}
Assert-MoximState atalho-mic-ativo @{mics=1;deaf=$false}
Assert-MoximState atalho-mic-silenciado @{mics=0;deaf=$false}
Invoke-MoximNavigation 'quick-saved' '--qa-save-media --size=930x610'
Assert-MoximState rapido-reaberto @{inputVolume=200;outputVolume=50;voiceMode='Direct';inputSelected=$true;outputSelected=$true}
Assert-MoximState rapido-restaurou-entrada @{inputVolume=100;outputVolume=50;inputSelected=$false;outputSelected=$true;voiceMode='Focused'}
Assert-MoximState rapido-restaurou-saida @{inputVolume=100;outputVolume=100;inputSelected=$false;outputSelected=$false}
Invoke-MoximNavigation 'voice' '--qa-save-media'
Assert-MoximState audio-chamada @{calling=1;modal=$true;isolation=$true}
Assert-MoximState audio-direto @{calling=1;modal=$true;isolation=$false}
Assert-MoximState audio-microfone @{calling=1;modal=$true;isolation=$false}
Assert-MoximState audio-gravando @{calling=1;preview="Recording";previewIsolation=$false}
Assert-MoximState audio-amostra @{calling=1;preview="Ready"}
Assert-MoximState audio-ouvindo @{calling=1;preview="Playing";previewIsolation=$true;isolation=$true}
Assert-MoximState audio-com-filtro @{calling=1;preview="Ready"}
Assert-MoximState audio-descartado @{calling=1;preview="Idle";modal=$true}
Assert-MoximState audio-aplicado @{calling=1;modal=$false;isolation=$true}
Assert-MoximState audio-personalizado @{calling=1;modal=$true;isolation=$false}
Invoke-MoximNavigation 'voice-saved' '--qa-save-media'
Assert-MoximState audio-reaberto @{active=1;modal=$true;isolation=$false;preview="Idle"}
Assert-MoximState audio-padrao @{active=1;modal=$false;isolation=$true}
Assert-MoximState audio-outro-servidor @{active=2;isolation=$true}
Invoke-MoximNavigation 'live-edit' '--qa-save-media'
foreach ($Tag in @('ajustes-ao-vivo','entrada-ao-vivo','saida-ao-vivo','video-ao-vivo','perfil-ao-vivo',
                   'chamada-mantida','padrao-durante-chamada','volume-herdado')) {
    Assert-MoximState $Tag @{calling=1;voices=1;broadcasts=1;reconnects=0;mics=0}
}
Assert-MoximState ajustes-ao-vivo @{liveHeight=1080;liveFps=60}
Assert-MoximState rapido-transmitindo @{quickAudio='input';calling=1;broadcasts=1;reconnects=0;mics=0}
Assert-MoximState entrada-ao-vivo @{settings="mic";isolation=$false;inputSelected=$true}
Assert-MoximState saida-ao-vivo @{settings="output";outputSelected=$true;voiceVolume=50}
Assert-MoximState video-ao-vivo @{settings="video";liveHeight=720;liveFps=30}
Assert-MoximState perfil-ao-vivo @{settings="profile";avatar=2;testAlias=$true}
Assert-MoximState chamada-mantida @{modal=$false}
Assert-MoximState padrao-durante-chamada @{active=0;gameVolume=25;voiceVolume=100;isolation=$true}
Assert-MoximState volume-herdado @{active=1;gameVolume=25;voiceVolume=50;isolation=$false}
Invoke-MoximNavigation 'live-saved' '--qa-save-media'
Assert-MoximState sala-restaurada @{active=1;inputSelected=$true;outputSelected=$true;voiceVolume=50;gameVolume=25;isolation=$false;avatar=2;testAlias=$true;height=720;fps=30}
Assert-MoximState padroes-restaurados @{inputSelected=$false;outputSelected=$false;voiceVolume=100;gameVolume=25;isolation=$true;height=1080;fps=60;avatar=2;testAlias=$true}
if (Test-Path (Join-Path $Servidores '*.fpc')) {throw 'Preferencias locais nao foram removidas'}
Invoke-MoximNavigation 'preferences' '--qa-save-media'
Assert-MoximState painel-perfil @{settings="profile";testAlias=$false}
Assert-MoximState painel-nome @{settings="profile";testAlias=$true;avatar=2}
Assert-MoximState painel-busca @{settings="mic"}
Assert-MoximState painel-entrada @{settings="mic";inputSelected=$true;isolation=$false}
Assert-MoximState painel-saida @{settings="output";voiceVolume=40;gameVolume=50;outputSelected=$true}
Assert-MoximState painel-video @{settings="video";height=720;fps=30;cursor=$false;chatOpen=$false}
Assert-MoximState painel-atalhos @{settings="keys";gameKeys=$true}
Assert-MoximState painel-atualizacoes @{settings="updates"}
Assert-MoximState painel-fechado @{modal=$false}
Invoke-MoximNavigation 'preferences-small' '--qa-save-media --size=930x610'
Assert-MoximState painel-reaberto @{settings="profile";testAlias=$true;avatar=2;voiceVolume=40;gameVolume=50;inputSelected=$true;outputSelected=$true;isolation=$false;height=720;fps=30;gameKeys=$true;cursor=$false;chatOpen=$false}
Assert-MoximState busca-compacta @{settings="output"}
Assert-MoximState busca-vazia @{settings="empty"}
Assert-MoximState microfone-compacto @{settings="mic"}
Assert-MoximState video-compacto @{settings="video"}
Assert-MoximState atalhos-compactos @{settings="keys"}
Assert-MoximState compacto-fechado @{modal=$false}
Assert-MoximState busca-audio @{settings="output"}
Assert-MoximState busca-proximo @{settings="mic"}
Assert-MoximState busca-anterior @{settings="output"}
Assert-MoximState editando-ao-sair @{settings="profile";testAlias=$true}
$Perfil = [IO.File]::ReadAllText((Join-Path $Lab "perfil.json")) | ConvertFrom-Json
if ($Perfil.profile.name -cne 'Alex Lima QA') { throw 'Nome pendente nao persistiu ao fechar a janela' }
Invoke-MoximNavigation 'sounds' '--qa-save-media'
Assert-MoximState sons-iniciais @{settings='sounds';sounds=8;soundVolume=50}
Assert-MoximState sons-desligados @{sounds=0;soundVolume=25;voiceVolume=40;gameVolume=50}
Assert-MoximState sons-ajustados @{sounds=2;soundVolume=25}
Invoke-MoximNavigation 'sounds-saved' '--qa-save-media --size=930x610'
Assert-MoximState sons-busca @{settings='sounds';sounds=2;soundVolume=25}
Assert-MoximState sons-salvos @{settings='sounds';sounds=2;soundVolume=25}
Assert-MoximState sons-sem-volume @{sounds=2;soundVolume=0;voiceVolume=40;gameVolume=50}
Invoke-MoximNavigation 'rail' '--size=930x610'
Assert-MoximState barra-nome @{active=0;saved=2}
foreach ($Tag in @('barra-voz','barra-engrenagem','barra-microfone','barra-de-volta','barra-trocou','barra-opcoes','barra-retomou','barra-criar','barra-convite')) {
    Assert-MoximState $Tag @{calling=1;voices=1;reconnects=0;mics=0}
}
Assert-MoximState barra-engrenagem @{active=1;settings="profile"}
Assert-MoximState barra-microfone @{active=1;settings="mic"}
Assert-MoximState barra-de-volta @{active=1;modal=$false}
Assert-MoximState barra-trocou @{active=2;modal=$false}
Assert-MoximState barra-opcoes @{active=2;modal=$true}
Assert-MoximState barra-retomou @{active=1;modal=$false}
Assert-MoximState barra-criar @{active=1;modal=$true}
Assert-MoximState barra-convite @{active=1;modal=$true}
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
