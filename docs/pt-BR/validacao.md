# Testes do Manga

## Mensagens de grupo e respostas na versão 2.4.0

- Em perfis descartáveis no Linux, o autor enviou com os outros participantes offline. Uma pessoa recebeu a cópia, reiniciou e a entregou ao último participante depois que o autor saiu. Verificamos autor, horário, edição, exclusão, confirmações, ausência de duplicatas e isolamento de quem estava fora do grupo.
- Repetimos com um pacote de dois arquivos. O primeiro destinatário baixou um arquivo com mais de 10 MiB. Após reiniciar, entregou o cartão e esse arquivo ao terceiro participante. O segundo arquivo ficou sem fonte. Stop preservou o arquivo local.
- Testamos o cenário em que a gravação da fila falha, o descarte de versões antigas, a limpeza do histórico e a separação entre servidor, dispositivo e grupo. Para repetir, use `cargo test --locked -p peer-rooms --test groups` e `cargo test --locked -p peer-rooms --test hub queued_private_batch`.
- Conferimos em Rust e Python os valores de referência das etiquetas por destinatário para mensagens e recibos. O teste de reabertura verifica a remoção das etiquetas das mensagens entregues e a conservação das confirmações. Cópias adulteradas ou fora do grupo foram rejeitadas. Consulte os [testes de interoperabilidade](../protocol/conformance.md) e as [questões de segurança em aberto](../protocol/chat.md#limits-and-pending-review).
- Interrompemos o relay privado local, enviamos texto no grupo e reconectamos os participantes. A entrega do grupo foi retomada sem duplicação e separada das mensagens do canal.
- No Linux e no executável Windows pelo Wine, conferimos a entrega parcial e pendente após reabrir o perfil, um fio com duas respostas e rascunhos independentes, o menu de emoji e o de anexos no chat de uma chamada com três pessoas e os detalhes do PV pelo nome do contato. Para repetir esses cenários, use `python3 scripts/test_desktop.py --suite delivery --lang pt-BR`. O roteiro completo `--suite chat` também os inclui.

## Pacotes e arquivos privados na versão 2.4.0

- No Linux, transferimos 4 GiB + 37 bytes em três fluxos independentes. Comparamos os bytes do avulso, do item selecionado em um pacote e do arquivo no PV. Em outro teste, publicamos uma pasta com 4.096 arquivos e baixamos só o último. Veja [como executar os testes de volume](../protocol/hub.md#interoperability-checks).
- Conferimos pausas, mudanças de seleção, prioridades, retomada depois de reabrir, seed automático, Stop por arquivo, edição, retirada e compatibilidade dos avulsos com a 2.3. Também testamos a interrupção de um relay local.
- No PV, uma terceira pessoa no servidor ficou sem o anúncio e sem os arquivos. Em grupo privado, um dos participantes completou o download a partir de outro depois da saída do autor. Conferimos também a retirada ao excluir a mensagem para todos.
- Os roteiros `python3 scripts/test_desktop.py --suite packages --lang pt-BR` e `python3 scripts/test_desktop.py --suite private_files --lang pt-BR` passaram nos seis idiomas no Linux. Os executáveis para Windows passaram nos dois roteiros em português pelo Wine. Testamos transferências públicas e privadas nos dois sentidos entre Linux e Windows pelo Wine no mesmo computador.
- No Linux, verificamos os estados enviados ao AT-SPI e a saída de fala do Orca em português. Com Tab, Shift+Tab, Espaço e Enter, o leitor anunciou uma pasta parcialmente selecionada, os nomes e tamanhos dos arquivos, o aviso de seed automático e o nome do arquivo ao focar em Stop. Conferimos a mudança para **Voltar a enviar** no hub e no PV. O teste usou áudio virtual.
- No seletor de pastas do Linux, enviamos cinco dos seis arquivos da amostra a um grupo de três pessoas. O cartão apareceu no grupo e o catálogo público ficou inalterado. A prévia do Windows abriu e limpou o perfil temporário no Wine.
- Ainda faltam testes em máquinas físicas distintas com Windows nativo e macOS, incluindo seus leitores de tela e diferentes escalas de interface.

## Hub de arquivos da 2.3.0

- Em um servidor isolado no Linux, transferimos um arquivo de 4 GiB + 37 bytes e comparamos todo o conteúdo. Testamos também o acesso à posição de 1,2 TB em um arquivo esparso. O teste de grande volume usa mais de 8 GiB temporários. Consulte [os comandos de verificação](../protocol/hub.md#interoperability-checks).
- Dois peers com partes complementares terminaram de baixar depois que o seed saiu. Conferimos pausa, reabertura, cancelamento, consentimento para continuar enviando e retirada do anúncio. No teste com relay privado local, o download manteve o progresso durante a queda e retomou pela mesma rota.
- Testamos a troca nos dois sentidos entre o Linux e o executável Windows pelo Wine com pastas separadas no mesmo computador. Os arquivos que já existiam com o mesmo nome foram preservados. O exemplo Python também enviou e recebeu arquivos do exemplo Rust.
- Os roteiros de interface `hub` e `hub_switch` de `scripts/test_desktop.py` passaram em seis idiomas no Linux. O segundo abre outro servidor com uma chamada em andamento. A leitura de disco cheio no roteiro é simulada.

## Soundboard da 2.3.0

- No Linux, o teste de interface `python3 scripts/test_desktop.py --suite trim --lang pt-BR` passou em português, inglês, espanhol, francês, chinês simplificado e japonês. Usamos um perfil temporário em 930 × 610 e áudio sintético. Conferimos arraste, restauração, movimento além do primeiro minuto, entrada por teclado, zoom, prévia privada, reprodução depois de salvar e integridade do arquivo de origem.
- A seleção de 1:12,250 a 1:14,750 em uma gravação de 1:45 gerou 120.000 quadros a 48 kHz, sem disparos na chamada. Também reproduzimos o fluxo no executável para Windows pelo Wine. Para testar em outro sistema, use o mesmo roteiro com um perfil temporário.
- Em MP3, WAV de 24 bits, OGG Vorbis e OGG Opus, os testes cobrem gravações de 1,25 s, 60 s, 60,001 s e 105 s. A seleção continua limitada a 60 s. As prévias do chat mantêm as regras anteriores. Use `scripts/test-sound-import.ps1` para gerar esses arquivos e executar o teste no Windows.

## Avaliação local da versão 2.2.0

- Em perfis descartáveis, testamos canais de texto, chat de voz, PVs e grupos privados, reabertura sem os convidados, busca e exclusão da cópia local. Conferimos o envio e a retirada de votos em uma enquete de dez opções, o encerramento antecipado e o envio sem som.
- Reabrimos um canal com um texto pendente, um rascunho de tópico e uma edição interrompida. Conferimos que as mensagens aceitas pelo aplicativo e os anexos enviados não voltaram ao campo de escrita. A restauração dos privados preservou apenas os anexos marcados para guardar.
- Os testes de interface usam áudio sintético e conexões locais. A execução de um pacote Windows no Wine deixa pendente o teste em um Windows físico. Teste também no Mac com os dispositivos físicos e as permissões de uso diário.

Os resultados abaixo descrevem as versões indicadas. Desde a 2.2.0, as mensagens privadas permanecem no dispositivo após a saída de um participante.

## Verificações da versão 2.0.2

- No Wine, reproduzimos a falha da 2.0.0 com o registro da 1.19.0. No mesmo perfil de teste, depois de arquivar esse registro, o aplicativo baixou a 2.0.1 do GitHub, verificou o instalador e reiniciou na nova versão.
- Antes de mudar o número de versão, testamos o código corrigido com os 17 registros oficiais da 1.4.0 à 1.19.0. Em todos os casos a consulta ao GitHub atualizou o histórico. Repetimos a verificação manual nos ambientes Wine 8 e 10.
- Em um servidor HTTPS de teste, o cliente recusou o índice antigo como fonte de atualização e preservou um histórico inválido. Verificamos a proteção contra arquivos alterados, índices vencidos e versões anteriores.
- Os testes do aplicativo Windows usaram o Wine em Linux. No Wine 8, fechar o painel com Esc após a consulta provocou uma falha em um evento de acessibilidade. A sequência funcionou no Wine 10. A confirmação no Windows nativo continua pendente.

## Verificações da versão 2.0.1

- Em um perfil de teste no Linux, abrimos o seletor de arquivos pelo menu do servidor, carregamos uma foto, aplicamos o recorte e salvamos. Após encerrar e reabrir o cliente, a foto continuou na barra de servidores e no editor. Também testamos trocar o símbolo sem renomear o servidor, cancelar a edição e voltar da foto ao símbolo.
- Em uma rede local de teste, três participantes receberam as mudanças do ícone. Conferimos a entrada de um membro após a troca, a reabertura do servidor e a rejeição de uma foto sem autorização. A versão 2.0.0 continua a exibir o símbolo de reserva.
- Conferimos as oito paletas nos menus, nos painéis e no ícone do aplicativo. Testamos o fundo original e verificamos que uma escolha explícita do proprietário continua valendo.
- Disparamos seis reproduções pelo atalho lateral do Soundboard. Pelo botão central, pausamos três cópias do mesmo efeito. Ao voltar à lateral, as três continuavam pausadas e puderam ser retomadas. A prévia particular permaneceu fora da chamada.
- Testamos o atualizador no Linux com perfis descartáveis, um servidor HTTPS local e uma chave de teste. O ensaio usou um cliente com o novo atualizador e um número de versão anterior. Validamos assinatura inválida, cancelamento, instalação ao sair e reinício pela tela de atualizações. A versão pública 2.0.0 do Linux ainda exige a primeira instalação manual.
- Os testes do executável Windows x64 foram feitos com Wine em Linux. Continuam pendentes os testes com dispositivos físicos em Windows nativo.

## Verificações da versão 2.0.0

- Conferimos o guia de seis etapas, as oito paletas, os seis idiomas, as abas à esquerda e o chat da sala à direita. Os testes de teclado cobriram as setas, Tab, Enter, atalhos de chamada e Esc. O serviço AT-SPI do Linux identificou rótulos e permitiu ajustar o ganho do microfone.
- Em uma rede de teste, a troca de dispositivo pausou a conexão até a confirmação. Com a rede externa indisponível, cancelar a mudança para Híbrido manteve o modo Somente relay. Repetir a conexão manteve a mesma preferência.
- O ensaio com dois clientes e uma fonte PipeWire sintética cobriu permissão negada, fonte inválida, prévia, compartilhamento em 720p e 1080p e fim pelo portal. Ambos continuaram na voz após o encerramento do vídeo e do áudio do aplicativo.
- Usamos áudios sobrepostos, pausa das próprias repetições, prévia particular e distribuição por outro participante. O teste de fundos cobriu retirada, reenvio da mesma foto, aprovação e revogação.
- Uma restauração com senha incorreta manteve o perfil sem servidores. A senha correta restabeleceu o acesso e permitiu reabrir o servidor após reiniciar. O teste usou contas e credenciais descartáveis.
- O executável Windows x64 e os instaladores foram exercitados sob Wine. As telas do atualizador usam uma versão de teste para validar ações sem baixar arquivos nessa etapa. A validação de miniaturas com DWM, dispositivos físicos, latência e atalhos globais em Windows nativo continua necessária.
- O protocolo dTalk Draft 2 é experimental. Os ensaios não incluem auditoria externa da implementação nem revisão linguística por falantes dos seis idiomas.

### Medições de interface e voz

No Linux com Intel UHD, KWin virtual e o cliente otimizado, o intervalo mediano entre quadros da abertura foi de 16,53 ms. Depois de estabilizar, o aplicativo apresentou 9 quadros em 9,54 s. Nesse intervalo usou 0,10% de um núcleo e 0,19% de tempo de execução da GPU. São amostras desse ambiente, sujeitas à carga e ao agendamento do computador.

O teste `measure_input_to_mixer` enviou 20 pulsos sintéticos por uma chamada local com dois clientes. Os 20 chegaram ao mixer, com mediana de 30,08 ms e percentil 95 de 30,23 ms. O percurso inclui o processamento de voz em modo direto, Opus, a conexão local e a fila de reprodução. A medição exclui dispositivos físicos e tráfego pela internet.

### Repetir os testes da versão 2

Em uma sessão gráfica com áudio, compile o cliente de desenvolvimento com `cargo build --locked --bin moxim` e rode `python scripts/test_desktop.py --lang pt-BR` na raiz do projeto. O roteiro exercita o guia, as abas, mensagens, bloqueio, troca de chave e as oito paletas com perfis temporários. Os códigos de idioma aceitos são `pt-BR`, `en`, `es`, `fr`, `zh-Hans` e `ja`.

```sh
cargo test --locked -p moxim --lib media::audio::call_test::measure_input_to_mixer -- --ignored --exact --nocapture
```

## Resultados da versão 1.20.0

### Ambiente de teste

Usamos perfis e servidores isolados em um PC com Bazzite, KDE Plasma e PipeWire. Também executamos o cliente Windows x64 pelo Wine. Os resultados abaixo cobrem essa configuração. Ainda é importante conferir o instalador, a captura de janelas e os dispositivos de áudio em máquinas físicas com Windows 11.

### Soundboard, prévia e compartilhamento

- Em cada executável, percorremos 69 estados da interface. Conferimos clique direto, teclado, volume, edição e o botão de fones. Ao pausar as três repetições de uma pessoa, outras duas reproduções continuaram, inclusive o mesmo áudio disparado por outra pessoa. Um novo clique criou outra cópia. Ao sair da chamada, os sons ativos e pausados foram descartados.
- Com dois participantes disparando efeitos numa chamada com vídeo sintético em 720p30, cada executável registrou 3.600 disparos em seis minutos e 2.400 em outra série de 150 segundos, sem reconexões. Os efeitos cessaram ao terminar e ao sair da voz. Na série mais rápida, o intervalo mediano de entrega dos blocos de voz durante os disparos foi de 10,17 ms no Linux e 10,77 ms no Windows via Wine. Esse intervalo mede a regularidade na recepção, não a latência de fala entre dois PCs.
- No ensaio de atualização, abrimos o mesmo perfil de teste com a 1.19.0, a 1.20.0 e novamente a 1.19.0. As três leituras preservaram 11 sons locais, quatro categorias, o volume geral em 71%, o efeito Voo em 162% e um participante silenciado. Este teste cobre o acervo antigo. Novos recursos podem exigir a versão atual.
- Em uma biblioteca com 512 sons e 512 categorias cadastrados por quatro participantes, verificamos a rolagem até o último cartão. Variamos a escala de 80% a 150% e testamos busca sem acentos e navegação pelo teclado.
- No Linux, testamos arquivos MP3, WAV, OGG Vorbis e OGG Opus de 1,25 e 60 segundos. O limite rejeitou 60,001 segundos. Um arquivo vazio e outro de 128 MiB mais um byte conservaram o nome com acentos, a categoria e a foto já recortada no formulário.
- Dois processos do Manga, em saídas virtuais separadas, compartilharam uma tela de teste. O outro cliente recebeu o som de um aplicativo e o microfone sintético. O tom da prévia privada ficou no PC emissor. Conferimos os dois canais de áudio, o ganho de 0% a 200%, o duplo clique para voltar a 100% e os ajustes separados por servidor.
- Com o autor offline, um participante novo baixou uma cópia verificada de outro membro. Reabrimos o cliente Windows e usamos a cópia dele para atender o Linux. Os testes em rede local, conexão direta pela internet e relay também incluíram perda de fonte, permissão revogada, cache cheio, interrupção e nova tentativa.
- No Bazzite, o KDE virtual exibiu os títulos de duas janelas. Um portal de teste com fontes PipeWire independentes confirmou que só a fonte autorizada e escolhida chegou ao outro cliente. Verificamos cancelamento, troca, revogação, cursor, janela em 720p60, tela em 1080p30 e vídeo sintético.
- Com o executável Windows via Wine, testamos fluxos de janela e tela de um ambiente virtual. Os 45 quadros de cada vídeo chegaram ao receptor, junto com voz, áudio estéreo e comandos de reprodução, pausa e retomada.

### Fundos do servidor

Testamos envio, fila de aprovação, recusa, publicação, remoção, imagem fixa, ordem e intervalo dos slides. A proposta ficou visível só para o autor e o proprietário até a aprovação. As preferências particulares de cada canal continuaram disponíveis quando o proprietário liberou os fundos locais.

## Resultados da versão 1.19.0

### Fundos e controles da chamada

- No Windows, usamos três participantes de teste. Verificamos o alinhamento do card com o chat aberto e fechado, na janela maximizada e em 930 × 610. Conferimos os controles enquanto uma transmissão de teste era exibida acima do card.
- No Gameplay, escolhemos três slides em uma ordem específica, cinco segundos de intervalo e escurecimento de 25%. Testamos avanço automático, pausa, retorno do primeiro ao último, cancelamento e reabertura.
- No seletor de arquivos do Windows, conferimos a escolha de uma imagem, a importação de três arquivos de uma vez, o cancelamento e a rejeição de um lote com 13 imagens. No editor, verificamos a ordem das miniaturas e a troca de página com cinco imagens importadas.
- Na Resenha, importamos uma imagem, removemos o original de teste e reabrimos a sala. Restauramos o fundo padrão e verificamos que o Gameplay manteve os slides. Também conferimos a separação entre servidores, a limpeza do cache e o descarte da cópia após restaurar o último canal que a usava.

### Efeitos e cópias de sons

Nos testes de interface usamos arquivos silenciosos e acompanhamos o avanço da reprodução. Nos testes do misturador usamos amostras de áudio conhecidas para verificar o ganho de cada efeito e a independência da voz.

- Medimos a posição do Soundboard com e sem chat, ao maximizar com o painel aberto e depois de restaurar a janela. A distância entre o botão e o painel ficou em 10 pixels.
- Ajustamos o painel para 71% e um efeito para 200%. O volume de outro som permaneceu em 100%. Conferimos o zero e a reabertura do servidor.
- Caio acionou um efeito que Nina havia enviado. Ao silenciar os efeitos de Caio pelo botão direito, a reprodução parou. Conferimos que Nina conseguia tocar o mesmo efeito 100 ms depois de Caio e que uma nova tentativa dele durante a reprodução de Nina não a interrompia. Reativamos os efeitos de Caio e verificamos o retorno da reprodução. Depois de reabrir o servidor, retiramos e reaplicamos o silêncio com Caio offline.
- Com o download automático desligado, desconectamos o autor. O efeito ficou indisponível até outro membro autorizar o compartilhamento. Ao reativar o download, a cópia chegou e confirmamos que a prévia começou a tocar. Também testamos a restrição pelo proprietário e a separação entre canais de voz.
- Alternamos o proprietário entre a 1.18.0 e a 1.19.0 em uma rede local de teste. Confirmamos a entrada, a chamada, o chat, as fotos, as categorias e o áudio das prévias nos dois sentidos. A 1.19.0 recusou o disparo quando apenas o participante com a 1.18.0 estava na chamada.

## Resultados da versão 1.18.0

### Soundboard na chamada

- Usamos três participantes de teste e uma biblioteca com 12 sons de dois autores. Verificamos que todos conseguem criar categorias e enviar arquivos. O proprietário editou o nome de um som de outra pessoa e continuou sem poder excluí-lo. Conferimos também os pedidos de exclusão diretamente entre participantes.
- No Windows, testamos MP3, WAV, OGG Vorbis e OGG Opus. Aceitamos 1,25 segundo e 60 segundos, recusamos 60,001 segundos e verificamos a mensagem para arquivos inválidos.
- Pausamos e retomamos pelo cartão. Trocamos de som durante a reprodução e depois de avançar com a prévia pausada. Nos dois casos, o primeiro som recomeçou do início. Conferimos a saída em 0%, 50% e 100% com áudio sintético, zerado antes de chegar aos alto-falantes.
- Durante uma chamada, pedimos um áudio de um minuto, trocamos a seleção e repetimos o download enquanto a biblioteca mudava. Conferimos a duração, a integridade e a ausência de pacotes de voz da prévia. Simulamos falhas de gravação ao adicionar e excluir. A versão salva continuou disponível.
- Na 1.18.0, a primeira transferência exigia o autor conectado. A prévia tocava só no PC de quem clicou.

### Fotos da biblioteca e do perfil

- Adicionamos um ícone com foto, reabrimos o recorte na edição e cancelamos. Conferimos que o ícone original permaneceu na grade. Testamos também o recorte de uma imagem nova e de uma foto de perfil salva, com o compartilhamento ligado e desligado.
- Comparamos a prévia com a imagem salva após mover, ampliar, girar e espelhar. O recorte remove os dados de cor escondidos em pixels transparentes.

## Resultados da versão 1.17.0

### Microfone e avisos

- Entramos na voz por um clique, enviamos um sinal de teste pelo microfone simulado e conferimos os pacotes Opus decodificados no outro participante. Verificamos o silêncio depois de silenciar e a volta do áudio ao sair e entrar novamente. A leitura do chat e a volta à mesma chamada preservaram a escolha.
- Conferimos os avisos **Microfone ligado** e **Microfone silenciado**, o clique em cada um, o atalho de teclado e o ajuste de volume em **Entrada em 0%**. Também testamos a troca de canal, **Apertar para falar**, a chamada sem som, a entrada indisponível e o teste privado do microfone.
- Decodificamos os oito avisos. Os dois eventos de entrada usam a mesma gravação e mantêm controles separados. A ativação automática do microfone tocou apenas o aviso de entrada.
- Usamos perfis temporários e áudio gerado para os ensaios de voz. O resultado com o seu microfone depende do dispositivo selecionado e da permissão de captura do Windows.

### Fotos com o autor offline

- Em três participantes autorizados, uma pessoa recebeu a foto, o autor saiu e a terceira pessoa voltou sem a imagem. Com o compartilhamento desligado, vimos o avatar padrão. Ao religá-lo, conferimos a cópia e a recuperação automática ao reconectar. Repetimos o teste no Windows com o cache protegido após reiniciar os dois convidados.
- Conferimos a assinatura do autor, a versão, a integridade, a separação entre servidores e as permissões de canal. Testamos a revogação, uma resposta sem pedido, a interrupção do envio e uma cópia antiga depois da remoção.
- Alternamos o proprietário entre clientes das versões 1.16.0 e 1.17.0 em uma rede local de teste. A entrada, a chamada, as mensagens e a troca direta de fotos funcionaram sem reconexão.

## Resultados da versão 1.16.0

### Fotos entre participantes

- Em três clientes de teste, trocamos a foto do proprietário e de um convidado. Desligamos o download em um cliente, mudamos a foto novamente e religamos o download. Conferimos a remoção, a reabertura e a rejeição de uma imagem anterior à remoção.
- Testamos uma assinatura inválida, uma atualização de outro servidor, uma imagem adulterada, uma resposta sem pedido e um convite para um canal sem acesso em comum. Um terceiro membro não forneceu a foto do autor desconectado.
- No Windows, confirmamos que uma foto antiga ficou privada. Testamos a escolha por servidor e o retorno à foto geral. Com o autor offline, uma miniatura já recebida reapareceu do cache protegido. Após a limpeza, o acesso ao servidor continuou válido.
- Durante uma gravação bloqueada, os 50 pacotes de voz de teste chegaram ao outro cliente. Em outro ensaio, uma falha de gravação entre duas trocas rápidas adiou o envio até a versão mais recente ficar salva.
- Alternamos o proprietário entre clientes das versões 1.15.0 e 1.16.0. Os dois entraram por convite, permaneceram na voz e trocaram mensagens sem reconexão.

### Vento na chamada

- Geramos rajadas com graves predominantes e comparamos o áudio com e sem o novo filtro, mantendo o mesmo modelo de isolamento, ganho e codificação Opus. No trecho sem fala, a redução adicional do ruído foi de 14 dB com RNNoise e 60 dB com DeepFilterNet3. Esses valores valem para o sinal artificial usado no teste.
- Misturamos voz sintetizada no Windows com rajadas. Testamos o isolamento no microfone, **Reduzir vento** na recepção e os dois juntos. Em cada caso, a diferença de nível durante a fala ficou abaixo de 1 dB em relação à referência limpa. A correlação entre as variações de volume superou 0,97. O ensaio não mede a compreensão das palavras nem prevê o efeito em um microfone saturado.
- Com três participantes locais, ativamos o controle pelo perfil de uma pessoa. A chamada continuou sem reconexão. Conferimos que o áudio estéreo do jogo ficou intacto e que a opção foi desligada quando a pessoa saiu.

## Resultados da versão 1.15.0

### Fotos e armazenamento

- Usamos perfis temporários no Windows. Escolhemos, substituímos e removemos fotos. Conferimos o recorte central de PNG e JPEG, a rejeição de dados inválidos e o retorno ao avatar padrão.
- Conferimos a reutilização de conteúdo idêntico e a separação dos índices por servidor. Testamos o vencimento das cópias e a exclusão das menos usadas sob um limite de espaço reduzido.
- Mudamos a pasta de uma equipe com convite ativo e histórico de teste. Após a limpeza e a reabertura, o proprietário e o convidado mantiveram suas identidades, permissões e conversas.

### Membros e presença

- Em três clientes locais, uma pessoa entrou depois que outra já havia saído. O total ficou em três. A reconexão preservou o nome e o avatar sem duplicar a linha. Também testamos convites restritos, bloqueio e rejeição de listas enviadas por convidados.
- Em dois clientes no Windows, simulamos o tempo desde a última entrada para conferir **Online**, **Ausente**, **Online** e **Offline** sem depender da janela. Verificamos separadamente a leitura da atividade da sessão do Windows.
- Em um grupo isolado, testamos clientes das versões 1.14.0 e 1.15.0 alternando o proprietário. Conferimos a entrada por convite, a conexão de voz e a troca de mensagens nos dois sentidos.

## Resultados da versão 1.14.0

### Canais, membros e conversas privadas

- Em duas equipes de teste no Windows, abrimos PVs pela lista de membros, enviamos mensagens e alternamos entre o canal e duas conversas. O rascunho reapareceu apenas na conversa certa. A segunda equipe e o Início ficaram sem acesso a essas conversas. A chamada continuou ativa. Ao desconectar os convidados, as mensagens privadas e o rascunho desapareceram.
- Em 930 × 610, rolamos os canais e depois os membros. O rodapé ficou acessível. Em 1380 × 860, arrastamos a divisória e usamos as setas. Depois de reiniciar o Manga, uma equipe manteve 60% da altura para canais e a outra continuou com 50%. O clique duplo voltou à divisão ao meio.

### Configurações e repasse de vídeo

- Abrimos as dez categorias pelo menu e pela busca com animação e com movimento reduzido, em perfis temporários. Os menus do microfone e do fone abriram com o botão direito no rodapé e pelas setas centrais. Usamos apenas áudio de teste.
- Em uma chamada híbrida com três clientes e relay local, o participante passou de 1 GiB para 512 MiB e depois escolheu **Sem limite**. Ao reabrir o servidor, a cota continuou sem limite, a velocidade do servidor em 15 Mbps e o teto do PC em 50%. No modo isolado, o repasse permaneceu desativado.
- Em outro ensaio de rede local com vídeo, reduzimos a cota durante o repasse. O envio de cópias parou e voltou ao retirar a cota. O contador permaneceu na mesma sessão.

## Resultados da versão 1.13.0

- Em dois servidores simultâneos, oito clientes de teste usaram conexões QUIC privadas. Um PC participou das duas chamadas. Com 40 Mbps disponíveis e vídeo em 720p a 60 FPS, o PC repassou uma cópia por servidor a 50%, três cópias no total a 75% e quatro com **Sem limite**. Ao limitar o primeiro servidor a 8 Mbps, o segundo continuou com duas cópias. A queda da estimativa para 2 Mbps suspendeu ambos os repasses. Os dois voltaram aos poucos na mesma transmissão.
- Em três redes simuladas, usamos voz Opus, vídeo H.264 em 1080p a 60 FPS e tráfego UDP de um jogo simulado a 60 Hz. Mantivemos a estimativa em 40 Mbps e reduzimos a saída do voluntário para 7 Mbps com 85 ms de atraso adicional. A mediana da ida e volta do jogo foi de 16,31 ms antes, 101,53 ms durante e 16,27 ms depois. O teto de repasse caiu de 20 para 9 Mbps e depois para zero. Em dois segundos de pausa, chegaram 200 blocos de voz e 121 quadros de vídeo direto. O repasse voltou em etapas, sem reconexão. Esses tempos descrevem o ensaio em laboratório.
- No Windows, conferimos as escolhas de 50%, 75% e **Sem limite**, a persistência ao reabrir o Manga e a volta ao padrão. Três perfis temporários em rede isolada registraram zero bytes repassados. O receptor em segundo plano decodificou 1.519 quadros em 25,307 segundos. Na rede híbrida, um participante ajudou a entregar o vídeo e o receptor decodificou 934 quadros em 15,565 segundos. A chamada continuou após a saída do proprietário.

## Resultados da versão 1.12.0

Os testes usaram perfis temporários no Windows e fontes de exemplo.

- Abrimos a Galeria com uma, duas, cinco e seis janelas. Conferimos o movimento das prévias, os ícones, a busca por aplicativo, a seleção e a rolagem. Fechar a fonte removeu a seleção. Conferimos o preenchimento dos cantos com janelas verticais, pequenas, quadradas e ultralargas. Os testes de recorte cobriram escalas de 100% a 200%. O teste dos monitores verificou o tamanho e a proporção dos quadros em memória.
- O som do aplicativo e o som do PC começaram ligados. Ao trocar de janela, o som desligado manualmente continuou desligado. O vídeo de teste manteve o áudio desativado.
- Recolhemos e reabrimos canais, chat e membros com a janela em **1380 × 860** e **930 × 610**. O rascunho do chat foi preservado. Conferimos a inversão do movimento e a resposta imediata sem animações.
- O **X** manteve uma chamada com vídeo de teste em andamento. Conferimos a restauração pela bandeja e pelo atalho, a saída pelo menu e o comportamento de **Alt + F4**.
- Um teste com dados artificiais na internet retornou as seis métricas. Simulamos conexões rápidas, lentas, instáveis, sem internet e com pings bloqueados. A interface ficou disponível com medição pendente. Conferimos a preferência salva e o bloqueio do teste externo em modo isolado.
- Passamos por 195 etapas de navegação. Em chamadas com três participantes, tanto na rede direta quanto na híbrida com relay local, a voz e o vídeo continuaram depois que o dono saiu. O receptor decodificou o vídeo de teste a cerca de 60 FPS.

## Resultados da versão 1.11.0

## Cartões, acesso e preferências

As verificações usaram identidades temporárias, vídeo sintético e um relay de teste no próprio computador.

- Com três pessoas em uma janela de 1380 × 860, as margens entre a área de vídeo e os cartões mediram 146 pixels dos dois lados com o chat aberto e 296 dos dois lados com ele fechado. Em 2559 × 1390, a diferença entre as margens foi de um pixel. Durante a transmissão, o cartão da tela entrou no cálculo.
- Com a janela em 930 × 610, **End** revelou o último cartão e **Home** voltou ao primeiro. O vídeo continuou chegando. A chamada com cinco pessoas e duas transmissões também manteve as setas, a roda do mouse e a troca de tela.
- Abrimos um servidor próprio e outro por convite. O botão lateral e **Ctrl + Shift + P** respeitaram as permissões depois de mudar o apelido e o avatar e reabrir o aplicativo. Duas identidades com perfis idênticos continuaram com acessos diferentes.
- Em uma chamada Híbrida, um participante reduziu o teto de 20 para 15 Mbps e a cota de 1 GiB para 512 MiB. Desligou e reativou o repasse enquanto assistia em 1080p. O vídeo continuou ativo. No Isolado, o repasse ficou indisponível.
- As métricas começaram desligadas. Ao ativar a coleta de um participante, os outros dispositivos continuaram sem gravar. Desativar descartou a sessão em andamento. Conferimos também a remoção de dois históricos locais com os servidores abertos.

## Logo e paisagem

- Conferimos a imagem quadrada de 1254 × 1254 e a paisagem de 1672 × 941 com os arquivos originais. A interface arredonda os cantos da logo ao desenhar o ícone. O céu e o anel luminoso permanecem visíveis.
- Comparamos os pixels dos sete tamanhos do ícone do Windows com a imagem redimensionada em 16, 24, 32, 48, 64, 128 e 256 pixels. Conferimos o enquadramento da paisagem em janelas compactas e largas.

## Resultados da versão 1.10.0

As verificações abaixo usaram perfis temporários no Windows, vídeo de teste e uma rede de laboratório. Os resultados descrevem este computador. A qualidade de uma partida também depende da conexão e do equipamento de cada participante.

## Transmissões simultâneas

- Cinco participantes entraram em uma chamada com duas transmissões. Antes de clicar em **Assistir**, o cliente recebeu a conversa sem decodificar vídeo. Cada transmissão apareceu ao lado do cartão de quem a iniciou.
- Com o chat aberto, as setas, a rolagem e o teclado permitiram chegar às duas pontas da faixa. A seleção continuou ativa em uma janela de 930 × 610.
- O espectador trocou de 720p para 1080p e iniciou uma terceira transmissão enquanto assistia. Encerrar o envio local manteve a reprodução. Parar de assistir manteve a conversa. O fim da tela escolhida não abriu outra.
- Dois transmissores usaram o mesmo número de fluxo. Os testes conferiram a origem da imagem e do áudio do jogo e a continuidade da voz na troca. No Híbrido, o repasse acompanhou a escolha e respeitou a cota. No Isolado, não houve repasse.

## Atualização e arquivos locais

Em uma instalação de teste, o Moxim 1.9.0 baixou o Manga durante uma chamada. O comando de reinício encerrou a voz e a transmissão antes da instalação. O instalador reaproveitou a pasta anterior e atualizou os atalhos. A busca seguinte reconheceu a versão instalada. As verificações usaram um canal local com uma chave de teste.

Os perfis de proprietário e participante mantiveram a identidade, o histórico permitido, o convite e as preferências. Ao mudar a pasta de servidores, conferimos os arquivos gravados e a volta ao padrão. Uma falha de gravação deixou a origem em uso. O seletor automático do teste escolheu uma pasta temporária.

No Windows, verificamos o ícone do aplicativo, do guia e do instalador em 16, 24, 32, 48, 64, 128 e 256 pixels. Também verificamos o registro do ícone na bandeja.

## Resultados históricos da versão 1.3.0

A versão 1.3.0 reúne os servidores P2P em uma janela. Verificamos a navegação, a volta após fechar o aplicativo, a continuidade da voz e do vídeo, o uso opcional de relays e as métricas locais. Os exemplos de vídeo usaram material sintético. Os números abaixo descrevem este computador e não preveem o desempenho entre duas casas.

## Barra lateral e dados locais

O roteiro `test-navigation.ps1` verificou 46 etapas no Windows 11 x64, com perfis descartáveis, sem acionar o microfone real. O teste confere o identificador da janela em cada execução do cliente e usa eventos entregues apenas à interface de teste.

- Criou dois servidores na mesma janela, enviou uma mensagem no primeiro e conferiu a separação dos rascunhos. Navegar preservou a chamada. A tentativa de mudar de canal em outro servidor pediu confirmação. O cancelamento manteve a voz anterior.
- Reiniciou o aplicativo e encontrou as mesmas duas identidades, com o último servidor destacado. A tela inicial permaneceu sem conexões de servidor até o clique. A mensagem reapareceu no grupo correto.
- Repetiu o acesso em 930 × 610, testou a desconexão e verificou que esquecer um servidor exige digitar o nome. O arquivo de teste do modo antigo permaneceu intacto.
- Voltou ao Início durante uma admissão pendente, retomou a tela e cancelou sem criar um acesso. Usou um convite de teste válido e verificou que repetir o código abre a mesma identidade.
- Habilitou a coleta em dois servidores, marcou falhas, apagou os registros pelo Início e confirmou que ambos continuaram conectados. As coletas pararam e os arquivos permaneceram ausentes depois de fechar o aplicativo.

O teste dos executáveis de distribuição criou um servidor Isolado com a versão 1.2.0 e reabriu o mesmo identificador na 1.3.0. A primeira sessão ficou sem métricas. A segunda gravou um relatório autorizado e o atalho protegido para o último servidor.

## Vídeo no Início e com a janela minimizada

Em cada rodada, três clientes usaram perfis distintos no Windows. Um convidado transmitiu o padrão de teste em 1080p60. O segundo voltou ao Início antes da saída do proprietário e retornou ao canal pelo cartão de chamada. A coluna Início mostra os quadros decodificados enquanto a página de vídeo estava oculta. Depois, minimizamos as duas janelas restantes. A medição usa as leituras dos codificadores e decodificadores durante o intervalo confirmado pelo Windows.

| Rota local | Início | Origem minimizada | Receptor minimizado | Primeira imagem |
| --- | --- | --- | --- | --- |
| Isolado por loopback | 184 quadros | 1.828 em 30,469 s | 1.817 em 30,283 s | 993 ms |
| Híbrido, relay próprio local obrigatório | 186 quadros | 915 em 15,249 s | 931 em 15,519 s | 1.063 ms |

As duas rodadas mantiveram aproximadamente 60 quadros decodificados por segundo. A primeira exportou 14 amostras em três sessões e a segunda, 10. Em ambos os casos o CSV tinha 55 colunas. A interface mediu a entrega ao decodificador. A taxa de atualização física do monitor pode ser diferente.

Em outro teste, o Windows capturou apenas a janela de um padrão animado com marca de tempo. Em 1.320 amostras locais, o codificador AMD e a saída 1080p60 atingiram 59,98 FPS, com 34 ms de mediana e 36 ms no percentil 95 entre desenho e decodificação. Houve uma troca de coordenação sem descarte de quadros nas filas medidas.

## Testes do protocolo e do cliente

Na compilação 1.3.0, os 109 testes Rust do workspace passaram no Windows, incluindo os opcionais com dados sintéticos, armazenamento local e áudio de teste. No Linux, 69 testes passaram com todos os recursos habilitados e os testes opcionais ficaram fora dessa rodada. A suíte separada do operador verificou a recusa de uma credencial revogada no mesmo processo com uma conexão válida. O cliente recusou restaurar a identidade privada usando a lista pública.

## Resultados históricos da versão 1.2.0

Os ensaios a seguir foram registrados na versão anterior do cliente e nas revisões indicadas. A organização das janelas e os comandos da interface mudaram na 1.3.0. Estes dados servem para comparar o protocolo e os limites observados. As instruções de reprodução no fim da página usam o cliente atual.

Os testes locais confirmaram que, depois que os pares se conectam, os convidados conseguem manter a conversa e o vídeo de um deles com o proprietário offline. Use os resultados para planejar testes entre casas. Todas as medições desta página são de uma única máquina, com participantes sintéticos.

A compilação Windows desta etapa passou nos 117 testes Rust do workspace, incluindo os testes opcionais de rede, armazenamento e áudio. A suíte comum do Linux executou 79 testes e deixou os dez opcionais de fora. O painel passou nos nove testes de análise e na verificação das sete páginas no Edge. Os ensaios longos têm a revisão indicada para permitir a reprodução ao longo do desenvolvimento.

## O que foi verificado

| Cenário | Resultado observado |
| --- | --- |
| Cliente no Windows 11 x64 | Três janelas nativas com perfis temporários de teste. O proprietário conferiu o contato dos outros dois e saiu. O receptor manteve o vídeo de um convidado em 1080p60. O relatório e o painel no Edge mediram 60,05 quadros/s nos 11,624 segundos de vídeo comparáveis depois da saída. [Ver a janela após a saída](guide/chamada.png) |
| Executável de distribuição | Duas execuções reais do cliente no Windows criaram e reabriram o mesmo servidor em um perfil temporário. A primeira manteve a coleta desligada. A segunda gravou uma sessão após a autorização. O índice foi verificado com a DPAPI da conta do Windows. |
| Modo Isolado em loopback | Oito clientes trocaram voz e vídeo. O proprietário perdeu a conexão e retornou usando a identidade salva. Os sete participantes permanentes ficaram no canal. |
| Híbrido, transporte de internet | Os testes cobriram a saída do proprietário com três membros, voz por datagramas com quatro e a perda de um espectador que repassava vídeo com cinco. |
| Comunitário, transporte de internet | Cinco membros. O voluntário que repassou vídeo sem assistir não recebeu quadros decifrados nem o som do jogo. Os dois espectadores receberam os 60 quadros e os 60 blocos de áudio do trecho de teste. |
| Conexão sem caminho direto | Com as rotas diretas desativadas nos dois clientes Iroh, o teste passou pelo retransmissor público com controle, áudio e vídeo sintéticos. |
| Opção Só relay | No Windows e no Linux, apenas um dos três participantes exigiu relay. Os dois enlaces desse participante usaram o retransmissor em ambos os sentidos. O par remanescente trocou voz sintética pelo relay depois da saída do proprietário. O teste separado dos transportes verificou que não havia sockets diretos nem candidatos IP no cliente restrito. |
| Biblioteca usada em outro projeto | Um projeto Rust independente compilou o exemplo `quickstart` com `anyhow` e `peer-rooms` como dependências diretas. As bibliotecas vieram do ZIP do protocolo. No Windows e no Linux, três dispositivos se conectaram e os dois convidados trocaram uma mensagem assinada depois da saída do proprietário. |
| Cliente independente | Em 40 repetições, o cliente Python obteve uma permissão restrita, enviou texto assinado e recuperou a resposta do servidor Rust após reconectar. Em outras 40 execuções, trocou Opus e um quadro chave H.264 de 720p em ambos os sentidos, verificou assinaturas, chaves e a troca de transmissor. O exemplo Python inspeciona o cabeçalho Opus e verifica a igualdade dos bytes FLV. |
| Reconexão entre implementações | 50 de 50 execuções no Linux e 20 de 20 no Windows, com três dispositivos em loopback. Python verificou o contato do segundo convidado Rust, confirmou o encerramento da conexão do proprietário, trocou mensagens e reconectou ao convidado sem o proprietário. O histórico retornou com a assinatura original. |
| Privacidade e falhas locais | Os testes exercitam isolamento por servidor e canal, rejeição de adulterações, bloqueio de dispositivo, gravação interrompida, identidade em uso, convite de uso único e recuperação de contato. |

A captura mostra uma cena gerada pelo cliente e apelidos fictícios. O teste das três janelas verificou a participação no canal de voz com os microfones desligados. A entrega de áudio foi medida separadamente com blocos sintéticos na biblioteca.

## Atualização do aplicativo

O teste no Windows usou instaladores com diretório, chaves de registro e atalhos separados. O executável de origem era idêntico ao distribuído na versão 1.1.1. Em duas rodadas, uma delas com uma cópia avulsa presente, o teste bloqueou o arquivo do aplicativo e confirmou que a tentativa de atualização preservou a versão e o SHA-256. Depois de liberado o arquivo, o instalador atualizou para 1.2.0. O teste conferiu os atalhos, o registro, os componentes do ZIP portátil, o reparo e a remoção. O arquivo de usuário criado no teste e a cópia avulsa foram preservados.

## Vídeo no Windows

Nos testes de 24 segundos, três participantes abriram um canal. Um convidado transmitiu um vídeo sintético. O proprietário saiu no segundo 13. A ferramenta comparou cada quadro recebido com a sequência da origem antes de medir o tempo até concluir a decodificação.

| Transporte e codificador | FPS antes e depois | Mediana em ms antes e depois | P95 em ms antes e depois |
| --- | --- | --- | --- |
| Isolado, AMD 1080p60 | 59,97 → 59,97 | 8,91 → 8,95 | 9,51 → 9,99 |
| Híbrido, QUIC direto, AMD 1080p60 | 59,96 → 60,03 | 9,08 → 9,13 | 9,79 → 10,18 |
| Isolado, AMD 1440p60 | 59,98 → 60,02 | 16,25 → 16,28 | 18,95 → 18,71 |
| Isolado, CPU 720p30 | 29,99 → 30,00 | 3,14 → 3,25 | 3,44 → 3,81 |

A contagem começa **quando o quadro já está codificado**. Ela exclui a captura, a codificação, a apresentação física no monitor e o atraso de uma rede residencial remota. Cada lado da comparação reuniu 660 quadros a 60 FPS ou 330 a 30 FPS, após dois segundos iniciais. A aplicação reportou uma troca de coordenação e nenhum descarte de vídeo ou fila nessas quatro execuções.

No teste cruzado, o proprietário e a origem rodaram no WSL e o espectador no cliente para Windows. Nos cinco primeiros testes de partida a frio, a fila do vídeo estourou enquanto o FFmpeg abria e o receptor reiniciou o decodificador repetidamente. Com a inicialização em segundo plano e a fila de início limitada, seis repetições consecutivas no modo Híbrido chegaram à imagem e seguiram após a saída do proprietário. As leituras instantâneas do receptor ficaram entre 59,86 e 60,95 FPS após a saída.

As tentativas de Windows Graphics Capture na janela sintética durante a validação do P2P não produziram quadros com a tela desligada. A entrega com o vídeo de teste foi medida mesmo nessa situação. Para avaliar a captura completa, repita o teste de janela com uma tela ativa e valide seu jogo.

### Interrupção do último enlace

Em 20 de 20 execuções no Windows e 20 de 20 no Linux, dois convidados mantiveram o canal aberto após a saída do proprietário. Depois de uma troca de áudio, o teste interrompeu o único enlace e recusou as novas conexões durante pelo menos 1,2 segundo. Os dois clientes continuaram funcionando, cada um com cinco mensagens novas e uma tentativa de iniciar uma transmissão.

Ao restabelecer o caminho, os convidados se reconectaram sem convite. Ambos chegaram às mesmas dez mensagens na mesma ordem, mantiveram a transmissão do participante de menor identificador e trocaram blocos de áudio Opus novamente. O transmissor que perdeu a disputa recebeu uma ordem local para parar. Durante a interrupção não houve entrega de áudio entre os dois.

Na rodada de pré-distribuição, repetimos em conjunto os seis testes de partição da rede e mudança de chave 40 vezes em cada sistema. As 480 execuções passaram. Para rodar o conjunto uma vez, use `cargo test --locked -p peer-rooms --features custom-relays --lib engine::partition:: engine::stream:: -- --test-threads=2`.

O teste usa dois clientes em execução e conexões TCP com Noise em loopback. A interrupção foi simulada na entrada da camada de sessão. Para repetir, execute `cargo test --locked -p peer-rooms --lib two_guests_recover`.

### Espera pela primeira imagem

Em um teste curto das três janelas com a medição de decodificação ativa, o espectador levou 1.003 ms para concluir a primeira imagem. Nas amostras após a saída do proprietário, o maior intervalo entre imagens foi de 47 ms. A média entre leituras depois da saída foi de 60,11 FPS em 11,596 segundos. O teste comparou os tempos nos arquivos JSON e CSV de 52 colunas com a tabela do painel no Edge. Esses números descrevem uma execução local com 1080p60.

### Transmissão com as janelas minimizadas

No Windows, a revisão `1bf083f` executou três janelas do cliente com perfis descartáveis. Depois que o proprietário saiu, o teste manteve as outras duas minimizadas por 30 minutos e confirmou a restauração de ambas. O vídeo de teste usou 1080p60 com codificação AMD. Cada contagem considera apenas o intervalo entre leituras confirmadas na própria janela minimizada.

| Processo | Tempo observado em segundo plano | Quadros | Média |
| --- | --- | --- | --- |
| Transmissor | 1.799,377 s | 107.963 codificados | 60,00 FPS |
| Espectador | 1.798,596 s | 107.916 decodificados | 60,00 FPS |

As janelas tiveram durações de observação diferentes. Durante a sessão completa do espectador, a aplicação recebeu e decodificou 109.166 quadros. Os relatórios não apontaram descarte de vídeo ou de fila. O Edge abriu as 347 amostras dos três processos e confirmou a média de 60,00 FPS do receptor após a saída. Não há apresentação na tela com a janela minimizada. A medição termina na decodificação.

Em outra rodada de 12 minutos com a exportação de 55 campos, o transmissor codificou 43.147 quadros em 719,109 s. O espectador decodificou 43.155 em 719,235 s. A primeira imagem levou 980 ms e o maior intervalo entre imagens nas amostras após a saída do proprietário foi de 48 ms. O painel no Edge leu as mesmas 142 amostras de três sessões em JSON e CSV.

### Três janelas usando somente o relay privado

O roteiro `test-p2p.ps1` importou uma rede de teste pela interface do cliente e abriu três janelas Híbridas no Windows com **Só relay**. Depois da saída do proprietário, as duas janelas restantes ficaram minimizadas por 30 minutos e voltaram à tela. O transmissor codificou 107.942 quadros em 1.799,010 s e o receptor decodificou 107.976 em 1.799,594 s. A média foi de 60,00 FPS nos dois intervalos independentes.

Na sessão completa do receptor, chegaram e foram decodificados 109.165 quadros, sem lacunas nem descartes de fila registrados. A primeira imagem levou 993 ms. A média sozinha esconde uma pausa. O maior intervalo de decodificação depois da saída foi de **459 ms**, enquanto o segundo maior máximo por amostra foi de 65 ms. Esses dados não identificam a causa da pausa.

A primeira leitura do arquivo de teste coincidiu com uma gravação do aplicativo. Corrigimos o leitor e retomamos a verificação com as mesmas janelas e a mesma chamada. Com os três relatórios completos, o teste confirmou 348 amostras, 55 campos no CSV e nenhuma rota direta. A verificação de privacidade procurou o endereço local, o código e o identificador da rede nos arquivos. O painel do Edge importou as três sessões e confirmou a taxa de recepção.

O roteiro corrigido repetiu o ensaio com **20 minutos** em segundo plano. A origem codificou 71.936 quadros em 1.198,925 s. O espectador decodificou 71.927 em 1.198,766 s. Ambos mediram 60,00 FPS. No total da sessão, o espectador recebeu e decodificou 73.156 quadros. A primeira imagem levou 1.388 ms. O maior intervalo entre imagens nas amostras após a saída do proprietário foi de 76 ms. O Edge conferiu o relatório com 234 amostras de três sessões. Os contadores não indicaram reconexão ou descarte de vídeo na janela do receptor.

Com o ajuste de espera pelos planos de vídeo, a repetição de 15 minutos nas três janelas entregou uma primeira imagem em 1.003 ms. O receptor recebeu e decodificou 55.165 quadros na sessão inteira. O maior intervalo entre imagens observado nas amostras após a saída do proprietário foi de 53 ms. Nas leituras com as janelas minimizadas, a origem codificou 53.961 quadros em 899,350 s e o espectador decodificou 53.925 em 898,732 s. A média foi de 60,00 FPS nos dois lados. O painel confirmou 178 amostras de três sessões. Essas diferenças entre rodadas não isolam o efeito da mudança de código.

## Análise de muitas partidas

O Edge importou um arquivo JSON de 248.684.681 bytes com **259.200 amostras simuladas**. Cada uma das 30 sessões tinha 8.640 leituras e representava 24 horas. A leitura até a exibição dos 30 registros levou 1.045 ms em uma das execuções neste PC. O teste confirmou a última leitura em 24:00:00 e filtrou dez sessões no Comunitário.

Ao tentar adicionar outras cinco sessões, o conjunto chegaria a 302.400 amostras. O painel avisou sobre o limite de 300 mil, preservou os dados e manteve a sessão selecionada. O navegador não fez nenhuma requisição durante a análise, entre o fim do carregamento do guia e a limpeza do painel.

Para repetir no Windows, abra o **Guia do Manga** instalado. Em uma cópia do repositório com Node.js, `playwright-core` e Microsoft Edge disponíveis, rode `node scripts/test-volume.mjs --instalado`. Reserve 300 MiB temporários. O teste gera apenas dados fictícios e remove os lotes ao terminar.

## CGNAT e mudança de rota

O [laboratório de rede](../../tests/network-lab/README.md) executa três clientes reais da biblioteca, um relay Iroh local e redes Linux isoladas. Ele simula três casas com a mesma faixa de endereços, cada uma atrás de dois roteadores com NAT. As regras valem apenas dentro do laboratório. O teste encerra o processo do proprietário à força e verifica se os outros dois mantêm a voz, escolhem o mesmo coordenador e entregam uma nova mensagem assinada.

Repetimos cinco cenários em três rodadas. Com alocação comum de portas houve conexão direta. Com bloqueio de UDP entre casas, a mídia passou pelo relay. A alocação aleatória de uma porta pública por fluxo também levou ao relay, embora as sondagens diretas pudessem atravessar a rede. Esse último resultado pode variar. Os outros dois cenários simulam perda e recuperação de rota.

### Relay próprio com controle de acesso

Os executáveis para Windows e Linux x86-64 extraídos do ZIP passaram pelo teste de admissão e continuidade da chamada sem o proprietário. No Windows, testamos também `init`, `check` e `rotate` em uma pasta temporária. A rotação mudou o código de acesso e preservou os dados de identidade do operador.

O executável estático para Linux x86-64 extraído do ZIP passou pelos cinco cenários de rota com uma credencial temporária para cada rede. Nas amostras de dez segundos, o caminho direto entregou 601 quadros e 1.000 blocos de voz. Com o UDP entre casas bloqueado desde o início, o relay entregou 600 quadros e 1.000 blocos. A contagem de bytes de UDP direto entre as casas permaneceu em zero nessa amostra. A chamada permaneceu ativa nos dois convidados depois da saída do proprietário.

Com o bloqueio aplicado no meio da partida e cerca de 32 ms de ida e volta, o maior intervalo de voz observado no receptor foi de 969 ms. O relatório marcou 970 ms. O de vídeo foi de 1.199 ms. Houve uma lacuna de vídeo. A volta à rota direta foi observada 20,52 segundos depois da liberação, sem nova conexão.

No Windows, em um ensaio separado de 36 segundos na revisão `2cf0ce0`, seis clientes Híbridos exigiram o relay privado local. As 15 conexões iniciais usaram o retransmissor. Houve uma saída e um retorno do proprietário. Quatro espectadores permanentes receberam 2.160 de 2.160 quadros cada. Os quatro ouvintes permanentes receberam 3.600 blocos de voz originais cada. Os 60 primeiros quadros decodificados do receptor amostrado coincidiram com a origem.

Em outra sessão com seis clientes Windows na revisão `394cfe4`, permitimos caminhos diretos com o relay privado como apoio. Durante **65 minutos**, o proprietário saiu à força três vezes e voltou com a identidade salva. O teste registrou pelo menos uma rota pelo relay em 26 consultas. O repasse voluntário voltou à origem uma vez, perto da cota de 2 GiB.

Nessa sessão, os quatro espectadores permanentes receberam os 234.000 quadros cada e os quatro ouvintes permanentes receberam os 390.000 blocos de voz originais cada. A origem registrou três descartes de vídeo. Os receptores permanentes não registraram lacunas ou reconstruções. A amostra de 60 quadros decodificados de um espectador coincidiu com a referência.

Para repetir, consulte o [guia do operador](relay.md) e as instruções do [laboratório em inglês](../../tests/network-lab/README.md). Use um relay privado de teste para gerar tráfego de vídeo pelo retransmissor.

### Perda do relay

Depois de estabelecer os caminhos diretos, o teste encerrou primeiro o retransmissor e em seguida o proprietário. Na amostra de 90 segundos entre os dois convidados, chegaram 9.000 blocos de voz e 5.401 quadros. Os intervalos máximos observados foram de 21 ms na voz e 28 ms no vídeo antes da decodificação H.264. Isso mede conexões já abertas. Ainda houve tentativas de contato com o endereço do relay. Não foi testada uma primeira entrada sem relay disponível.

### Perda de UDP durante uma chamada

Com os tempos de espera iniciais, o bloqueio de UDP interrompeu a voz por 5.809 ms e o vídeo por 6.456 ms em uma rodada. Sem o vídeo, a voz chegou a ficar 11.689 ms sem entrega. Depois do ajuste dos tempos do caminho direto na revisão `c863793`, os clientes migraram para o relay e voltaram ao caminho direto sem abrir outra conexão nem trocar de coordenador.

| Ida e volta simulada | Maior intervalo de voz no receptor | Intervalo registrado no relatório | Maior intervalo de vídeo |
| --- | ---: | ---: | ---: |
| 32 ms | 965 ms | 964 ms | 1.179 ms |
| 120 ms | 1.020 ms | 1.020 ms | 2.003 ms |
| 260 ms | 1.081 ms | 1.080 ms | Somente voz |

A troca ainda pode ser percebida. Os números medem o intervalo entre saídas consecutivas. O vídeo é contado antes da decodificação. Depois que o UDP foi liberado, o retorno ao caminho direto levou de 21 a 23 segundos, com entrega pelo relay durante a espera. Com 32 ms de ida e volta, as amostras estáveis de dez segundos tiveram 600 quadros antes do bloqueio, 600 no relay e 601 depois do retorno. Os limites das amostras podem incluir um quadro adicional.

## Upload limitado a 2 Mbps

O laboratório conectou os dois convidados diretamente, depois da saída do proprietário. O transmissor já enviava voz sintética e vídeo de teste 1080p60 a cerca de 12 Mbps quando aplicamos um limite de 2 Mbps à saída inteira. Em cada rodada esperamos pelo menos 15 segundos depois da mudança e medimos os 20 segundos seguintes. O teste registrou uma recomendação de 1.300 kbps entre 2,6 e 3,61 segundos depois do limite.

| Configuração | Quadros recebidos em cada uma das três rodadas | Blocos de voz reconstruídos por rodada | Ida e volta ao fim de cada amostra |
| --- | --- | --- | --- |
| Manter 1080p60 | 164 de 1.200 | 6, 8 e 7 | 335, 341 e 337 ms |
| Reagir e trocar para 720p30 | 600 de 600 | 0, 0 e 0 | 32, 32 e 32 ms |

O transmissor do laboratório tem duas versões pré-codificadas da cena. Quando o motor sugeriu reduzir a taxa, ele trocou para a versão de 750 kbps, abaixo da meta sugerida. Não houve reconexão. A contagem termina na entrega dos quadros. Para comparar os perfis, repita os [dois ensaios de upload](../../tests/network-lab/README.md#constrained-upload).

Em um teste separado no Windows, o codificador do cliente e o decodificador de um convidado estavam em uma chamada Isolada. Uma estimativa simulada de 1.800 kbps fez a transmissão real do vídeo de teste passar de 1080p30 a 6.000 kbps para 720p30 a 1.300 kbps. O receptor decodificou imagens nos dois formatos e permaneceu no canal. O teste também encerrou a transmissão durante outro ajuste. Para repetir com o FFmpeg disponível, execute `cargo test --locked -p moxim --lib the_viewer_decodes_the_reduced_stream -- --ignored` no Windows.

## Histórico durante a chamada

Em um teste de armazenamento, a gravação ficou bloqueada enquanto dois dispositivos no modo Isolado enviavam voz e texto. O destinatário recebeu os 50 blocos de voz de 10 ms e a nova mensagem antes de a gravação prosseguir. A revogação de um convite esperou pela gravação pendente. Após reabrir o servidor, o histórico incluía a mensagem e a revogação continuava válida. Outro teste simulou falha no disco e verificou a última gravação durante o encerramento.

Para reproduzir, use `cargo test --locked -p peer-rooms --test checkpoints`. O teste `cargo test --locked -p peer-rooms --lib full_history_snapshot -- --ignored --nocapture` cria 4.800 mensagens fictícias em 24 canais e verifica o conteúdo restaurado.

## Voz e vídeo sob carga

Em um teste de envio com a fila parada, dois quadros no limite de tamanho e um terceiro de metade desse tamanho consumiam todo o espaço da conexão. O bloco de voz seguinte não conseguia entrar. O cliente agora reserva espaço para cada tipo de tráfego dentro do mesmo limite de memória. Repetindo o teste, os dois primeiros quadros entraram, o terceiro foi recusado e a voz e o controle passaram à frente dos quadros na fila da LAN.

Na recepção, uma rajada de 11 quadros de tamanho máximo antes esgotava a memória da fila e encerrava o enlace. Agora o cliente descarta o excesso de mídia e conta os descartes em `queue_dropped`. Com esses 11 quadros e, separadamente, com 800 pacotes pequenos, a fila ainda recebeu voz, controle e um novo quadro após o esvaziamento. Os testes `cargo test --locked -p peer-rooms --lib transport::links` passaram no Windows e no Linux. O teste mede filas locais. O tempo de resposta de um link saturado entre duas casas depende da rede.

## Voz com entrega fora de ordem

Um teste determinístico atrasou um bloco a cada 20 entre 1.000 blocos de 10 ms, alternando atrasos de 16 e 28 ms. Assim o bloco seguinte chegou 6 ou 18 ms antes dele. O receptor recuperou a ordem dos 50 blocos atrasados. A saída do decodificador coincidiu byte a byte com a referência em ordem, tanto em voz mono quanto em áudio estéreo. A comparação usa o mesmo sinal codificado nos dois caminhos.

Em uma sequência de oito blocos com perdas de um e quatro, o receptor decodificou os três blocos recebidos e pediu ao Opus três de substituição. A reconstrução é limitada a dois blocos por lacuna. O cliente entrega blocos em ordem imediatamente. No QUIC, quando faltam um ou dois blocos, o receptor espera até 12 ms. Se o receptor já recuperou um bloco fora de ordem nos últimos dois segundos, esse limite passa a 22 ms para aquela faixa de áudio.

### Perda e variação do atraso

O laboratório acrescentou 18 ms de atraso com variação de 14 ms e 1% de perda aleatória na saída do transmissor, depois da saída do proprietário. Usamos três rodadas de um minuto para cada combinação abaixo. A coleta começou ao menos 15 segundos depois de introduzir o problema. Os números são medianas de cada coluna. Os intervalos de voz são os maiores de cada sessão, incluindo a preparação. Um bloco tem 10 ms de áudio.

| Configuração | Blocos originais | Reconstruídos pelo Opus | Atrasados ou repetidos | Maior intervalo de voz | Vídeo recebido |
| --- | ---: | ---: | ---: | ---: | ---: |
| Só voz, espera anterior | 5.817 | 181 | 131 | 53 ms | — |
| Só voz, espera ajustável | 5.936 | 62 | 2 | 53 ms | — |
| Só voz, espera ajustável e ajuste do QUIC | 5.933 | 65 | 4 | 58 ms | — |
| 1080p60 fixo, configuração anterior | 5.622 | 318 | 313 | 58 ms | 712 quadros |
| 1080p60 fixo, espera ajustável | 5.750 | 179 | 192 | 59 ms | 709 quadros |
| 1080p60 fixo, ambos os ajustes | 5.768 | 173 | 159 | 57 ms | 1.074 quadros |
| Após redução para 720p30, ambos os ajustes | 5.926 | 65 | 15 | 58 ms | 1.801 quadros |

A espera variável entrou na revisão `4fe4283`. A revisão `8659806` também aumentou a tolerância do QUIC à chegada fora de ordem. O contador de blocos atrasados ou repetidos vem de leituras periódicas. Os blocos entregues e as substituições foram contados diretamente no receptor. Depois de parar a origem e esvaziar as filas, o total de áudio entregue coincidiu com a soma de originais e substituições no relatório. O teste mede a saída da biblioteca. Não avalia a inteligibilidade em fones reais.

O vídeo reduzido usa uma segunda gravação sintética de 750 kbps quando o cliente recebe a primeira recomendação. As amostras de 60 segundos incluíram até um quadro da borda do intervalo após o ajuste do QUIC. A troca em si teve uma pausa. A mediana do maior intervalo de vídeo na sessão completa foi de 2.759 ms. O aplicativo com codificação ao vivo pode fazer mais de uma troca para reduzir a qualidade.

Os resultados mudam conforme o tipo de problema. Em duas rodadas com a mesma probabilidade de perda e sem variação artificial do atraso, o vídeo fixo entregou 1.463 e 1.422 quadros antes do ajuste do QUIC e 1.345 e 1.261 depois. A versão reduzida com os dois ajustes entregou 1.800 e 1.799. Num teste separado, com 18 Mbps, 240 ms de ida e volta e sem perda artificial, reduzir a janela de envio de 1 MiB para 512 KiB derrubou a entrega de 1.200 para 894 quadros em 20 segundos. Mantivemos a janela de 1 MiB.

Para repetir, consulte [Loss and jitter](../../tests/network-lab/README.md#loss-and-jitter). Rode `--mode impaired` para combinar atraso variável e perda, e `--mode loss` para isolar a perda.

## Ensaio de voz e vídeo contínuos

A origem lê 180 quadros H.264 em FLV e os repete a 60 quadros/s. Outro convidado produz um tom em blocos de 10 ms. De sete participantes permanentes, seis recebem cada fluxo. O oitavo é o proprietário, que sai e volta. O programa verifica a contagem mais baixa entre os seis receptores de cada fluxo.

Em um primeiro ensaio curto de 24 segundos, um receptor recebeu 1.328 de 1.440 quadros. Uma chave nova podia chegar antes de um quadro necessário para o decodificador retomar o vídeo. Depois de ajustar a transição entre chaves, o ensaio repetido entregou 1.440 quadros e 2.400 blocos de áudio a cada receptor correspondente. O FFmpeg decodificou os 60 primeiros quadros recebidos com os mesmos resultados da origem.

No teste Isolado de 90 segundos com 12 participantes, o proprietário saiu e voltou. Cada um dos dez receptores permanentes de vídeo recebeu 5.400 de 5.400 quadros. Cada um dos dez ouvintes permanentes recebeu 9.000 de 9.000 blocos na saída de áudio. Nos primeiros ensaios a contagem de saída de áudio incluía eventuais blocos reconstruídos. A versão atual do ensaio informa os blocos reconstruídos separadamente.

Em um ensaio Isolado de **quatro horas** na revisão `463cf7c`, oito clientes Windows na mesma máquina usaram a fonte sintética de 1080p60. O proprietário saiu à força oito vezes e retomou a identidade salva após cada saída. Cada um dos seis espectadores permanentes recebeu os 864.000 quadros. Cada um dos seis ouvintes permanentes recebeu 1.440.000 blocos na saída de voz. Essa revisão contava também eventuais reconstruções do Opus. A origem registrou zero descartes de vídeo. Os 60 primeiros quadros decodificados de um receptor coincidiram com os da origem. Os oito clientes estavam online ao término do ensaio.

Esses números medem a entrega à aplicação. A comparação de quadros decodificados é uma amostra separada. Um teste de transporte não mede a fluidez percebida de uma partida inteira.

## Repasse entre participantes

Três execuções de 60 segundos utilizaram a mesma fonte H.264 sintética em 1080p60, uma saída e um retorno do proprietário e seis participantes com 15 rotas QUIC diretas antes do início da carga. Os bytes são de vídeo protegido enfileirado pela aplicação. Não incluem cabeçalhos do QUIC nem retransmissões de rede.

| Cenário | Bytes da origem | Bytes do voluntário | Espectadores permanentes | Mínimo de quadros por espectador |
| --- | ---: | ---: | ---: | ---: |
| Híbrido sem ajuda | 447.352.154 | 0 | 4 | 3.600 de 3.600 |
| Híbrido com espectador voluntário | 172.478.090 | 274.663.920 | 4 | 3.600 de 3.600 |
| Comunitário com voluntário sem assistir | 173.312.530 | 274.663.920 | 3 | 3.600 de 3.600 |

No Híbrido, a origem enviou **61,4% menos bytes** com ajuda. Esse tráfego passou para o voluntário. A economia observada na origem depende do público e da topologia. O Comunitário teve um espectador a menos, pois o voluntário não assistiu. O teste verificou que o aplicativo dele recebeu zero quadros decifrados. Nas três execuções, cada ouvinte permanente recebeu 6.000 blocos na saída de voz. A decodificação de 60 quadros de um receptor por execução coincidiu com a da origem.

Em um teste separado de cota, um espectador recebia 53 dos 60 pacotes de vídeo durante a troca. A origem agora reage antes da cota se esgotar. Com a reserva de transição, os quatro espectadores receberam os 60 pacotes de vídeo e os 60 blocos de áudio estéreo em cada um dos 12 trechos de três repetições. Esse ensaio usa pacotes de teste para conferir o roteamento, sem decodificar a imagem.

### Entradas e saídas frequentes da audiência

Em quatro rodadas de 36 segundos com seis clientes Windows, o proprietário alternou entre assistir e parar de assistir a cada 723 ms enquanto estava conectado. O programa também interrompeu o cliente do proprietário e o reabriu uma vez. Na primeira rodada Híbrida, o voluntário recebeu os 2.160 quadros, e os espectadores que dependiam dele receberam 1.819 cada. As mensagens de troca de chave ultrapassavam o vídeo e algumas pessoas mudavam de caminho a cada entrada.

Depois de preservar os caminhos autorizados e tratar os quadros em trânsito, a revisão `2a52189` passou por duas rodadas no Híbrido e duas no Comunitário de 62 segundos cada. Houve 60 mudanças de audiência e 62 planos por rodada. Cada espectador permanente recebeu 3.720 de 3.720 quadros. Cada ouvinte permanente recebeu 6.200 blocos de voz originais. Nenhum voluntário sem assistir recebeu imagem em claro. Para repetir, use `--members=6 --hybrid --cycle-viewer origem.flv 62` e depois troque `--hybrid` por `--community`.

Em duas sessões de 604 segundos, o Híbrido fez 807 mudanças de audiência e 811 planos. O Comunitário fez 808 mudanças e 812 planos com o relay próprio disponível. Cada um dos quatro espectadores permanentes no Híbrido e dos três no Comunitário recebeu os 36.240 quadros. Os quatro ouvintes permanentes de cada execução receberam 60.400 blocos originais cada. O Comunitário registrou um descarte na fila da origem, sem lacuna de vídeo nos receptores permanentes. O voluntário que só repassava recebeu zero quadros decifrados. A amostra de 60 quadros do receptor Comunitário coincidiu com a origem após decodificação.

### Mudança de chave antes da confirmação da rota

Em oito clientes Windows no Híbrido com **Só relay**, o proprietário mudou 144 vezes entre assistir e parar de assistir em 122 segundos. Houve 146 planos de entrega. Uma cópia instrumentada da revisão `8659806` mostrou até dois quadros da nova chave chegando antes do plano correspondente. O descarte podia interromper a exibição até o quadro chave seguinte.

A revisão `0e0514b` permite aguardar o plano por até 125 ms. O limite é de oito pacotes cifrados e assinados, somando no máximo 2.097.344 bytes. A entrega ainda exige que o enlace, a sequência, a chave e as permissões coincidam com o novo plano.

| Rodada | Quadros dos seis espectadores permanentes | Mínimo de blocos originais por ouvinte |
| --- | --- | ---: |
| Diagnóstico | 7.320, 7.281, 7.320, 7.080, 7.281, 7.221 | 12.200 de 12.200 |
| Com espera limitada | 7.320 por espectador, de 7.320 enviados | 12.200 de 12.200 |

Nas duas rodadas houve um descarte no contador geral de fila. Na segunda rodada não houve descarte de vídeo. O teste automatizado cobre ainda a chegada de cópias repetidas ou adulteradas e a saída de um espectador durante a mudança.

### Híbrido com oito clientes por 20 minutos

Em duas sessões de 1.204 segundos, todas as 28 conexões iniciais usaram o relay privado, com **Só relay** e um espectador voluntário. Não alternamos a audiência periodicamente. O proprietário caiu e voltou uma vez. Cada sessão teve quatro planos de entrega e uma retomada pela origem quando o voluntário se aproximou da cota de 2 GiB.

| Ensaio | Menor contagem de vídeo | Espectadores com todos os quadros | Blocos de voz originais por ouvinte |
| --- | ---: | ---: | ---: |
| Antes da espera pelos planos, revisão `8659806` | 72.181 de 72.240 | 5 de 6 | 120.400 |
| Compilação otimizada com espera, código da revisão `84f478a` | 72.240 de 72.240 | 6 de 6 | 120.400 |

A primeira sessão registrou 59 descartes em um espectador. A segunda terminou sem descarte de vídeo ou fila nos participantes permanentes. Os seis ouvintes de cada rodada tiveram zero reconstruções. Em ambas, a decodificação dos 60 quadros amostrados de um receptor coincidiu com a da origem. As compilações e os horários diferiram. Essa comparação não garante o mesmo desempenho em redes residenciais.

Para repetir com a compilação otimizada, use as opções `--members=8 --hybrid --force-loopback-relay origem.flv 1204` no exemplo com relay privado descrito adiante.

### Voluntário sem assistir e todos os enlaces pelo relay

Na revisão `fa7fac3`, o teste de oito clientes no Comunitário durou 604 segundos com **Só relay**. O proprietário saiu à força, voltou com a mesma identidade e alternou a visualização. Houve 808 mudanças de audiência e 812 planos. O voluntário repassou 2.145.624.108 bytes e recebeu zero quadros decifrados. A origem retomou o envio ao se aproximar da cota.

Cada um dos cinco espectadores permanentes recebeu os 36.240 quadros, sem lacunas. A origem registrou um descarte de vídeo. A amostra de 60 quadros de um espectador coincidiu com a origem depois da decodificação. Dois ouvintes receberam os 60.400 blocos de voz originais. Os outros quatro receberam 60.399 originais e um bloco reconstruído de 10 ms cada.

### Ao atingir a cota de repasse

Com seis clientes no Windows, a revisão `aefd40f` manteve o Híbrido por 65 minutos. Os 15 enlaces eram QUIC diretos na mesma máquina. O proprietário saiu à força e voltou 15 segundos depois, por três vezes. O voluntário enviou 2.145.624.108 bytes de vídeo protegido antes da reserva de transição da cota de 2 GiB. Houve uma retomada pela origem.

Cada um dos quatro espectadores permanentes recebeu 234.000 de 234.000 quadros. Cada um dos quatro ouvintes permanentes recebeu 390.000 de 390.000 blocos de voz. A medição separou as reconstruções do Opus. Nenhum receptor permanente registrou reconstruções, lacunas de voz ou vídeo ou descarte de fila. A decodificação dos primeiros 60 quadros de um receptor coincidiu com a referência. Para repetir, use `--members=6 --hybrid origem.flv 3900`.

Na revisão `0332f48`, repetimos as três interrupções do proprietário em 65 minutos no Comunitário com seis clientes Windows. O voluntário repassou 2.145.624.108 bytes e recebeu zero quadros decifrados. Depois da troca de rota ao se aproximar da cota, a origem manteve a entrega. Cada um dos três espectadores permanentes recebeu 234.000 quadros de 234.000. Os quatro ouvintes permanentes receberam 390.000 blocos originais de voz cada, sem reconstruções. O teste não registrou descarte de fila. Os 60 primeiros quadros decodificados do espectador amostrado coincidiram com a referência. Para repetir, use `--members=6 --community origem.flv 3900`.

### Comparação entre controles de congestionamento

Em três rodadas intercaladas de 32 segundos por configuração, medimos o menor número de quadros recebido entre os espectadores permanentes. Com o BBRv3 experimental, as contagens foram 1.832, 1.920 e 1.860 de 1.920. Com CUBIC, foram 1.920, 1.920 e 1.906. A revisão `8fcc6b5` manteve CUBIC. Essa amostra pequena de inicialização no mesmo PC não estabelece qual algoritmo teria melhor desempenho entre casas.

Duas repetições longas com a rede pública de apoio foram interrompidas pelo próprio teste assim que ele observou um caminho pelo relay. Na última leitura do BBRv3, aos 790 segundos, o menor total de vídeo era 47.200. Na do CUBIC, aos 1.630 segundos, era 97.800. Essas execuções incompletas ficam fora dos ensaios de 65 minutos. A interrupção é uma proteção do gerador de carga. No aplicativo, uma rota pode migrar para o relay durante a chamada.

## Como reproduzir

Faça os testes em uma cópia do repositório. O conjunto padrão do Rust funciona sem contato com o grupo. Os testes marcados como ignorados podem usar os retransmissores públicos. Execute-os separadamente se aceitar esse tráfego.

```sh
cargo test --locked --workspace
cargo test --locked -p peer-rooms -- --ignored --test-threads=1
node --test scripts/test-analysis.mjs
```

No Windows, com o FFmpeg disponível, execute os roteiros pelo PowerShell. O primeiro verifica a reabertura de um servidor na versão de distribuição. O roteiro de navegação testa vários servidores na mesma janela. O roteiro de comunicação usa três clientes independentes com perfis descartáveis. Ambos simulam entradas do usuário na própria interface da compilação de desenvolvimento.

```powershell
cargo build --locked
cargo build --release --locked
./scripts/test-p2p-profile.ps1 -Executavel ./Manga/Manga.exe
./scripts/test-navigation.ps1 -Executavel ./target/debug/moxim.exe
./scripts/test-p2p.ps1 -Executavel ./target/debug/moxim.exe
./scripts/test-p2p.ps1 -Executavel ./target/debug/moxim.exe -SegundosMinimizado 1800
cargo run --locked --example video_test -- --janela
cargo run --locked --example video_test -- --1440
cargo run --locked --example video_test -- --cpu --720 --30
```

Para verificar um relay privado local em três janelas de teste, configure um [relay de teste no mesmo PC](relay.md) e acrescente `-RedeLoopback "$Pasta\network.txt"` ao comando de `test-p2p.ps1`. Use apenas a credencial temporária do endereço `127.0.0.1`. O teste importa a rede na interface de um perfil temporário e usa **Só relay** nos clientes.

O comando com `-SegundosMinimizado 1800` mantém as janelas dos dois convidados minimizadas durante 30 minutos. Você pode escolher de 10 a 3.600 segundos. O teste compara a contagem entre leituras feitas com a janela minimizada e confere a restauração das duas janelas. Evite interagir com elas durante esse teste.

Acrescente `--internet` para usar o Híbrido e `--janela` para testar a captura da janela animada criada pelo próprio exemplo. A tela precisa estar ativa para o teste de janela. Se estiver usando o WSL para chamar o executável Windows, acrescente `--target x86_64-pc-windows-gnu` ao comando Cargo antes de `--`.

Para o ensaio contínuo, use Rust e FFmpeg com libx264. Os comandos abaixo usam Bash. Escolha nomes de saída ainda livres. Os arquivos são vídeos de teste gerados localmente. Para um teste rápido, troque `14400` por `24`.

```sh
ffmpeg -f lavfi -i testsrc2=size=1920x1080:rate=60 -frames:v 180 -an \
  -pix_fmt yuv420p -c:v libx264 -threads 4 -preset veryfast -tune zerolatency \
  -g 60 -keyint_min 60 -sc_threshold 0 -b:v 12M -maxrate 16M -bufsize 8M \
  -flvflags no_duration_filesize -f flv pipe:1 > origem.flv
cargo run --locked --release -p peer-rooms --example soak -- origem.flv 14400 recebido.flv
ffmpeg -i origem.flv -threads 2 -frames:v 60 -f framemd5 origem.md5
ffmpeg -i recebido.flv -threads 2 -frames:v 60 -f framemd5 recebido.md5
cmp origem.md5 recebido.md5
```

As opções de topologia vêm antes do caminho de entrada. Para repetir o maior grupo local, use `--members=12 origem.flv 90`. Para repetir as rodadas de internet, use `--members=6 --direct origem.flv 60`, depois troque `--direct` por `--hybrid` e `--community`. Esses modos de teste exigem rotas diretas antes de iniciar a mídia. No WSL, depois de compilar a edição de desenvolvimento para Windows GNU, execute `cargo run --locked --example windows_peer -- origem.flv` para iniciar o teste cruzado com QUIC.

Para repetir a rodada de 122 segundos com oito participantes, use o relay de teste privado em `127.0.0.1` descrito no [guia do operador](relay.md). O exemplo lê o código de rede pela entrada padrão. No Bash, com o relay já em execução, ajuste o caminho do arquivo e rode o comando abaixo.

```sh
cargo run --locked --release -p peer-rooms --features custom-relays --example soak -- \
  --members=8 --hybrid --cycle-viewer --force-loopback-relay origem.flv 122 < rede/network.txt
```

O teste retorna um resumo JSON. Em `video_received` e `voice_received`, a origem de cada fluxo tem contagem zero. As comparações independentes entre implementações estão no capítulo [Implementation and tests](../protocol/conformance.md).

## Manutenção das dependências

Em 17 de dezembro de 2026, comparamos localmente os nomes e as versões fixadas nos três arquivos `Cargo.lock` com as faixas de versões da [base RustSec na revisão consultada](https://github.com/RustSec/advisory-db/tree/34c4348eb368207fb6b5322181ae126a39881ce6). Essa verificação cobre os avisos disponíveis para os pacotes Rust. Bibliotecas nativas, executáveis externos e o desenho do protocolo precisam de avaliações próprias.

A correspondência encontrada foi o [aviso informativo RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) sobre falta de manutenção do `chrono`. No Windows, o aplicativo e o relay usam `chrono 0.4.46` por meio do [netwatch 0.20.3](https://docs.rs/crate/netwatch/0.20.3), dependência do Iroh. Essa versão do netwatch requer chrono diretamente, além do caminho pelo WMI. Mantenha esse item em revisão quando atualizar a camada de rede.

Para conferir a dependência no aplicativo, rode `cargo tree --locked --target x86_64-pc-windows-gnu -e normal,build -i chrono`. Para o relay, acrescente `--manifest-path mesh/relay/Cargo.toml`.

## O que falta medir com os amigos

Os processos foram executados no mesmo computador. Os testes com relay público usaram a rede externa. Os privados usaram loopback ou redes simuladas, sem representar dois provedores residenciais diferentes. A taxa de um relay público pode variar. Nenhum resultado garante 1080p60 em qualquer conexão ou latência máxima.

- Façam uma chamada entre casas e comparem a rota, os intervalos de voz, os quadros e a latência percebida.
- Comparem o envio sem ajuda e com um espectador voluntário. Observem as cotas de upload de cada um.
- Peçam que o proprietário saia com a transmissão de outro participante em curso. Marquem qualquer queda perceptível no painel.
- Testem o microfone, o jogo e a placa de vídeo que usam normalmente. A proteção de conteúdo e o modo de exibição do jogo influenciam a captura.

Siga o [roteiro de medições](metricas.md) para manter cada rodada comparável. A revisão do protocolo e os testes locais ainda precisam ser complementados por uma auditoria de segurança independente.
