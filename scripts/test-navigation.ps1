# Teste de interface do build de desenvolvimento. Nao usa o perfil real,
# o microfone, o mouse do Windows ou credenciais de outros participantes.
# Coloque ffmpeg.exe na mesma pasta do executavel para o video sintetico.
param(
    [string]$Executavel = (Join-Path (Split-Path $PSScriptRoot -Parent) 'target\debug\moxim.exe'),
    [switch]$Manter
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Executavel).Path
$Raiz = Join-Path $env:TEMP ('Manga-Navegacao-' + [Guid]::NewGuid().ToString('N'))
$Lab = Join-Path $Raiz 'MoximStudio-QA'
$Resultados = Join-Path $Lab 'navigation.jsonl'
$null = New-Item -ItemType Directory -Path $Lab
$Inalterado = Join-Path $Lab 'salas.json'
[IO.File]::WriteAllText($Inalterado,'legacy sentinel')
$Cenarios = @{}
function Invoke-MangaNavigation([string]$Teste, [string]$Extra = '', [string]$Config = '') {
    $Inicio = New-Object Diagnostics.ProcessStartInfo
    $Inicio.FileName = $Exe
    $Inicio.Arguments = "--qa --test=p2p-$Teste $Extra"
    $Inicio.WorkingDirectory = Split-Path $Exe -Parent
    $Inicio.UseShellExecute = $false
    $Inicio.RedirectStandardInput = [bool]$Config
    $Inicio.CreateNoWindow = $true
    $Inicio.EnvironmentVariables['LOCALAPPDATA'] = $Raiz
    $Processo = [Diagnostics.Process]::Start($Inicio)
    $Titulo = if ($Config) { 'Manga *P2P' } else { 'Manga' }
    $Janela = [IntPtr]::Zero
    $Tempo = [Diagnostics.Stopwatch]::StartNew()
    try {
        if ($Config) {
            $Processo.StandardInput.WriteLine($Config)
            $Processo.StandardInput.Close()
        }
        $TempoMaximo = if ($Teste -eq 'soundboard') { 90 } else { 55 }
        while (!$Processo.WaitForExit(200)) {
            $Processo.Refresh()
            if ($Tempo.Elapsed.TotalSeconds -gt $TempoMaximo) { throw "Tempo excedido em $Teste" }
            # A inicializacao WGL pode usar uma janela temporaria sem titulo.
            if ($Processo.MainWindowHandle -eq [IntPtr]::Zero -or $Processo.MainWindowTitle -cnotlike $Titulo) { continue }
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
            # Clicks use a synthetic microphone. A second voice session or an
            # open input outside a call is always a failure.
            if ($Fase.mics -gt $Fase.voices -or $Fase.voices -gt 1 -or $Fase.unreadable) { throw "Estado invalido em $($Fase.tag)" }
            if ($Fase.tag -ne 'board-left' -and $Teste -in @('quick','screens','centered','sidebar','soundboard','soundboard-saved','soundboard-recovery','wall','wall-saved','wall-gallery','wall-member') -and ($Fase.voices -ne 1 -or $Fase.calling -ne 1 -or $Fase.reconnects -ne 0)) {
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
function Assert-MangaState([string]$Fase, [hashtable]$Valores) {
    $Estado = $Cenarios[$Fase]
    if (!$Estado) { throw "Fase ausente em $Fase" }
    foreach ($Item in $Valores.GetEnumerator()) {
        $Atual = $Estado.($Item.Key)
        if ($null -eq $Atual -or $Atual -ne $Item.Value) {
            throw "Falha em $Fase, $($Item.Key) era $Atual, esperado $($Item.Value)"
        }
    }
}
Invoke-MangaNavigation 'nav'
Assert-MangaState inicio @{saved=0;open=0;active=0}
Assert-MangaState primeiro @{saved=1;active=1;connected=1;calling=0}
Assert-MangaState chamada @{active=1;calling=1;mics=1;micStatus='Microfone ligado'}
Assert-MangaState outra-equipe @{saved=2;active=2;connected=2;calling=1;messages=0}
Assert-MangaState confirmar-troca @{active=2;calling=1;modal=$true}
Assert-MangaState voltar-norte @{active=1;calling=1;modal=$false}
Assert-MangaState chat-norte @{active=1;calling=1;drafts=0;messages=1}
Assert-MangaState rascunho-sul @{active=2;calling=1;drafts=1;messages=0}
Assert-MangaState mudou-chamada @{active=2;calling=2;voices=1;mics=1;micStatus='Microfone ligado'}
Assert-MangaState inicio-em-chamada @{active=0;calling=2}
Assert-MangaState retomou-chamada @{active=2;calling=2;mics=1}
foreach ($Tag in @('mic-silenciado','retomou-silenciado','silenciou-pelo-aviso')) {
    Assert-MangaState $Tag @{active=2;calling=2;mics=0;micStatus='Microfone silenciado'}
}
Assert-MangaState reativou-pelo-aviso @{active=2;calling=2;mics=1;micStatus='Microfone ligado'}
Assert-MangaState saiu-da-voz @{active=2;voices=0;mics=0}
Assert-MangaState entrou-de-novo @{active=2;calling=2;mics=1;micStatus='Microfone ligado'}
$Servidores = Join-Path $Lab 'Servidores'
$Antes = @(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2' | Select-Object -ExpandProperty Name)
if ($Antes.Count -ne 2) { throw 'Perfis ausentes' }
Invoke-MangaNavigation 'resume'
Assert-MangaState salvos @{recent=2;saved=2;active=0;open=0;voices=0;modal=$false}
Assert-MangaState reabriu-sul @{active=2;connected=1;messages=0;drafts=0;modal=$false}
Assert-MangaState reabriu-norte @{active=1;connected=2;messages=1;drafts=0;modal=$false}
Assert-MangaState convites @{modal=$true}
Assert-MangaState entrar @{modal=$true}
$Depois = @(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2' | Select-Object -ExpandProperty Name)
if (Compare-Object $Antes $Depois) { throw 'As identidades mudaram depois de reabrir o Manga' }
Invoke-MangaNavigation 'sidebar' '--qa-save-media'
Assert-MangaState sidebar @{memberCount=3;remoteAway=1;membersOpen=$false;directView=$false}
Assert-MangaState member-profile @{modal=$true;directView=$false;memberPhotos=1;wind=0}
Assert-MangaState wind-reduction @{modal=$true;memberPhotos=1;wind=1}
Assert-MangaState unread-private @{privateUnread=2;directView=$false}
Assert-MangaState private-chat @{direct=$true;privateMessages=2;privateUnread=1;threadDraft=$false;typing=$false}
Assert-MangaState other-person @{direct=$true;privateMessages=1;privateUnread=0;threadDraft=$false}
Assert-MangaState saved-draft @{direct=$true;privateMessages=2;threadDraft=$true}
Assert-MangaState no-contacts @{active=2;memberCount=1;directView=$true;direct=$false;privateUnread=0;privateMessages=0;drafts=0}
Assert-MangaState no-global-chat @{active=0;memberCount=0;directView=$false;privateUnread=0;privateMessages=0;drafts=0}
Assert-MangaState return-private @{active=1;memberCount=3;direct=$true;privateMessages=2;threadDraft=$true}
Assert-MangaState return-public @{directView=$false;threadDraft=$false;drafts=1}
Assert-MangaState recent-private @{direct=$true;threadDraft=$true;privateMessages=2}
Assert-MangaState public-text @{directView=$false;membersOpen=$false;messages=1;threadDraft=$false}
Assert-MangaState scroll-channels @{membersOpen=$false;memberCount=3}
Assert-MangaState filtered-members @{membersOpen=$true;matches=1}
Assert-MangaState channels-tab @{membersOpen=$false;directView=$false}
Assert-MangaState sidebar-keyboard @{membersOpen=$true;matches=3}
Assert-MangaState keyboard-back @{membersOpen=$false}
Assert-MangaState before-departure @{memberCount=3;direct=$true;threadDraft=$true}
Assert-MangaState after-departure @{memberCount=3;wind=0;memberPhotos=1;offline=2;direct=$true;privateMessages=2;drafts=1;privateUnread=0}
Invoke-MangaNavigation 'sidebar-saved' '--qa-save-media'
Assert-MangaState fresh-channels @{active=2;membersOpen=$false}
Assert-MangaState other-channels @{active=1;membersOpen=$false;drafts=0;directView=$false}
Assert-MangaState same-members @{active=2;membersOpen=$true;directView=$false}
Invoke-MangaNavigation 'sidebar-overflow' '--qa-save-media --size=930x610'
Assert-MangaState hidden-unread @{memberCount=9;offline=2;privateUnread=6;membersScrolled=$false;calling=1}
Assert-MangaState revealed-unread @{memberCount=9;offline=2;privateUnread=5;membersScrolled=$true;privateMessages=1;direct=$true;calling=1}
Assert-MangaState roster-default @{memberCount=9;offline=2;membersOpen=$false;directView=$false;calling=1}
# The updater in these isolated scenarios has no network channel or payload.
Invoke-MangaNavigation 'update-default'
Assert-MangaState updates-home @{modal=$false;updatePhase='automatic'}
Assert-MangaState updates-automatic @{settings='updates';updatePhase='automatic'}
Assert-MangaState manual-check @{settings='updates';updatePhase='manual'}
Assert-MangaState updates-checking @{settings='updates';updatePhase='checking'}
Assert-MangaState updates-cancelled @{settings='updates';updatePhase='manual'}
Assert-MangaState updates-downloading @{settings='updates';updatePhase='downloading'}
Assert-MangaState updates-ready @{settings='updates';updatePhase='ready'}
Assert-MangaState updates-on-exit @{settings='updates';updatePhase='on-exit'}
Assert-MangaState updates-deferred @{settings='updates';updatePhase='ready'}
Assert-MangaState updates-closed @{modal=$false;updatePhase='ready'}
Invoke-MangaNavigation 'update-compact' '--size=930x610'
Assert-MangaState updates-small @{modal=$false;updatePhase='offline'}
Assert-MangaState offline-build @{settings='updates';updatePhase='offline'}
foreach ($Tour in @('tour', 'tour-still')) {
    $Opcoes = if ($Tour -eq 'tour') { '' } else { '--size=930x610' }
    Invoke-MangaNavigation $Tour $Opcoes
    foreach ($Pagina in @('profile','mic','voice','output','video','sounds','keys','updates','storage','network','privacy','appearance','language')) {
        Assert-MangaState "tour-$Pagina" @{settings=$Pagina;settingsMoved=($Tour -eq 'tour')}
        Assert-MangaState "find-$Pagina" @{settings=$Pagina;settingsMoved=($Tour -eq 'tour')}
    }
}
Invoke-MangaNavigation 'filters' '--qa-save-media --size=930x610'
foreach ($Tag in @('voz-focada','voz-direta','voz-sem-eco','voz-sem-ganho','voz-padrao','voz-personalizada','voz-teste','voz-mantida')) {
    Assert-MangaState $Tag @{calling=1;voices=1;reconnects=0;mics=0}
}
Assert-MangaState voz-focada @{settings='voice';voiceMode='Focused';isolation=$true;echo=$true;gain=$true}
Assert-MangaState voz-direta @{voiceMode='Direct';isolation=$false;echo=$false;gain=$false}
Assert-MangaState voz-sem-eco @{voiceMode='Custom';isolation=$true;echo=$false;gain=$true}
Assert-MangaState voz-sem-ganho @{voiceMode='Custom';isolation=$true;echo=$false;gain=$false}
Assert-MangaState voz-padrao @{voiceMode='Focused';isolation=$true;echo=$true;gain=$true}
Assert-MangaState voz-personalizada @{voiceMode='Custom';isolation=$true;echo=$false;gain=$false}
Assert-MangaState voz-teste @{settings='mic';preview='Idle'}
Assert-MangaState voz-mantida @{modal=$false}
Invoke-MangaNavigation 'filters-saved' '--qa-save-media --size=930x610'
Assert-MangaState voz-salva @{settings='voice';voiceMode='Custom';isolation=$true;echo=$false;gain=$false}
Assert-MangaState voz-restaurada @{voiceMode='Focused';isolation=$true;echo=$true;gain=$true}
Invoke-MangaNavigation 'talk' '--qa-save-media --size=930x610'
Assert-MangaState tecla-inicio @{mics=1;settings='keys';calling=1;pushToTalk=$false;talkChanged=$false;gameKeys=$false}
Assert-MangaState tecla-ativa @{settings='keys';calling=1;pushToTalk=$true;talkChanged=$true;gameKeys=$false}
Assert-MangaState tecla-chamada @{calling=1;mics=0;pushToTalk=$true;talkChanged=$true;modal=$false;reconnects=0}
Assert-MangaState tecla-outro @{active=2;calling=1;pushToTalk=$true;talkChanged=$true;reconnects=0}
Invoke-MangaNavigation 'talk-saved' '--qa-save-media'
Assert-MangaState tecla-salva @{settings='keys';pushToTalk=$true;talkChanged=$true}
Assert-MangaState tecla-desligada @{settings='keys';pushToTalk=$false;talkChanged=$false}
Invoke-MangaNavigation 'quick' '--qa-save-media --size=930x610'
Assert-MangaState rapido-ao-entrar @{mics=1;micStatus='Microfone ligado';deaf=$false}
Assert-MangaState rapido-barra @{mics=0;micStatus='Microfone silenciado';deaf=$false;quickAudio='closed'}
Assert-MangaState rapido-entrada @{quickAudio='input';inputVolume=100;outputVolume=100;inputLevel=$false;mics=0;modal=$false}
Assert-MangaState rapido-dispositivos @{quickAudio='inputs';mics=0}
Assert-MangaState rapido-perfis @{quickAudio='profiles';mics=0;inputSelected=$true}
Assert-MangaState rapido-direto @{quickAudio='input';voiceMode='Direct';mics=0}
Assert-MangaState rapido-nivel @{quickAudio='input';inputLevel=$true;mics=1}
Assert-MangaState rapido-entrada-zero @{inputVolume=0;micStatus='Entrada em 0%';outputVolume=100;mics=1;inputLevel=$false}
Assert-MangaState rapido-ajustar-zero @{settings='mic';inputVolume=0;quickAudio='closed';mics=1}
Assert-MangaState rapido-entrada-dupla @{inputVolume=200;outputVolume=100;mics=1;inputLevel=$true}
Assert-MangaState rapido-entrada-meio @{inputVolume=100;outputVolume=100;mics=1}
Assert-MangaState rapido-trocou-ativo @{quickAudio='input';inputSelected=$false;mics=1;inputLevel=$true}
Assert-MangaState rapido-saida @{quickAudio='output';mics=1;inputSelected=$true;deaf=$false}
Assert-MangaState rapido-saidas @{quickAudio='outputs';outputSelected=$false}
Assert-MangaState rapido-saida-zero @{quickAudio='output';inputVolume=100;outputVolume=0;mics=1;deaf=$false;outputSelected=$true}
Assert-MangaState rapido-saida-dupla @{inputVolume=100;outputVolume=200;mics=1;voiceVolume=100;gameVolume=80}
Assert-MangaState rapido-saida-meio @{inputVolume=100;outputVolume=100;mics=1}
Assert-MangaState rapido-painel-saida @{settings='output';quickAudio='closed';outputVolume=50;mics=1}
Assert-MangaState rapido-sem-som @{deaf=$true;mics=0;outputVolume=50;quickAudio='closed'}
Assert-MangaState rapido-perfil-mic @{quickAudio='input';deaf=$false;mics=1;inputLevel=$true}
Assert-MangaState rapido-painel-mic @{settings='mic';quickAudio='closed';mics=1}
Assert-MangaState rapido-perfil-fone @{quickAudio='output';outputVolume=50;inputVolume=200;mics=0}
Assert-MangaState rapido-perfil-entrada @{quickAudio='input';inputLevel=$false;mics=0}
Assert-MangaState rapido-duplo-clique @{quickAudio='input';inputVolume=100;outputVolume=50}
Assert-MangaState rapido-teclado @{quickAudio='input';inputVolume=101;outputVolume=50}
Assert-MangaState rapido-inicio @{quickAudio='input';inputVolume=0;outputVolume=50}
Assert-MangaState rapido-fechado @{quickAudio='closed';inputVolume=200;outputVolume=50;mics=0}
Assert-MangaState atalho-mic-ativo @{mics=1;deaf=$false}
Assert-MangaState atalho-mic-silenciado @{mics=0;deaf=$false}
Assert-MangaState rapido-fone-silenciado @{quickAudio='closed';deaf=$true;mics=0}
Assert-MangaState rapido-fone-ativo @{quickAudio='closed';deaf=$false;mics=0}
Invoke-MangaNavigation 'quick-saved' '--qa-save-media --size=930x610'
Assert-MangaState rapido-reaberto @{inputVolume=200;outputVolume=50;voiceMode='Direct';inputSelected=$true;outputSelected=$true}
Assert-MangaState rapido-restaurou-entrada @{inputVolume=100;outputVolume=50;inputSelected=$false;outputSelected=$true;voiceMode='Focused'}
Assert-MangaState rapido-restaurou-saida @{inputVolume=100;outputVolume=100;inputSelected=$false;outputSelected=$false}
Invoke-MangaNavigation 'voice' '--qa-save-media'
Assert-MangaState audio-chamada @{calling=1;modal=$true;isolation=$true}
Assert-MangaState audio-direto @{calling=1;modal=$true;isolation=$false}
Assert-MangaState audio-microfone @{calling=1;modal=$true;isolation=$false}
Assert-MangaState audio-gravando @{calling=1;preview="Recording";previewIsolation=$false}
Assert-MangaState audio-amostra @{calling=1;preview="Ready"}
Assert-MangaState audio-ouvindo @{calling=1;preview="Playing";previewIsolation=$true;isolation=$true}
Assert-MangaState audio-com-filtro @{calling=1;preview="Ready"}
Assert-MangaState audio-descartado @{calling=1;preview="Idle";modal=$true}
Assert-MangaState audio-aplicado @{calling=1;modal=$false;isolation=$true}
Assert-MangaState audio-personalizado @{calling=1;modal=$true;isolation=$false}
Invoke-MangaNavigation 'voice-saved' '--qa-save-media'
Assert-MangaState audio-reaberto @{active=1;modal=$true;isolation=$false;preview="Idle"}
Assert-MangaState audio-padrao @{active=1;modal=$false;isolation=$true}
Assert-MangaState audio-outro-servidor @{active=2;isolation=$true}
Invoke-MangaNavigation 'live-edit' '--qa-save-media'
foreach ($Tag in @('ajustes-ao-vivo','entrada-ao-vivo','saida-ao-vivo','video-ao-vivo','perfil-ao-vivo',
                   'chamada-mantida','padrao-durante-chamada','volume-herdado')) {
    Assert-MangaState $Tag @{calling=1;voices=1;broadcasts=1;reconnects=0;mics=1}
}
Assert-MangaState ajustes-ao-vivo @{liveHeight=1080;liveFps=60}
Assert-MangaState rapido-transmitindo @{quickAudio='input';calling=1;broadcasts=1;reconnects=0;mics=1}
Assert-MangaState entrada-ao-vivo @{settings="mic";isolation=$false;inputSelected=$true}
Assert-MangaState saida-ao-vivo @{settings="output";outputSelected=$true;voiceVolume=50}
Assert-MangaState video-ao-vivo @{settings="video";liveHeight=720;liveFps=30}
Assert-MangaState perfil-ao-vivo @{settings="profile";avatar=2;testAlias=$true}
Assert-MangaState chamada-mantida @{modal=$false}
Assert-MangaState padrao-durante-chamada @{active=0;gameVolume=25;voiceVolume=100;isolation=$true}
Assert-MangaState volume-herdado @{active=1;gameVolume=25;voiceVolume=50;isolation=$false}
Invoke-MangaNavigation 'live-saved' '--qa-save-media'
Assert-MangaState sala-restaurada @{active=1;inputSelected=$true;outputSelected=$true;voiceVolume=50;gameVolume=25;isolation=$false;avatar=2;testAlias=$true;height=720;fps=30}
Assert-MangaState padroes-restaurados @{inputSelected=$false;outputSelected=$false;voiceVolume=100;gameVolume=25;isolation=$true;height=1080;fps=60;avatar=2;testAlias=$true}
if (Test-Path (Join-Path $Servidores '*.fpc')) {throw 'Preferencias locais nao foram removidas'}
Invoke-MangaNavigation 'preferences' '--qa-save-media'
Assert-MangaState painel-perfil @{settings="profile";testAlias=$false}
Assert-MangaState painel-nome @{settings="profile";testAlias=$true;avatar=2}
Assert-MangaState painel-busca @{settings="mic"}
Assert-MangaState painel-entrada @{settings="mic";inputSelected=$true;isolation=$false}
Assert-MangaState painel-saida @{settings="output";voiceVolume=40;gameVolume=50;outputSelected=$true}
Assert-MangaState painel-video @{settings="video";height=720;fps=30;cursor=$false;chatOpen=$false}
Assert-MangaState painel-atalhos @{settings="keys";gameKeys=$true}
Assert-MangaState painel-atualizacoes @{settings="updates"}
Assert-MangaState painel-fechado @{modal=$false}
Invoke-MangaNavigation 'preferences-small' '--qa-save-media --size=930x610'
Assert-MangaState painel-reaberto @{settings="profile";testAlias=$true;avatar=2;voiceVolume=40;gameVolume=50;inputSelected=$true;outputSelected=$true;isolation=$false;height=720;fps=30;gameKeys=$true;cursor=$false;chatOpen=$false}
Assert-MangaState busca-compacta @{settings="output"}
Assert-MangaState busca-vazia @{settings="empty"}
Assert-MangaState microfone-compacto @{settings="mic"}
Assert-MangaState video-compacto @{settings="video"}
Assert-MangaState atalhos-compactos @{settings="keys"}
Assert-MangaState compacto-fechado @{modal=$false}
Assert-MangaState busca-audio @{settings="output"}
Assert-MangaState busca-proximo @{settings="mic"}
Assert-MangaState busca-anterior @{settings="output"}
Assert-MangaState editando-ao-sair @{settings="profile";testAlias=$true}
if ((Test-Path (Join-Path $Lab 'perfil.json')) -or !(Test-Path (Join-Path $Lab 'perfil.mgp'))) { throw 'Perfil sem protecao' }
Invoke-MangaNavigation 'profile-read' '--qa-save-media'
Assert-MangaState profile-read @{nameSaved=$true}
Invoke-MangaNavigation 'sounds' '--qa-save-media'
Assert-MangaState sons-iniciais @{settings='sounds';sounds=8;soundVolume=50}
Assert-MangaState sons-desligados @{sounds=0;soundVolume=25;voiceVolume=40;gameVolume=50}
Assert-MangaState sons-ajustados @{sounds=2;soundVolume=25}
Invoke-MangaNavigation 'sounds-saved' '--qa-save-media --size=930x610'
Assert-MangaState sons-busca @{settings='sounds';sounds=2;soundVolume=25}
Assert-MangaState sons-salvos @{settings='sounds';sounds=2;soundVolume=25}
Assert-MangaState sons-sem-volume @{sounds=2;soundVolume=0;voiceVolume=40;gameVolume=50}
Invoke-MangaNavigation 'rail' '--size=930x610'
Assert-MangaState barra-nome @{active=0;saved=2}
foreach ($Tag in @('barra-voz','barra-engrenagem','barra-microfone','barra-de-volta','barra-trocou','barra-opcoes','barra-retomou','barra-criar','barra-convite')) {
    Assert-MangaState $Tag @{calling=1;voices=1;reconnects=0;mics=1}
}
Assert-MangaState barra-engrenagem @{active=1;settings="profile"}
Assert-MangaState barra-microfone @{active=1;settings="mic"}
Assert-MangaState barra-de-volta @{active=1;modal=$false}
Assert-MangaState barra-trocou @{active=2;modal=$false}
Assert-MangaState barra-opcoes @{active=2;modal=$true}
Assert-MangaState barra-retomou @{active=1;modal=$false}
Assert-MangaState barra-criar @{active=1;modal=$true}
Assert-MangaState barra-convite @{active=1;modal=$true}
Invoke-MangaNavigation 'small' '--size=930x610'
Assert-MangaState compacto-chat @{active=1;messages=1}
Assert-MangaState compacto-voz @{active=1;calling=1}
Assert-MangaState compacto-inicio @{active=0;calling=1}
Assert-MangaState compacto-avancado @{modal=$true}
if (Test-Path (Join-Path $Lab 'Metricas\*.fmr')) { throw 'Coleta ativa sem consentimento' }
Invoke-MangaNavigation 'clear'
Assert-MangaState duas-coletas @{active=0;connected=2;collectors=2;reports=2;modal=$true}
Assert-MangaState apagar-metricas @{collectors=2;reports=2;modal=$true}
Assert-MangaState metricas-apagadas @{connected=2;collectors=0;reports=0;modal=$false}
if (Test-Path (Join-Path $Lab 'Metricas\*.fmr')) { throw 'Registros recriados ao sair' }
Invoke-MangaNavigation 'manage'
Assert-MangaState opcoes-conectado @{modal=$true;connected=1;collectors=0}
Assert-MangaState desconectou @{active=0;open=0;saved=2}
Assert-MangaState preferencias @{modal=$true;open=0}
Assert-MangaState nome-invalido @{modal=$true;saved=2}
Assert-MangaState esqueceu @{modal=$false;saved=1}
Assert-MangaState restante @{active=1;connected=1;saved=1;messages=0}
if (@(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2').Count -ne 1) { throw 'Exclusao incorreta' }
if (Test-Path (Join-Path $Lab 'Metricas\*.fmr')) { throw 'Coleta ativa sem consentimento' }
Invoke-MangaNavigation 'join'
Assert-MangaState conferir-convite @{modal=$true;open=0;saved=1}
Assert-MangaState conectando @{selected=$true;open=1;saved=1;connected=0}
Assert-MangaState inicio-pendente @{selected=$false;open=1;saved=1}
Assert-MangaState retomou-pendente @{selected=$true;open=1;saved=1}
Assert-MangaState cancelou-convite @{selected=$false;open=0;saved=1}
Assert-MangaState entrou-convite @{active=2;open=1;saved=2;connected=1;voices=0}
Assert-MangaState convite-repetido @{active=2;open=1;saved=2;connected=1;modal=$false}
if (@(Get-ChildItem -LiteralPath $Servidores -Filter '*.fp2').Count -ne 2) { throw 'Entrada duplicada' }
Invoke-MangaNavigation 'upload' '--qa-save-media'
Assert-MangaState upload-default @{settings='network';sharePercent=50;pcLimit=20000}
Assert-MangaState upload-raised @{sharePercent=75;pcLimit=30000}
Invoke-MangaNavigation 'upload-saved' '--qa-save-media'
Assert-MangaState upload-saved @{sharePercent=75;pcLimit=30000}
Assert-MangaState upload-unlimited @{sharePercent=0;pcLimit=0}
Invoke-MangaNavigation 'upload-reset' '--qa-save-media'
Assert-MangaState upload-reopened @{sharePercent=0;pcLimit=0}
Assert-MangaState upload-reset @{sharePercent=50;pcLimit=20000}
Assert-MangaState upload-manual @{upload=15;followPC=$false;pcLimit=20000}
Assert-MangaState upload-follow @{followPC=$true;pcLimit=20000}
Assert-MangaState quota-limited @{quota=1024;unlimitedQuota=$false;sharePercent=50}
Assert-MangaState quota-unlimited @{unlimitedQuota=$true;sharePercent=50;followPC=$true}
Assert-MangaState quota-restored @{quota=512;sharePercent=50;followPC=$true}
Assert-MangaState quota-compact @{unlimitedQuota=$true;sharePercent=50}
Assert-MangaState diagnostics-compact @{settings='network';unlimitedQuota=$true}
Assert-MangaState upload-compact @{settings='network';sharePercent=50;pcLimit=20000}
Invoke-MangaNavigation 'personal' '--qa-save-media'
Assert-MangaState network-home @{settings='network';followPC=$true;unlimitedQuota=$true;help='viewing';metrics=$false}
Assert-MangaState network-off @{upload=15;quota=512;help='never'}
Assert-MangaState network-alias @{active=1;owner=$true;testAlias=$true;avatar=3}
Assert-MangaState network-isolated @{settings='network';help='never';metrics=$false;followPC=$true;unlimitedQuota=$true}
Assert-MangaState network-owner @{active=1;owner=$true;adminPanel=$true}
Assert-MangaState network-member @{active=2;owner=$false;adminPanel=$false;metrics=$false}
Assert-MangaState network-personal @{active=2;settings='network';adminPanel=$false;metrics=$false}
Assert-MangaState network-recovery @{active=2;recovery=$true;adminPanel=$false}
Assert-MangaState network-recording @{active=2;metrics=$true;collectors=1}
Assert-MangaState network-reports @{active=2;metricsPanel=$true;adminPanel=$false}
Assert-MangaState network-discard @{active=2;metrics=$false;collectors=0;reports=0}
Assert-MangaState network-shortcut @{active=2;settings='network';adminPanel=$false}
Invoke-MangaNavigation 'personal-saved' '--qa-save-media'
Assert-MangaState network-defaults @{upload=15;quota=512;help='never';metrics=$false}
Assert-MangaState network-role @{active=1;owner=$true;adminPanel=$true;testAlias=$true;avatar=3}
Assert-MangaState network-guest @{active=2;owner=$false;settings='network';adminPanel=$false;metrics=$false}
Assert-MangaState network-search @{settings='network';help='never'}
Assert-MangaState network-small @{settings='network';help='viewing';upload=15;quota=512}
if (Test-Path (Join-Path $Lab 'Metricas\*.fmr')) { throw 'A coleta desativada deixou um registro' }

# Check the measured geometry. The backdrop now fills the whole stage.
function Test-MangaCenter([string]$Tag) {
    $State = $Cenarios[$Tag]
    if (!$State.dockFits -or $State.cardsWidth -le 0 -or
        $State.stageWidth -le $State.dockWidth -or $State.dockWidth -le $State.cardsWidth -or
        [math]::Abs($State.cardsX - $State.stageX) -gt 1 -or
        [math]::Abs($State.dockX - $State.stageX) -gt 1) {
        throw "Cartoes desalinhados em $Tag"
    }
}
function Test-MangaScreens {
    # Keep the new call independent of the preceding profile, devices and layout.
    $Raiz = Join-Path $Lab 'screens'
    $Config = @{
        action=@{ Create=@{ name='Noite de jogos'; icon=1; policy='isolated'; channels=@(
            @{name='geral';kind='text';id=2;icon=0;generation=45},
            @{name='Gameplay';kind='voice';id=3;icon=2;generation=46}
        ) }}
        profile=@{name='Alex';avatar=0}
        local=@{ip='127.0.0.1';port=0}
        choices=@{metrics=$false}
    } | ConvertTo-Json -Depth 8 -Compress
    $Lab = Join-Path $Raiz 'centered\MoximStudio-QA'
    $Resultados = Join-Path $Lab 'navigation.jsonl'
    $Raiz = Split-Path $Lab -Parent
    Invoke-MangaNavigation 'centered' '--p2p --qa-save-media' $Config
    Assert-MangaState center-chat @{people=3;screens=0;chatOpen=$true}
    Assert-MangaState center-wide @{people=3;screens=0;chatOpen=$false}
    Assert-MangaState center-offer @{people=3;screens=1;chatOpen=$true;decoded=0}
    Assert-MangaState center-watching @{people=3;screens=1;watching=720;chatOpen=$true}
    Assert-MangaState center-last @{watching=720;strip=2}
    Assert-MangaState center-first @{watching=720;strip=0}
    foreach ($Tag in @('center-chat', 'center-wide','center-offer','center-watching','center-last','center-first')) {
        Test-MangaCenter $Tag
    }
    if ($Cenarios['center-first'].decoded -le $Cenarios['center-watching'].decoded) {
        throw 'O video parou ao redimensionar ou navegar pelos cartoes'
    }
    $Raiz = Split-Path $Raiz -Parent
    $Lab = Join-Path $Raiz 'MoximStudio-QA'
    $Resultados = Join-Path $Lab 'navigation.jsonl'
    Invoke-MangaNavigation 'screens' '--p2p --qa-save-media' $Config
    foreach ($Tag in @('voice-only','stopped','ended')) {
        Assert-MangaState $Tag @{people=5;chatOpen=$true;decoded=0;broadcasts=0}
        if ($null -ne $Cenarios[$Tag].watching) { throw "Reproducao automatica em $Tag" }
    }
    Assert-MangaState 'voice-only' @{screens=2}
    Assert-MangaState 'stopped' @{screens=2}
    Assert-MangaState 'ended' @{screens=1}
    foreach ($Tag in @('watching-a','start-arrow','start-key','watching-again')) {
        Assert-MangaState $Tag @{people=5;screens=2;watching=720;strip=0}
    }
    foreach ($Tag in @('end-arrow','end-wheel','end-key')) {
        Assert-MangaState $Tag @{people=5;screens=2;watching=720;strip=2}
    }
    Assert-MangaState 'watching-b' @{watching=1080;screens=2}
    Assert-MangaState 'watching-small' @{watching=1080;strip=3;chatOpen=$true}
    Assert-MangaState 'duplex' @{people=5;screens=3;watching=1080;broadcasts=1}
    Assert-MangaState 'still-watching' @{people=5;screens=2;watching=1080;broadcasts=0}
    foreach ($Tag in @('end-key','watching-small','still-watching')) {
        if ($Cenarios[$Tag].decoded -le 0) {throw "Sem quadros recebidos em $Tag"}
    }
    $Fixture = Join-Path $Lab 'qa-photo.png'
    Copy-Item -LiteralPath (Join-Path $Lab 'voice-only.png') -Destination $Fixture
    Invoke-MangaNavigation 'photos' '--qa-save-media'
    Assert-MangaState 'photo-default' @{settings='profile';photo=$false;sharePhoto=$true;downloadPhotos=$true;shareCachedPhotos=$true}
    Assert-MangaState 'crop-profile' @{crop=$true;photo=$false}
    Assert-MangaState 'crop-adjusted' @{crop=$true;photo=$false}
    Assert-MangaState 'crop-cancelled' @{crop=$false;photo=$false;sharePhoto=$false}
    Assert-MangaState 'photo-private' @{settings='profile';photo=$true;sharePhoto=$false}
    Assert-MangaState 'photo-added' @{settings='profile';photo=$true;sharePhoto=$true}
    Assert-MangaState 'file-cache' @{settings='storage';cacheMiB=256;cacheDays=30;photo=$true}
    Assert-MangaState 'file-settings' @{settings='storage';cacheMiB=512;cacheDays=14}
    Assert-MangaState 'file-usage' @{settings='storage';fileRows=2}
    if ($Cenarios['clear-confirm'].cacheBytes -le 0) { throw 'Miniatura ausente antes da limpeza' }
    Assert-MangaState 'file-clear' @{cacheBytes=0;photo=$true}
    Assert-MangaState 'file-compact' @{cacheMiB=512;cacheDays=14;cacheBytes=0;photo=$true}
    Assert-MangaState 'sharing-disabled' @{downloadPhotos=$true;shareCachedPhotos=$false;sharePhoto=$true}
    Assert-MangaState 'photos-disabled' @{downloadPhotos=$false;shareCachedPhotos=$false;downloadSounds=$true;shareCachedSounds=$true}
    Assert-MangaState 'sounds-manual' @{downloadSounds=$false;shareCachedSounds=$true}
    Assert-MangaState 'sounds-private' @{downloadSounds=$false;shareCachedSounds=$false}
    Copy-Item -LiteralPath (Join-Path $Lab 'file-compact.png') -Destination $Fixture -Force
    Invoke-MangaNavigation 'photos-saved' '--qa-save-media'
    Assert-MangaState 'photo-reopened' @{settings='profile';photo=$true;sharePhoto=$true;downloadPhotos=$false;shareCachedPhotos=$false}
    Assert-MangaState 'photo-reopened' @{downloadSounds=$false;shareCachedSounds=$false}
    Assert-MangaState 'sounds-restored' @{downloadSounds=$true;shareCachedSounds=$true;downloadPhotos=$false;shareCachedPhotos=$false}
    Assert-MangaState 'crop-replacement' @{crop=$true;photo=$true}
    Assert-MangaState 'crop-current' @{crop=$true;photo=$true}
    Assert-MangaState 'photo-replaced' @{settings='profile';photo=$true}
    Assert-MangaState 'photo-removed' @{settings='profile';photo=$false}
    Assert-MangaState 'photo-small' @{settings='profile';photo=$false}
    $Original = Join-Path $Lab 'Servidores'
    $Before = @(Get-ChildItem -LiteralPath $Original -File -Filter '*.fp2')
    if ($Before.Count -ne 1) { throw 'Esperado um servidor para testar a pasta' }
    $Hash = (Get-FileHash -LiteralPath $Before[0].FullName).Hash
    Invoke-MangaNavigation 'storage' '--qa-save-media'
    Assert-MangaState 'no-prompt' @{modal=$false;saved=1}
    foreach ($Tag in @('storage-search','storage','destination','moved','storage-small')) {
        Assert-MangaState $Tag @{settings='storage';saved=1}
    }
    $Moved = Join-Path $Lab ('Teste local\Servidores\' + $Before[0].Name)
    if ((Test-Path -LiteralPath $Before[0].FullName) -or (Get-FileHash -LiteralPath $Moved).Hash -ne $Hash) {
        throw 'Arquivo do servidor alterado durante a mudanca de pasta'
    }
}
function Test-MangaSoundboard {
    $Foto = Join-Path $Lab 'screens\MoximStudio-QA\voice-only.png'
    $Raiz = Join-Path $Raiz 'soundboard'
    $Lab = Join-Path $Raiz 'MoximStudio-QA'
    $Resultados = Join-Path $Lab 'navigation.jsonl'
    $null = New-Item -ItemType Directory -Path $Lab
    Copy-Item -LiteralPath $Foto -Destination (Join-Path $Lab 'qa-photo.png')
    # Cabecalho RIFF/WAV e 60 segundos de silencio, 48 kHz mono, 16 bits.
    $Wav = [IO.File]::Create((Join-Path $Lab 'qa-sound.wav'))
    try {
        $Header = [Convert]::FromBase64String('UklGRiTkVwBXQVZFZm10IBAAAAABAAEAgLsAAAB3AQACABAAZGF0YQDkVwA=')
        $Wav.Write($Header, 0, $Header.Length)
        $Wav.SetLength($Header.Length + 60 * 48000 * 2)
    } finally { $Wav.Dispose() }
    Invoke-MangaNavigation 'soundboard' '--qa-save-media --qa-lang=pt-BR'
    Assert-MangaState 'board-library' @{board='library';soundCount=0;categoryCount=3}
    Assert-MangaState 'board-category' @{board='category'}
    Assert-MangaState 'board-created' @{categoryCount=4}
    Assert-MangaState 'board-add' @{board='form'}
    Assert-MangaState 'board-crop' @{board='form';crop=$true}
    Assert-MangaState 'board-photo' @{board='form';crop=$false}
    Assert-MangaState 'board-saved' @{board='library';soundOwner=$true;soundName='Lo-fi';soundFrames=2880000;soundPhoto=1}
    Assert-MangaState 'board-all' @{soundCount=12;categoryCount=4}
    foreach ($Tag in @('board-playing','board-resumed','board-restart','board-fresh')) {
        Assert-MangaState $Tag @{soundState='Reproduzindo';soundName='Decolar';soundOwner=$false}
    }
    foreach ($Tag in @('board-next','board-swap-paused')) {
        Assert-MangaState $Tag @{soundState='Reproduzindo';soundName='Moeda'}
    }
    Assert-MangaState 'board-playing' @{soundLevel=100;boardLevel=100;triggers=0}
    Assert-MangaState 'board-paused' @{soundState='Pausado';soundName='Decolar';soundLevel=200;boardLevel=71}
    Assert-MangaState 'board-next' @{soundLevel=100;boardLevel=71}
    Assert-MangaState 'board-fresh' @{soundLevel=200;boardLevel=71}
    Assert-MangaState 'board-silent' @{soundLevel=0;boardLevel=71}
    Assert-MangaState 'board-edited-guest' @{soundLevel=162;boardLevel=71;triggers=0}
    Assert-MangaState 'board-paused-seek' @{soundState='Pausado';soundName='Decolar'}
    if ($Cenarios['board-paused'].soundPosition -le 0 -or
        $Cenarios['board-resumed'].soundPosition -le $Cenarios['board-paused'].soundPosition -or
        $Cenarios['board-restart'].soundPosition -ge $Cenarios['board-resumed'].soundPosition -or
        $Cenarios['board-paused-seek'].soundPosition -lt 144000 -or
        $Cenarios['board-fresh'].soundPosition -ge 96000) { throw 'Posicao incorreta na previa privada' }
    Assert-MangaState 'board-edit-guest' @{board='form';soundOwner=$false}
    Assert-MangaState 'board-edited-guest' @{board='library';soundOwner=$false;soundName='Voo'}
    Assert-MangaState 'board-permissions' @{board='permissions';soundPerm=$false}
    Assert-MangaState 'board-permissions-saved' @{board='library';soundPerm=$true}
    Assert-MangaState 'board-owner' @{soundOwner=$true;soundState='Pausado';soundName='Lo-fi'}
    Assert-MangaState 'board-adjust' @{crop=$true;soundOwner=$true}
    Assert-MangaState 'board-unchanged' @{crop=$false;soundUnchanged=$true}
    Assert-MangaState 'board-confirm' @{board='remove';soundOwner=$true}
    Assert-MangaState 'board-deleted' @{soundCount=11;soundPhoto=0;triggers=0}
    Assert-MangaState 'board-call' @{soundAdjusting=$false;soundPosition=0;soundLocal=11;effectPlaying=$true;playingEffects=1;triggers=1}
    Assert-MangaState 'board-person' @{mutedEffects=0;wind=0;effectPlaying=$true;playingEffects=2;triggers=2}
    Assert-MangaState 'board-muted' @{mutedEffects=1;wind=0;effectPlaying=$true;playingEffects=1;triggers=2}
    Assert-MangaState 'board-blocked' @{mutedEffects=1;effectPlaying=$true;playingEffects=1;triggers=3}
    Assert-MangaState 'board-other' @{mutedEffects=1;effectPlaying=$true;playingEffects=2;triggers=4}
    Assert-MangaState 'board-unmuted' @{mutedEffects=0;effectPlaying=$true;playingEffects=3;triggers=5}
    Assert-MangaState 'board-stopped' @{mutedEffects=1;wind=0;effectPlaying=$true;triggers=5}
    Assert-MangaState 'board-private' @{mutedEffects=1;soundState='Reproduzindo';effectPlaying=$true;triggers=5}
    Assert-MangaState 'board-expanded' @{mutedEffects=1;effectPlaying=$true;triggers=8}
    Assert-MangaState 'board-maximized' @{board='library';soundCount=11;categoryCount=4;chatOpen=$true}
    Assert-MangaState 'board-no-chat' @{board='library';soundCount=11;chatOpen=$false}
    foreach ($Tag in @('board-library','board-category','board-add','board-permissions','board-confirm','board-expanded','board-maximized','board-no-chat','board-small')) {
        $Fase = $Cenarios[$Tag]
        if ([Math]::Abs($Fase.boardX - $Fase.boardButtonX) -gt 1 -or [Math]::Abs($Fase.boardGap - 10) -gt 1) {
            throw "Painel fora do centro do botao em $Tag"
        }
    }
    Assert-MangaState 'board-small' @{board='library';soundCount=11;categoryCount=4}
    Assert-MangaState 'board-overlap' @{playingEffects=2;triggers=12;soundPosition=0}
    Assert-MangaState 'board-call-paused' @{soundAdjusting=$false;playingEffects=1;pausedEffects=1;triggers=13}
    Assert-MangaState 'board-call-new' @{soundAdjusting=$false;playingEffects=2;pausedEffects=0;triggers=14}
    Assert-MangaState 'board-call-held' @{playingEffects=1;pausedEffects=1;triggers=14}
    Assert-MangaState 'board-call-resume' @{playingEffects=2;pausedEffects=0;triggers=14}
    Assert-MangaState 'board-headphones' @{playingEffects=2;triggers=14;soundState='Reproduzindo'}
    Assert-MangaState 'board-search' @{soundSearch=$true;soundResults=3;soundState='Prévia privada';soundPosition=0;triggers=14}
    Assert-MangaState 'board-cleared' @{soundSearch=$false;soundResults=11;triggers=14}
    Assert-MangaState 'board-key-call' @{soundResults=1;soundAdjusting=$false;triggers=15}
    Assert-MangaState 'board-key-preview' @{soundName='Voo';soundState='Reproduzindo';triggers=15}
    Assert-MangaState 'board-key-pause' @{soundName='Voo';soundState='Reproduzindo';triggers=15;playingEffects=0}
    Assert-MangaState 'board-before-leave' @{soundAdjusting=$false;soundPosition=0;triggers=16;playingEffects=1;pausedEffects=0}
    Assert-MangaState 'board-left' @{calling=0;voices=0;mics=0;modal=$false;playingEffects=0;pausedEffects=0}
    Assert-MangaState 'board-rejoined' @{calling=1;voices=1;board='library';triggers=16;playingEffects=0;pausedEffects=0;soundPosition=0}
    Invoke-MangaNavigation 'soundboard-saved' '--qa-save-media --qa-lang=pt-BR'
    Assert-MangaState 'board-reopened' @{soundCount=11;mutedEffects=1;boardLevel=71;triggers=0}
    Assert-MangaState 'board-cached' @{soundName='Voo';soundLevel=162;boardLevel=71;soundLocal=11;soundState='Reproduzindo';mutedEffects=1}
    Assert-MangaState 'board-offline-person' @{modal=$true;mutedEffects=1;offline=2}
    Assert-MangaState 'board-offline-unmuted' @{modal=$true;mutedEffects=0;directView=$false}
    Assert-MangaState 'board-offline-remuted' @{modal=$true;mutedEffects=1;directView=$false}
    Invoke-MangaNavigation 'soundboard-recovery' '--qa-save-media --qa-lang=pt-BR'
    Assert-MangaState 'board-manual' @{settings='storage';downloadSounds=$false}
    Assert-MangaState 'board-remote' @{people=3;soundRemote=1;soundLocal=11;downloadSounds=$false}
    Assert-MangaState 'board-offline' @{people=2;soundOffline=1;soundRemote=0}
    Assert-MangaState 'board-helper' @{people=2;soundRemote=1;downloadSounds=$false}
    Assert-MangaState 'board-click-download' @{soundLocal=12;soundRemote=0;downloadSounds=$false;triggers=0;soundPosition=0}
    Assert-MangaState 'board-neither' @{downloadSounds=$false;shareCachedSounds=$false}
    Assert-MangaState 'board-download-only' @{downloadSounds=$true;shareCachedSounds=$false}
    Assert-MangaState 'board-auto' @{downloadSounds=$true;shareCachedSounds=$true}
    Assert-MangaState 'board-recovered' @{people=2;soundLocal=12;soundRemote=0;triggers=0}
    Assert-MangaState 'board-hear-copy' @{people=2;soundName='Campainha';soundState='Reproduzindo';triggers=0}
}
function Test-MangaWalls {
    $Foto = Join-Path $Lab 'screens\MoximStudio-QA\voice-only.png'
    $Raiz = Join-Path $Raiz 'walls'
    $Lab = Join-Path $Raiz 'MoximStudio-QA'
    $Resultados = Join-Path $Lab 'navigation.jsonl'
    $null = New-Item -ItemType Directory -Path $Lab
    $Fixture = Join-Path $Lab 'qa-photo.png'
    Copy-Item -LiteralPath $Foto -Destination $Fixture
    $Config = @{
        action=@{ Create=@{ name='Noite de jogos'; icon=1; policy='isolated'; channels=@(
            @{name='geral';kind='text';id=2;icon=0;generation=45},
            @{name='Gameplay';kind='voice';id=3;icon=2;generation=46},
            @{name='Resenha';kind='voice';id=4;icon=3;generation=47}
        ) }}
        profile=@{name='Alex';avatar=0}
        local=@{ip='127.0.0.1';port=0}
        choices=@{metrics=$false}
    } | ConvertTo-Json -Depth 8 -Compress
    Invoke-MangaNavigation 'wall' '--p2p --qa-save-media' $Config
    Assert-MangaState 'wall-default' @{people=3;wallKind='Manga';wallCount=1;wallEditor=$false}
    foreach ($Tag in @('wall-still','wall-single','wall-editor','wall-import','wall-editor-small')) {
        Assert-MangaState $Tag @{wallEditor=$true;wallRunning=$false}
    }
    Assert-MangaState 'wall-wrap' @{wallKind='Manga';wallCount=3;wallIndex=2;wallPaused=$true}
    Assert-MangaState 'wall-aurora' @{wallKind='Aurora';wallIndex=0;wallCount=3;wallRunning=$true;wallSeconds=5;wallShade=25}
    foreach ($Tag in @('wall-farol','wall-cancelled')) {
        Assert-MangaState $Tag @{wallKind='Farol';wallIndex=1;wallPaused=$true;wallRunning=$false;wallEditor=$false}
    }
    Assert-MangaState 'wall-other' @{people=1;wallKind='Manga';wallCount=1;wallShade=10}
    Assert-MangaState 'wall-image' @{people=1;wallKind='Imagem';wallCount=1;wallLoaded=$true}
    Assert-MangaState 'wall-board' @{board='library';boardGap=10;people=3;wallCount=3}
    foreach ($Tag in @('wall-default','wall-aurora','wall-farol','wall-image','wall-max','wall-board','wall-small')) {
        Test-MangaCenter $Tag
        Assert-MangaState $Tag @{wallLoaded=$true}
    }
    Assert-MangaState 'wall-no-chat' @{wallCount=3;chatOpen=$false;wallRunning=$true}
    Assert-MangaState 'wall-live' @{wallCount=3;watching=720;wallRunning=$false}
    Assert-MangaState 'wall-continued' @{wallCount=3;screens=0;wallRunning=$true}
    Test-MangaCenter 'wall-live'
    # Reopen without the source file. Reset only the second channel.
    Remove-Item -LiteralPath $Fixture
    Invoke-MangaNavigation 'wall-saved' '--qa-save-media'
    Assert-MangaState 'wall-local' @{wallKind='Imagem';wallCount=1;wallLoaded=$true}
    Assert-MangaState 'wall-restored' @{wallKind='Manga';wallCount=1;wallShade=10}
    Assert-MangaState 'wall-missing' @{wallEditor=$true;wallError=$true;wallKind='Manga'}
    Assert-MangaState 'wall-batch' @{wallEditor=$true;wallError=$false;wallFirst=5;wallDraftCount=5}
    Assert-MangaState 'wall-page' @{wallEditor=$true;wallFirst=1;wallDraftCount=5}
    Assert-MangaState 'wall-custom-slides' @{wallKind='Imagem';wallLoaded=$true;wallCount=5;wallIndex=0}
    Assert-MangaState 'wall-custom-next' @{wallKind='Imagem';wallLoaded=$true;wallCount=5;wallIndex=1}
    foreach ($Tag in @('wall-saved','wall-unaffected')) {
        Assert-MangaState $Tag @{wallKind='Aurora';wallCount=3;wallLoaded=$true;wallSeconds=5;wallShade=25}
    }

    # A separate owner profile tests the real membership, transfers and
    # moderation. No fixture from the private editor may appear in the queue.
    $Raiz = Join-Path $Raiz 'collective'
    $Lab = Join-Path $Raiz 'MoximStudio-QA'
    $Resultados = Join-Path $Lab 'navigation.jsonl'
    $null = New-Item -ItemType Directory -Path $Lab
    Invoke-MangaNavigation 'wall-gallery' '--p2p --qa-save-media' $Config
    Assert-MangaState 'wall-review' @{wallPending=2;wallApproved=0;wallShared=$false}
    Assert-MangaState 'wall-reviewed' @{wallPending=1;wallApproved=1;wallShared=$false}
    Assert-MangaState 'wall-rejected' @{wallPending=0;wallApproved=1;wallShared=$false}
    foreach ($Tag in @('wall-server-image','wall-server-other','wall-server-still')) {
        Assert-MangaState $Tag @{wallKind='Imagem';wallCount=1;wallShared=$true;wallLoaded=$true}
    }
    Assert-MangaState 'wall-server-first' @{wallKind='Imagem';wallShared=$true;wallCount=2;wallSeconds=5;wallIndex=0}
    Assert-MangaState 'wall-server-next' @{wallKind='Aurora';wallShared=$true;wallCount=2;wallIndex=1}
    Assert-MangaState 'wall-server-revoked' @{wallKind='Manga';wallApproved=0;wallShared=$true}
    Assert-MangaState 'wall-server-local' @{wallKind='Manga';wallApproved=0;wallShared=$false}

    $Raiz = Join-Path $Raiz 'member'
    $Lab = Join-Path $Raiz 'MoximStudio-QA'
    $Resultados = Join-Path $Lab 'navigation.jsonl'
    $null = New-Item -ItemType Directory -Path $Lab
    Copy-Item -LiteralPath $Foto -Destination (Join-Path $Lab 'qa-photo.png')
    Invoke-MangaNavigation 'wall-member' '--qa-save-media'
    Assert-MangaState 'wall-member' @{wallShared=$false;wallPending=0;wallApproved=0}
    Assert-MangaState 'wall-member-pending' @{wallShared=$false;wallPending=1;wallApproved=0}
    foreach ($Tag in @('wall-member-approved','wall-member-locked','wall-member-active')) {
        Assert-MangaState $Tag @{wallShared=$true;wallPending=0;wallApproved=1;wallKind='Imagem';wallShade=25}
    }
    Assert-MangaState 'wall-member-active' @{wallEditor=$false;wallLoaded=$true}
}
Test-MangaScreens
Test-MangaWalls
Test-MangaSoundboard
Write-Output "OK. $($Cenarios.Count) etapas, uma janela por execucao, perfis separados, retorno, voz e remocao local."
if ($Manter) {
    Write-Output $Lab
} else {
    Remove-Item -LiteralPath $Raiz -Recurse -Force
}
