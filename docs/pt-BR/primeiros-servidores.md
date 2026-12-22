# Seu primeiro servidor P2P

**Já criou ou entrou em um servidor?** Abra o Manga e clique no ícone dele na barra superior. Passe o mouse sobre o ícone para conferir o nome e use o botão direito para ver as opções. A tela **Início** também dá acesso ao último servidor usado. Clique em **Gameplay** quando quiser entrar na chamada. Por padrão, o microfone liga assim que você entra na chamada.

![Ao reabrir o Manga, os dois servidores continuam na barra superior. A tela Início destaca a Equipe Sul, o último servidor usado.](guide/janela.png)

Na primeira vez, uma pessoa cria o grupo e as outras entram por convite. Para conversar de casas diferentes, mantenha o modo **Híbrido**. As instruções a seguir usam o Manga 2.4.0 para Windows 11 x64. Para compartilhar no hub, atualize os dispositivos que vão enviar ou baixar arquivos.

## 1. Instale e atualize o aplicativo

**No Windows, abra Configurações → Atualizações e clique em Verificar e baixar.** Quem ainda usa a versão 1.19.0 ou anterior precisa fazer uma instalação manual. Feche o guia, escolha **Sair do Manga** na bandeja e execute o [instalador oficial](https://github.com/adrianosilveira13/dTalk-releases/releases/latest) na mesma conta do Windows. Mantenha as pastas do perfil e dos servidores.

**A verificação falhou antes do download?** Confira a data e a hora do PC e veja se a página de versões do GitHub abre. A 1.20.0, a 2.0.0 e a 2.0.1 podem rejeitar o histórico de atualizações salvo pela 1.19.0 ou anterior. Nesse caso, instale a versão 2.1.0 ou posterior e abra o Manga novamente. A verificação bem-sucedida atualiza o histórico sozinha. Se o erro continuar, guarde a mensagem da tela e a versão do aplicativo. Não apague o perfil.

**Atualizem o grupo inteiro.** O Manga 2 usa o protocolo dTalk Draft 2. Seus acessos existentes e o histórico retido ficam disponíveis depois da migração. O proprietário precisa gerar novos convites `P2P2-`. Para reconectar um dispositivo, peça um código `P2PR2-` recente. Os códigos de acesso à rede de um relay particular continuam começando com `P2PN1-`.

1. Na primeira instalação, obtenha o instalador de uma fonte confiável. Confira a origem e a soma SHA-256 antes de executar o arquivo. Feche qualquer versão anterior, instale e abra **Manga** pelo menu Iniciar. O pacote inclui o FFmpeg e o guia. Em [Arquivos desta versão](https://github.com/adrianosilveira13/dTalk-releases/releases/latest), você pode localizar um instalador já salvo neste PC.
2. Na instalação oficial, as **atualizações automáticas vêm ativadas por padrão**. Quem já escolheu o modo manual continua nele. Para mudar, abra **Início → Atualizações**. A consulta ao GitHub revela seu IP. O atualizador não envia dados das salas.
3. No modo automático, o Manga procura versões assinadas ao abrir e a cada seis horas. A busca aguarda o fim de chamadas, conexões em andamento e capturas. O Manga baixa a atualização em segundo plano e instala ao sair. Para deixar para outra hora, clique em **Adiar instalação**.
4. No modo manual, clique em **Verificar e baixar**. Você pode continuar na chamada durante o download. Se escolher **Atualizar ao sair**, a instalação aguarda **Sair do Manga** no menu da bandeja.
5. Para instalar agora, feche o guia e clique em **Reiniciar e atualizar**. A partir da versão 1.6.0, o Manga encerra a chamada e a transmissão automaticamente, instala a atualização e abre de novo. Se ainda usa a 1.5.0 ou uma versão anterior, saia da chamada para ver o botão.

Versões antigas sem o atualizador precisam de uma instalação manual inicial. Compilações sem chave e cópias portáteis também precisam de atualização manual. No pacote portátil, extraia a pasta inteira e mantenha `Manga.exe`, `GuiaManga.exe`, `ffmpeg.exe` e `dfn3_ll.nnef.tar` juntos. Deixe o arquivo `.tar` fechado. A assinatura das atualizações é independente da assinatura Authenticode do Windows.

**O endereço deste guia funciona só neste computador.** Seu amigo abre o próprio **Guia do Manga** no menu Iniciar. Para participar, precisa do aplicativo e do convite. Nunca envie a pasta de dados, o perfil ou as chaves do servidor.

### Primeira abertura, idioma e tema

A primeira abertura apresenta um guia em seis etapas. Você pode voltar, pular ou revê-lo em **F1 → Rever boas-vindas**. Quem já tem perfil abre diretamente o aplicativo. Em **Configurações → Idioma**, escolha português do Brasil, inglês, espanhol, francês, chinês simplificado ou japonês. Nomes dos membros, arquivos e mensagens continuam no idioma original.

Em **Aparência**, escolha uma das oito paletas. A mudança aparece na hora nos painéis, menus, controles e no ícone do Manga. **Reduzir movimento** desliga as transições e **Restaurar padrão** volta ao tema violeta. O Manga também respeita a preferência de movimento do sistema.

### Privacidade e troca de computador

Abra o escudo da barra superior. Em **Chaves do dispositivo**, compare os oito grupos do código por outro canal de confiança. Se surgir **Identidade alterada**, deixe a conexão pausada até confirmar a nova chave com a pessoa. Bloquear no seu PC protege seu acesso local. Só o proprietário revoga o acesso ao servidor para todo o grupo.

Em **Conexão e IP**, até uma tentativa de conexão direta pode revelar seu endereço aos participantes, mesmo quando a rota final usa um relay. **Somente relay** impede uma rota direta durante a indisponibilidade do relay. O operador ainda pode observar o IP da conexão, os horários e o volume de tráfego. Em uma rede isolada, as conexões usam endereços locais. Se o servidor não abrir em modo Somente relay, use **Tentar novamente** quando o relay estiver disponível.

Para migrar, feche os servidores e crie uma **cópia criptografada** em **Privacidade → Recuperação de acesso**. Guarde o arquivo `.manga.age` e a senha em lugares separados. No destino, use um perfil sem servidores salvos. Importe antes a configuração de um relay próprio, se houver. Restaure o arquivo, confira o histórico e use essa identidade em um computador por vez. Para um segundo dispositivo independente, peça um convite novo. Uma cópia de recuperação não desfaz revogações.

### Feche a janela sem sair da chamada

O **X** da janela e **Alt + F4** recolhem o Manga para a bandeja do Windows. **A voz e a transmissão continuam ativas**, inclusive o microfone se ele estiver ligado. Para voltar, clique no ícone do Manga perto do relógio ou abra o atalho de novo. Se o ícone estiver oculto, clique na seta ao lado do relógio.

Para encerrar todas as conexões e aplicar uma atualização programada, clique com o botão direito no ícone e escolha **Sair do Manga**. Com a janela aberta, você também pode segurar **Shift** ao clicar no **X**. Se a bandeja estiver indisponível, o Manga minimiza a janela.

As listas de canais e de membros e o chat da sala deslizam ao abrir e fechar. Para deixar essas mudanças imediatas, desative **Efeitos de animação** em **Acessibilidade → Efeitos visuais** nas configurações do Windows.

### Confira a conexão

Abra **Início → Testar conexão** ou **Configurações → Rede e contribuição → Testar conexão**. Ao abrir, o Manga consulta o Windows em segundo plano. **Download local** e **Upload local** podem incluir tráfego dentro da rede de casa. Para medir o acesso à internet, clique em **Testar agora**.

O teste externo automático exige servidores salvos com acesso à internet e uma rede sem limite de dados. Desligue **Testar a internet ao abrir o Manga** se preferir testar manualmente. Com uma conexão limitada ou de custo desconhecido, o teste externo depende de um clique. Uma chamada, transmissão, conexão com um servidor ou atualização tem prioridade.

- **Modo isolado, Só relay ou relay próprio** impedem a medição externa, inclusive em um servidor aberto em segundo plano. Se houver servidores salvos com modos diferentes, abra apenas os que permitem o teste e use a opção manual.
- **Download e upload** estimam quanto você consegue receber e enviar. **Latência** mede a ida e volta. **Variação** mostra quanto esse tempo oscila. **Perda de pacotes** indica a parcela dos pings sem resposta. **Congestionamento** compara a latência antes e durante as transferências.
- Se a rede bloquear os pings, o Manga usa tempos de resposta HTTPS. Um traço indica que faltaram amostras. Uma medição curta pode variar com o horário, a rota e o uso da rede. Por até 15 minutos na mesma rede, o teste pode reduzir a estimativa de upload usada no repasse. O percentual e os limites que você escolheu continuam salvos.
- O teste usa a Cloudflare, com transferências em **speed.cloudflare.com** e pings para **1.1.1.1**. O serviço recebe seu endereço IP. São até **4 MiB de dados de teste** por rodada, além do tráfego de conexão. Nenhuma conversa, identidade, imagem ou gravação faz parte do teste. Os resultados ficam na memória durante a sessão. O histórico de **Métricas locais** tem um controle separado.

## 2. Crie um servidor

1. Clique no **+** na barra superior ou em **Criar servidor** no Início.
2. Digite um nome, como **Equipe Norte**, e confira seu apelido. Para a primeira chamada pela internet, pode deixar as **Opções avançadas** fechadas.
3. Clique em **Criar e abrir**. O ícone do grupo aparece na barra superior. O mesmo aplicativo dá acesso ao chat **geral** e aos canais de voz **Gameplay** e **Resenha**.
4. Abra **Gameplay**. Quando aparecer **Microfone ligado** em verde, sua voz já pode ser ouvida. Para silenciar, clique nesse aviso, no ícone do microfone ou pressione **Ctrl + Shift + M**.

![Criação da Equipe Norte com o apelido Alex e as opções avançadas recolhidas.](guide/criar.png)

![Em Gameplay, o aviso verde Microfone ligado fica ao lado da contagem de participantes.](guide/microfone-ligado.png)

Se aparecer **Microfone silenciado** em vermelho, clique no aviso para voltar a falar. Se aparecer **Entrada em 0%**, clique para ajustar o volume. Para escolher outro dispositivo, clique com o botão direito no microfone.

Ler o chat ou abrir um servidor não liga o microfone. Se você silenciar e voltar à mesma chamada, ele continua silenciado. Ao sair e entrar de novo ou trocar de canal de voz, o microfone volta a ligar por padrão. O Manga respeita **Apertar para falar**, o som da chamada desligado e o teste privado do microfone.

Você pode abrir outro servidor sem sair da chamada. Para voltar, use o aviso da chamada em andamento. Ele também reúne os controles de áudio e saída. Se escolher a voz de outro servidor, o Manga pede confirmação antes de encerrar a chamada e a transmissão atuais.

### Troque o ícone do servidor

Se você é o proprietário, abra o menu do servidor no topo e clique em **Editar servidor**. Escolha um dos oito símbolos ou clique em **Escolher foto do PC**. Ajuste o recorte e confira a prévia. **Salvar** compartilha a miniatura com os membros. **Cancelar** descarta a alteração. Para voltar a um símbolo, clique nele e salve.

### Escolha o fundo do canal de voz

Abra um canal de voz e clique no ícone de imagem, perto de **Convidar**. A janela **Fundos** separa as fotos do servidor das escolhas que você fez neste PC.

**Para enviar uma foto**, abra **Servidor → Enviar foto**. Escolha arquivos PNG, JPEG ou WebP de até 16 MiB e 25 megapixels cada. O Manga prepara uma cópia sem o nome do arquivo nem os dados da câmera. O original permanece intacto.

Na aba **Em análise**, só você e o proprietário veem a proposta. Se ele estiver offline, o envio fica guardado e continua quando vocês se reconectarem. O proprietário pode **Aprovar** ou **Recusar** cada foto. A aprovação inclui a foto na galeria de todos e mantém o fundo atual. Qualquer membro conectado que tenha a cópia aprovada pode repassá-la dentro do servidor, mesmo com o autor offline.

**Para definir o fundo de todos**, o proprietário abre **Servidor**. Ele também pode usar **Adicionar foto** para incluir imagens diretamente na galeria. Há espaço para 24 fotos aprovadas e 12 em análise.

1. Escolha **Imagem** para um fundo fixo ou **Slides** para alternar entre 2 e 12 imagens.
2. Clique nas miniaturas na ordem de exibição. O número indica a posição. Clique de novo para tirar uma imagem da sequência.
3. Escolha a troca a cada 5, 10 ou 30 segundos, 1 ou 5 minutos. Ajuste **Escurecer** e clique em **Aplicar a todos**. A escolha vale para todos os canais de voz deste servidor.
4. Para parar os slides, selecione **Imagem**, escolha o fundo e clique em **Aplicar a todos**.

![Galeria do servidor com duas imagens numeradas, intervalo de cinco segundos e botão Aplicar a todos.](guide/fundo-canal.png)

Para retirar uma foto aprovada, abra a prévia dela, clique na lixeira e confirme **Remover foto**. Os membros conectados recebem a mudança e os demais a recebem ao se reconectar. Se a foto estava em exibição, aparece o próximo slide ou, na falta dele, a paisagem padrão do Manga.

**Para manter fundos particulares**, o proprietário pode escolher **Usar fundos locais**. Essa opção recupera as escolhas anteriores de cada pessoa. Nenhum fundo antigo é enviado automaticamente.

Em **Só neste PC**, use **Do computador** para escolher imagens particulares por servidor e canal. Selecione **Imagem** ou **Slides** e clique em **Aplicar**. **Cancelar** descarta a edição. Para voltar à paisagem original, use **Restaurar padrão** e **Aplicar**. Nos slides particulares, use as setas no canto superior esquerdo da imagem para avançar ou voltar. A troca pausa enquanto você assiste a uma transmissão.

Em **Meus envios**, você pode retirar uma foto que aguarda aprovação e reenviá-la depois. Se o proprietário já aprovou a foto, ele controla a exibição e a remoção.

### Monte a biblioteca de sons do servidor

Para abrir o **Soundboard**, clique nas ondas na barra da chamada ou no atalho ao lado de **Transmitir tela** na lateral esquerda. Os dois botões abrem a mesma biblioteca. Cada servidor tem sua própria biblioteca. Todos os membros podem adicionar sons e criar categorias.

1. Clique no **+** ao lado das abas, escreva um nome e confirme. Use a seta para encontrar as outras categorias.
2. Clique em **Adicionar** e escolha um MP3, WAV ou OGG (Vorbis ou Opus) de até 128 MiB. A gravação pode durar mais de um minuto.
3. Em **Cortar áudio**, arraste as duas alças ou digite o início e o fim. Por exemplo, de `1:12,250` a `1:14,750` são 2,5 segundos. Arraste a seleção para mover o trecho. A lupa amplia a região selecionada e a seta circular restaura o corte inicial.
4. Clique em reproduzir para ouvir a prévia privada. Você pode ajustar o corte quantas vezes quiser. Se a gravação passar de um minuto, o Manga começa com os primeiros 60 segundos selecionados.
5. Confira o nome e a categoria. Escolha um **Emoji** ou recorte uma **Foto** e clique em **Adicionar som**. Só o trecho selecionado, de até **1 minuto**, entra na biblioteca. O arquivo original fica intacto no seu computador.

![Alex ouve a prévia de Virada, um corte de 2,5 segundos em uma gravação de 1 minuto e 45 segundos.](guide/adicionar-som.png)

**Toque na chamada.** Clique na capa ou no nome para tocar imediatamente. Cada clique interrompe seu som anterior, mesmo pausado, e começa o novo do início. Quem está no canal com uma cópia disponível e os efeitos ativos ouve o som. O proprietário pode restringir a reprodução pelo escudo.

**Pausar ou continuar.** O botão no canto superior esquerdo pausa seu último som. Clique no triângulo para continuar de onde parou. As outras pessoas controlam seus próprios sons. Clicar no corpo do cartão reinicia o som.

**Prévia privada.** Clique nos fones no canto superior direito do cartão. Só você ouve. Clique nos fones de novo para pausar ou continuar e arraste na faixa de áudio para navegar. Disparar o áudio na chamada encerra a prévia.

**Ajuste os efeitos.** Use **Volume dos efeitos** para o painel inteiro. Clique com o botão direito no cartão para abrir **Este som** e os controles de edição sem tocar nada. Ambos os volumes vão de 0% a 200%. Clique duas vezes na barra para voltar a 100%. Os ajustes valem neste PC para o servidor aberto.

![Soundboard com o volume geral em 71% e apenas o efeito Decolar em 200%.](guide/soundboard.png)

**Encontre um som.** Use **Ctrl + F** para pesquisar por nome ou categoria. Pressione **↓** para entrar na lista, **Tab** para alternar entre o cartão e seus controles e **Enter** ou **Espaço** para ativar o item em foco. Se aparecer uma nuvem, clique para baixar e clique de novo quando o arquivo estiver pronto. Um pedido antigo nunca toca automaticamente após o download.

**Silencie os efeitos de alguém.** Clique com o botão direito no nome ou avatar de uma pessoa e ative **Silenciar efeitos sonoros**. Isso interrompe o efeito dela neste PC e silencia os próximos, mesmo quando ela usa um som cadastrado por outra pessoa. Você continua ouvindo a voz e a transmissão dela. Desative a opção no mesmo lugar para voltar a ouvir seus efeitos. Na lista **Membros**, o botão direito funciona mesmo se a pessoa estiver offline.

**Só quem enviou pode excluir.** Clique com o botão direito em um envio seu e use a lixeira. O proprietário também só pode excluir os próprios sons. O lápis altera nome, categoria ou ícone e mantém a autoria. No escudo, o proprietário pode permitir a edição por outros membros.

Para editar o som de outra pessoa, o autor precisa estar conectado e ter acesso a um canal em comum com você. Para baixar, outro membro autorizado pode fornecer uma cópia verificada mesmo com o autor offline. Se o som estiver **Indisponível**, aguarde alguém com uma cópia entrar. O Manga mantém a prévia fora da voz e da captura de **Som do PC**.

Cada clique substitui o som que você tocou por último. Somente o ícone dos fones toca uma prévia privada. O botão de pausa controla sua última reprodução e mantém as de outras pessoas.

### Converse em particular no servidor

À esquerda, use as abas **Canais** e **Membros**. A primeira mostra os canais de voz e de texto. A segunda permite buscar pessoas pelo nome e consultar quem está **Offline**. Quem tem acesso a um único canal vê os membros daquele canal. À direita fica o chat da sala.

Após cinco minutos sem atividade no PC, seu estado muda de **Online** para **Ausente**. Usar o teclado ou o mouse em qualquer aplicativo faz você voltar a **Online** em até um segundo. O Manga funciona assim também na bandeja. Os outros membros recebem apenas a mudança de estado. O canal de voz mantém os controles de áudio.

Com uma aba em foco, use **←** e **→** para alternar entre canais e membros. A busca de membros e o contador de mensagens privadas ajudam a localizar conversas.

Clique em uma pessoa conectada em **Membros** para abrir um PV. **Ctrl + K** abre uma conversa com mensagens novas ou a mais recente. O nome do servidor aparece abaixo do nome da pessoa. Clique no nome ou no avatar lá em cima para abrir **Detalhes da conversa**, com pessoas, arquivos e links. Use o botão direito no nome para ver o perfil ou ajustar o volume. Você continua na chamada. **Esc** volta ao canal depois de fechar a busca, a resposta ou o tópico em uso.

![Resposta sem som em uma conversa com Nina. O contador ao lado de Caio indica outra mensagem não lida e a chamada continua aberta.](guide/conversa.png)

Cada servidor tem sua lista de membros e suas conversas. Para criar um **grupo privado**, use o ícone ao lado da busca de membros e selecione de duas a nove pessoas com acesso confirmado. O grupo inclui você. Os participantes precisam de versões compatíveis e acesso entre si. Clique no ícone do grupo para conferir os nomes e dar um apelido ao grupo neste computador. Para mudar a composição, comece outro grupo. A conversa anterior fica com os participantes originais.

No PV individual, você pode reler o histórico e escrever enquanto o contato está offline. Para enviar, aguarde a conexão dele.

Em um grupo com todos os dispositivos na versão 2.4, pressione **Enter** mesmo se só você estiver online. O Manga guarda a mensagem neste dispositivo, libera o campo e mostra **Entrega pendente**. Quando Nina entrar, por exemplo, ela recebe a mensagem e você verá **Entregue a 1 de 2**. Se você sair e Nina encontrar Caio, a cópia pode ir de Nina para Caio com o autor e o horário originais. Cada pessoa precisa encontrar alguém com a cópia. As confirmações circulam quando os dispositivos voltam a se encontrar. Elas indicam entrega ao dispositivo. A outra pessoa ainda pode não ter lido o texto nem baixado os arquivos.

Se uma versão anterior estiver no grupo, atualize os participantes para habilitar a entrega pendente em todos os dispositivos. Com todos online, a conversa também aceita o envio ao vivo compatível com a versão anterior.

Nos três pontos do privado ou grupo, **Ocultar conversa** retira a conversa da lista neste dispositivo e mantém o histórico. Para abrir de novo, procure o nome ou use o olho ao lado da busca em **Ctrl + K**. Uma mensagem nova também traz a conversa de volta. Ocultar não bloqueia a pessoa e não silencia avisos.

### Escreva, responda e acompanhe tópicos

Em um canal de texto, digite para começar. Para ler o chat de um canal de voz sem ativar o microfone, passe o mouse no nome do canal e use o botão de conversa. Em qualquer chat, **Enter** envia e **Shift + Enter** quebra a linha. Use **↑** com o campo vazio para editar sua última mensagem disponível. Em **Ajustes do chat**, você pode preferir **Ctrl + Enter** para enviar, mudar a fonte e o espaçamento, reduzir os emojis, usar o modo compacto ou ocultar o aviso de que está digitando.

- Selecione um trecho e clique em **Aa** para formatar. Tente `**negrito**`, `_itálico_` e `||segredo||`. O spoiler só oculta o trecho na interface. Clique em cada trecho para revelá-lo separadamente. Revelar uma legenda mantém o anexo oculto. O ícone de olho riscado na mensagem volta a esconder tudo. O limite por mensagem é de 1.500 caracteres e 16 linhas, incluindo formatação e referências.
- Para dar um título a um link, selecione um trecho de texto simples e cole o endereço HTTP ou HTTPS. Quem clicar verá o domínio e o endereço completo antes de abrir no navegador.
- Digite **@** para mencionar alguém, **#** para indicar um canal, **:** para completar um emoji e **/** para procurar comandos. Navegue com as setas, Page Up, Page Down ou a roda do mouse. Use Tab para escolher e Esc para fechar a lista. Entre os 24 comandos, experimente `/details`, `/drafts`, `/server` e `/reminders`. **Ctrl + E** abre os emojis, **Ctrl + G** mostra seus GIFs e **Ctrl + Shift + G** abre as figurinhas.
- Em **Ctrl + E**, explore oito categorias com 1.383 emojis de texto. Procure com o nome no idioma do Manga ou em inglês. Por exemplo, digite `:polvo` e pressione Tab. A mão ao lado da busca permite escolher o tom de pele para esta sessão. Segure Shift para escolher vários emojis. A aparência depende da fonte instalada. A lista de reações tem 96 opções.
- Só o proprietário pode fazer uma menção coletiva. Use `@everyone` no começo da mensagem para alcançar os participantes conectados com acesso ao canal, incluindo os ausentes. Use `@here` para os disponíveis. Confirme o canal antes de enviar. Quem preferir pode ignorar essas menções em **Ajustes do chat**. Nesse caso elas contam como mensagens comuns.
- Passe o mouse sobre a mensagem ou clique nela com o botão direito. Escolha **Responder** para abrir um fio à direita e defina se quer mencionar o autor. Clique no contador abaixo da mensagem para voltar ao fio. Você pode alternar entre os dois campos sem misturar os rascunhos. Em uma coluna estreita, o fio ocupa o espaço do chat. Volte pelo botão de fechar ou por **Esc**. O ícone de tópicos no topo mostra as conversas em andamento. **Citar mensagem** copia o trecho visível para seu rascunho. Em **Encaminhar**, escolha até cinco destinos e confira os nomes antes de compartilhar algo privado. Baixe o anexo antes de encaminhar. Se algum envio falhar, o Manga deixa na lista apenas os destinos pendentes.
- Os menus de emoji e de anexos abrem junto ao campo em uso. Pressione **Esc** ou clique fora para fechar. Abra **+** para anexar um arquivo, gravar voz, criar uma enquete ou inserir um horário. Em uma enquete, escolha de duas a dez opções, se permite várias respostas e quando encerrar. Um contato com versão antiga pode aceitar só seis opções. Clique na contagem para ver ou retirar votos. O autor pode encerrar pelo menu da mensagem. Os votos ficam visíveis a quem participa da conversa.
- Para continuar depois, abra **Ctrl + S** e ative **Guardar rascunhos desta conversa**. A opção começa desligada. O Manga guarda o texto e a referência da resposta no dispositivo, inclusive em tópicos. Os anexos pendentes e as gravações não enviadas duram só nesta sessão. Ao reabrir, confira o texto e envie manualmente.

### Localize mensagens e organize a leitura

Use as setas no topo da janela ou **Alt + ←** e **Alt + →** para voltar e avançar entre chats e tópicos deste servidor. No Mac, use **⌘ + [** e **⌘ + ]**. Os botões laterais do mouse têm a mesma função se não estiverem reservados para falar. Esse histórico de navegação dura só até o servidor ser fechado. Ocultar uma conversa retira as visitas a ela.

**Ctrl + F** pesquisa a conversa. O destaque acompanha os termos visíveis, mesmo em palavras acentuadas. Palavras em spoilers e nomes de anexos ocultos ficam fora da busca, mesmo se você já os revelou. Use `tem:spoiler` para encontrar essas mensagens. Use o seletor de filtros ou combine termos como `de:eu tem:imagem` e `tem:enquete -tem:link`. **Ctrl + Shift + F** pesquisa os canais disponíveis deste servidor. Marque a inclusão de privados se quiser consultar também suas cópias locais. Cada nova busca geral começa com os privados desmarcados. **Ctrl + Shift + K** localiza canais, grupos e pessoas. Use **Copiar link da mensagem** para apontar um trecho. Clique no link dentro do chat ou cole em **Ctrl + Shift + K**. O destino de um canal precisa estar acessível no mesmo servidor. O link de um privado só vale dentro daquela conversa.

**Ctrl + Shift + L** abre os detalhes da conversa. Em **Pessoas**, veja os membros do servidor ou os participantes do privado e abra uma conversa pelo balão. Em **Arquivos** e **Links**, procure por nome ou autor e use a seta para ir à mensagem original. Em um tópico, a lista inclui a mensagem inicial e as respostas do tópico. Abrir o painel não baixa anexos nem visita sites. Nomes de arquivos ocultos e endereços cobertos por spoiler ficam fora da busca do painel.

**Ctrl + Shift + I** abre as não lidas. Clique para ir ao contexto. Use o menu de uma mensagem para salvá-la, fixá-la para você, criar um lembrete ou marcar a conversa como não lida daquele ponto em diante. O proprietário também pode fixar para todos no canal. Salvar ou fixar uma mensagem mantém uma referência dentro do histórico disponível.

**Ctrl + Shift + R** abre os lembretes do servidor neste dispositivo. Ao abrir a lista a partir de um canal, você pode ativar **Incluir privadas**. Clique no relógio de uma mensagem para mudar o prazo. Quando o servidor está aberto, o Manga mostra um aviso na janela no horário escolhido. Ao voltar, os lembretes vencidos continuam pendentes, mesmo se você marcar tudo como lido. Use a seta circular para adiar por uma hora e o sinal de confirmação para concluir e manter a mensagem salva. Remover a mensagem das salvas cancela o lembrete.

**F6** leva o foco às mensagens. Se você usa F6 para falar, pressione **F8**. Navegue com as setas. Use **R** para responder, **Q** para citar, **S** para salvar e **Enter** para abrir o menu. **Esc** volta à escrita. **Ctrl + /** exibe os outros atalhos.

### Compartilhe arquivos no hub do servidor

1. Abra **Hub de arquivos** na lateral. Confira o servidor, procure pelo título, descrição, tag, nome do arquivo ou autor e filtre por categoria, disponibilidade ou favoritos. Cada servidor mantém seu catálogo e suas transferências.
2. Escolha **Nova publicação** ou solte uma pasta no catálogo. Dê um título e acrescente descrição, categoria e tags para facilitar a busca. Em **Escolher conteúdo**, adicione arquivos ou pastas. Confira os caminhos relativos, desmarque o que deve ficar de fora e revise o público antes de publicar. O Manga ignora arquivos ocultos, links e atalhos. **Arquivo avulso** continua compatível com a versão 2.3.
3. Ao publicar, você vira o primeiro seed. Mantenha o Manga e o servidor abertos e os originais no lugar. Abra **Fontes** para ver quem oferece cópias completas e quem tem partes. Mesmo sem um seed, o conjunto das partes verificadas pode cobrir o pacote todo.
4. Em **Escolher arquivos**, marque só as pastas ou os arquivos que quer baixar. Veja o tamanho da seleção e o espaço livre. O Manga mantém as subpastas e acrescenta um número se o nome já existir. Você pode baixar o que estiver disponível e deixar o restante na fila.
5. Em **Transferências**, acompanhe o progresso de cada arquivo, use a bandeira para dar prioridade ou edite a seleção. **Pausar** guarda as partes e interrompe o envio daquele download. **Retomar** aproveita o progresso salvo. Cancelar ou desmarcar um download incompleto descarta suas partes ao confirmar. Os arquivos concluídos continuam salvos.
6. Durante o download, outros participantes podem receber as partes verificadas. **Você vira seed automaticamente assim que o Manga confere cada arquivo.** Em **Meus envios**, use **Stop · Parar envio** por arquivo ou pacote. A cópia fica no disco e a escolha vale até você voltar a enviar, mesmo depois de reabrir o programa. Se você for o último seed, outras pessoas poderão ter de aguardar.
7. Quem publicou pode editar os detalhes sem interromper os downloads. Para trocar o conteúdo, crie uma nova publicação. **Retirar do hub** remove o anúncio conforme os participantes se conectam. As cópias concluídas ficam com quem baixou.

### Envie arquivos e pastas em particular

1. Abra o PV ou grupo privado. Use **+ → Enviar arquivos**, **Ctrl + Shift + U** ou arraste os arquivos e as pastas para a conversa. Confira o destinatário ou grupo na revisão. No PV individual, o contato precisa estar online com o Manga 2.4 ou mais recente. Em um grupo com a 2.4, o cartão pode aguardar cada pessoa. Para baixar, é preciso encontrar alguém que tenha as partes do arquivo. Se alguém estiver offline, deixe a revisão aberta até a pessoa voltar.
2. Clique no cartão para escolher o que baixar. As fontes e os arquivos ficam restritos àquela conversa. O seed automático funciona da mesma forma, somente entre os participantes.
3. **+ → Arquivos privados** também abre os downloads e os envios daquela conversa. Apagar o histórico local preserva essas transferências. Use **Stop** para interromper sua contribuição. Se o autor excluir a mensagem para todos, o envio será retirado e os downloads incompletos serão cancelados conforme cada dispositivo receber a atualização.

No hub e no privado, o Manga não limita o tamanho de cada arquivo. Confira o espaço e o sistema de arquivos da pasta de destino. Reserve espaço no perfil para a verificação. Um pacote aceita até 4.096 arquivos e um índice de até 1 MiB. Cada dispositivo pode manter até 256 anúncios públicos por servidor. Confira a origem dos arquivos antes de abri-los.

### Envie e guarde arquivos

Em um canal de texto, arraste até quatro arquivos de até 10 MiB cada, use **+** ou cole uma captura de tela. Uma colagem de texto muito extensa pode virar um anexo de texto. Confira as imagens pela lupa e arraste as miniaturas para mudar a ordem ou use as setas. Cada arquivo vira uma mensagem. A primeira recebe a legenda. O lápis muda o nome mostrado no chat e mantém a extensão e o arquivo no computador. O arquivo enviado pode conter metadados. O destinatário escolhe se quer baixá-lo do autor. Mantenha o Manga aberto para que os outros consigam obter os arquivos enquanto estão disponíveis.

Clique para revelar uma mídia oculta. Amplie as imagens e use a roda do mouse para mudar o zoom. As setas percorrem as imagens disponíveis. As prévias de som e vídeo cobrem até um minuto. Para enviar voz, clique no microfone do campo de escrita, pare a gravação e escute antes de enviar. Os controles de gravação informam quando o microfone está indisponível.

Em um privado, clique no disco de uma mídia incorporada à mensagem e já baixada se quiser guardá-lo para abrir offline. O histórico de anexos guarda até 128 arquivos ou 128 MiB por servidor neste dispositivo. Essa cota exclui os arquivos que você baixa pelo cartão de envio privado. **Salvar em uma pasta** cria uma cópia externa que você administra.

### Apague sua cópia local

O Manga guarda as últimas 1.000 mensagens de cada PV ou grupo privado nos dispositivos dos participantes. A recuperação de acesso não inclui essas conversas, os anexos guardados no chat ou os rascunhos. A opção **Apagar só para mim** remove uma mensagem do seu histórico. Nos três pontos, **Apagar histórico local** remove a conversa deste dispositivo. Em **Privacidade → Histórico e arquivos → Apagar conversas privadas**, você pode limpar os privados deste servidor de uma vez.

Essas ações mantêm as cópias dos outros participantes, as mídias que você adicionou à coleção pessoal e os arquivos salvos em pastas externas. **Excluir mensagem** pede a exclusão de uma mensagem sua ainda disponível na sessão. Uma cópia que outra pessoa já guardou pode continuar existindo.

### Encontre um ajuste e escolha onde ele vale

Dentro de um servidor, clique na engrenagem ao lado do fone para abrir **Configurações**. No Início, use a engrenagem ao lado do perfil. As 13 páginas incluem **Privacidade**, **Aparência** e **Idioma**.

![Em Meu perfil, a foto de Alex aparece ao lado de Trocar foto e da lixeira. Abaixo, há oito avatares padrão.](guide/configuracoes.png)

Pressione **Ctrl + F** e digite, por exemplo, **ruido**, **volume do jogo** ou **60 fps**. A busca aceita palavras sem acento e mostra os ajustes na mesma janela. Use as setas para cima e para baixo e pressione **Enter** para abrir o resultado. **Esc** limpa a pesquisa. Com a busca vazia, **Esc** fecha o painel.

O Manga salva as alterações automaticamente. Em **Meu perfil**, pressione **Enter** ou saia do campo para confirmar um nome válido. O rodapé da barra lateral indica onde o ajuste vale.

- No **Início**, você define o perfil para novos servidores e o padrão de áudio e vídeo. Alterar esse padrão também afeta uma chamada que usa a opção geral.
- Dentro de um **servidor**, você escolhe seu nome e avatar naquele grupo. Em **Microfone**, **Perfil de voz**, **Saída de áudio**, **Transmissão** e **Sons e avisos**, use **Usar padrão do Manga** para voltar a seguir as escolhas gerais da seção aberta.
- **Atalhos**, **Atualizações** e **Armazenamento e dados** valem para o aplicativo neste computador. Os atalhos do jogo controlam a chamada ativa.

### Escolha uma foto de perfil

Em **Meu perfil**, confira **Compartilhar foto** antes de escolher a imagem. A opção começa ligada em perfis novos. Se já usava uma foto na 1.15.0, ela continua privada até você ativar a opção.

Clique em **Adicionar foto** ou **Trocar foto**. Escolha um PNG ou JPEG de até 16 MiB, com no máximo 25 megapixels e 8.192 pixels por lado. Arraste a imagem para enquadrar. Use a roda do mouse ou o controle de **Zoom** para ampliar. Você pode girar, espelhar e ajustar brilho e contraste.

Confira a prévia circular e clique em **Aplicar recorte**. **Cancelar** mantém a foto anterior e a escolha de compartilhamento. O Manga guarda só o recorte, sem os metadados da imagem. O arquivo original permanece intacto. Use **Ajustar foto** para reenquadrar a cópia salva ou a lixeira para voltar ao avatar padrão.

![O painel Ajustar foto de perfil mostra o enquadramento à esquerda e a miniatura circular ao lado dos ajustes.](guide/recorte-perfil.png)

A foto do **Início** vale para os servidores que seguem o perfil geral. Para escolher outra em um servidor, abra **Meu perfil** dentro dele. A seta curva volta a usar a foto do Início. Se mudar **Compartilhar foto** dentro de um servidor, esse grupo passa a ter sua própria escolha.

Com a opção ligada, membros com acesso a um canal em comum podem receber de você uma miniatura de 128 × 128 pixels desde a versão 1.16.0. A partir da 1.17.0, outro participante autorizado do mesmo servidor também pode fornecer uma cópia quando você estiver offline. O Manga confere a assinatura do autor, a versão e a integridade da imagem. A foto aparece ao lado do nome nos canais e nas conversas privadas. O controle de foto de perfil é independente das imagens que você envia no chat.

Ao desligar a opção ou remover a foto, quem estiver conectado volta a ver o avatar padrão. Quem estiver offline recebe a mudança quando reencontrar você ou outro membro autorizado que já tenha a atualização e compartilhe o cache. Uma pessoa pode ter guardado uma cópia da foto recebida.

### Escolha quais avisos ouvir

Abra **Configurações → Sons e avisos**. Os oito sons começam ligados e o **Volume dos avisos** começa em 50%. Use o botão de reprodução ao lado de um som ligado para ouvi-lo neste PC. Para desligar só aquele aviso, clique no interruptor da linha.

![Os oito interruptores de Sons e avisos e a barra de volume em 50%.](guide/sons.png)

- **Entrada e saída.** O aviso de quem entra e o de quem já estava no canal usam a mesma gravação. Você pode ajustar cada um separadamente. Quando alguém sai, só quem continua na chamada ouve o aviso de saída.
- **Microfone.** Só você ouve quando ativa ou silencia seu microfone.
- **Transmissão.** Quem está na chamada ouve o início e o fim. Mudar a qualidade do vídeo mantém a transmissão e não repete os avisos.
- **Mensagem recebida.** Um PV ou grupo privado pode avisar mesmo fora de uma chamada. Cada canal começa sem som. Para ouvir avisos de novas mensagens enquanto estiver em outra conversa, use **Ativar som deste canal** nos três pontos. Em **Notificar só menções e respostas**, você reduz também as não lidas. É possível silenciar uma conversa por um período ou silenciar apenas um tópico.
- **Avisos discretos no computador.** A opção começa desligada. Ative em **Configurações → Chat** para ver um ponto no ícone quando houver mensagens não lidas. Se o Manga estiver em segundo plano, ele também avisa ao receber um privado, uma menção ou uma resposta de canal com menção. O aviso não mostra nomes nem o conteúdo das conversas. No macOS, observe o ícone na barra de menus e o Dock.
- Para enviar sem tocar o aviso nos clientes compatíveis, comece o texto com `@silent ` ou clique com o botão direito no botão de envio. O sino riscado indica esse modo. Confira o texto e envie. A mensagem ainda pode aparecer nas não lidas.

O volume dos avisos vai de 0% a 100% e acompanha o dispositivo escolhido em **Saída de áudio**. Ajustá-lo preserva os volumes de voz e do jogo. Ao ensurdecer, você silencia os avisos da chamada. Para silenciar também as mensagens, desligue **Mensagem recebida**. O Manga já inclui os arquivos e reproduz cada som localmente.

### Abra os menus do microfone e do fone

No canto inferior esquerdo, clique com o **botão direito** no microfone ou no fone para abrir o menu. Na barra central da chamada, você também pode usar as setas ao lado dos ícones. Um clique normal no microfone continua servindo para silenciar ou voltar a falar. No fone, ele desliga ou liga o som da chamada.

**No menu do microfone**, escolha o **Dispositivo de entrada** e o **Perfil de entrada**. Ajuste o **Volume de entrada** e observe o **Nível de entrada** enquanto fala. O medidor mostra o sinal depois dos filtros. Abrir o menu mantém o microfone silenciado se ele já estava desligado.

![Menu do microfone com a entrada selecionada, o perfil Entrada direta, o volume em 100% e o nível de entrada.](guide/microfone.png)

**No menu do fone**, escolha o **Dispositivo de saída** e ajuste o **Volume de saída**. Isso muda o que você ouve e preserva o equilíbrio entre as vozes e o jogo. Seus amigos continuam ouvindo sua voz e a transmissão no mesmo volume.

![Menu do fone no rodapé com a saída escolhida, o volume em 50% e o acesso às configurações de voz.](guide/fone.png)

Os dois volumes são independentes. Cada um começa em **100%** e vai de **0% a 200%**. Comece baixo e suba aos poucos. Depois de clicar na barra, use as setas para a esquerda e para a direita para ajustar um ponto por vez. **Clique duas vezes** na barra para voltar a 100%. Em 0%, o sinal fica em silêncio e o dispositivo continua ativo. Para desligar a captura, clique no ícone do microfone.

Em qualquer menu, **Configurações de voz** abre a seção correspondente. Pressione **Esc** para voltar ou fechar o menu.

### Ajuste o áudio e o vídeo durante a chamada

Em **Microfone**, selecione uma entrada. Em **Saída de áudio**, escolha onde ouvir a chamada e ajuste os volumes de voz e jogo separadamente. **Padrão do Windows** acompanha o dispositivo que o sistema usa. Para manter o mesmo fone, escolha o nome dele na lista.

A troca de dispositivo mantém a chamada e respeita o microfone silenciado. Se estiver segurando a tecla de fala ao trocar a entrada, solte e pressione de novo. O som pode pausar enquanto o Windows abre o novo dispositivo. Se ele não aparecer, reconecte-o e clique em **Atualizar**.

Em **Transmissão**, ajuste a resolução, a taxa de quadros, o codificador e a exibição do cursor. Ao aplicar uma mudança, o vídeo pode pausar por um instante. A voz continua e o Manga mantém a janela ou tela que você escolheu.

### Escolha seu perfil de voz

Abra **Configurações → Perfil de voz** na engrenagem ao lado do fone. Escute o resultado em **Testar microfone**. Os filtros funcionam neste computador.

- **Voz focada** é o padrão. O isolamento reduz o som do ambiente. O **Cancelamento de eco** reduz o retorno das vozes e do áudio que você ouve pelo Manga nos alto-falantes. O **Ganho automático** equilibra o volume da sua voz sem mudar o nível do Windows.
- **Entrada direta** transmite o sinal do microfone sem esses três filtros.
- **Personalizado** permite mudar cada filtro. Quando você altera um controle, o Manga seleciona esse perfil e guarda sua combinação. Você pode voltar a ela depois de testar os outros dois.

![Perfil Personalizado com isolamento ligado e os controles de eco e ganho desligados.](guide/voz.png)

### Apertar para falar

Em **Configurações → Atalhos**, escolha a tecla nas setas e ative **Apertar para falar**. A opção começa desligada. Você pode usar F2, F3, F5, F6, F7, F12 ou os botões laterais Mouse 4 e Mouse 5. Prefira uma tecla livre no jogo.

Por padrão, segure **F6** para falar e solte para silenciar. A tecla funciona com o jogo em foco ou com o Manga minimizado, mesmo com os demais atalhos de jogo desligados. O botão do microfone e **Ctrl + Shift + M** passam a pausar ou retomar a tecla. Ao trocar de canal, encerrar um teste de voz ou reativar o som, solte a tecla antes de usá-la de novo. Desligar o recurso mantém o microfone silenciado até você ligá-lo.

![Atalhos com a tecla F7 selecionada para falar durante o jogo.](guide/atalhos.png)

### Isolamento de ruídos

**Se o vento vem do microfone de outra pessoa**, em **Membros** clique com o botão direito no nome dela e ative **Reduzir vento**. A mudança vale só para a voz dela no seu PC, mesmo que ela ainda use uma versão anterior. O jogo e as demais vozes continuam iguais. A opção desliga quando essa pessoa se desconecta do servidor.

![No perfil de um participante, Reduzir vento fica logo abaixo do volume da voz.](guide/vento.png)

**Se o vento vem do seu microfone**, use **Voz focada**. O isolamento vem ligado e ajusta o filtro quando detecta o som grave das rajadas. Também ajuda com ventilador, teclas e cliques do mouse. Outra voz, como a da TV, ainda pode passar. Se o vento bater direto na cápsula, mude a posição do microfone ou use uma espuma protetora.

**Durante a chamada**, abra o botão de ajustes ao lado do botão vermelho e alterne **Isolamento de ruídos** em **Áudio da chamada**. A mudança vale na hora para esse servidor e mantém o estado do microfone.

Para ouvir a diferença com a sua voz, siga estes passos.

1. Silencie o microfone da chamada e deixe o som ativo. No menu do microfone, escolha **Configurações de voz** ou abra **Configurações → Microfone** pela engrenagem.
2. Clique em **Testar**, fale e observe a barra de nível. Faça uma pausa e digite algumas palavras para testar o teclado. Clique em **Concluir** ou aguarde oito segundos.
3. Clique em **Ouvir** e alterne **Isolamento de ruídos** durante a reprodução. Você pode ouvir a mesma frase quantas vezes quiser. Só você ouve a amostra. Ela fica na memória do PC e não é enviada à sala.
4. Use **Descartar** para apagar a amostra. Trocar de entrada ou sair da seção também a apaga. O Manga mantém a última opção de isolamento que você escolher.

Para mudar o padrão geral, faça o ajuste pelo **Início**. Dentro do servidor, **Usar padrão do Manga** em **Microfone** restaura o dispositivo, o volume de entrada e o perfil de voz gerais. Para restaurar só os filtros, use o mesmo botão em **Perfil de voz**.

### Conexão

Você não precisa alugar uma máquina, cadastrar um domínio ou cadastrar os amigos em uma plataforma. Para acessar pela internet, o Manga usa a infraestrutura de conexão do Iroh. Por padrão os pares passam a usar caminhos diretos sempre que possível. Um retransmissor externo pode carregar o tráfego cifrado se a rede bloquear a conexão direta.

**Só relay** fica desligado por padrão. Em **Opções avançadas**, ative essa opção para evitar conexões diretas do seu PC com os demais participantes. O Manga lembra a escolha para esse servidor. Para mudar depois, clique em **Desconectar servidor**, clique com o botão direito nas iniciais e abra **Ajustar conexão e apelido**, altere a opção e clique em **Abrir servidor**. O proprietário pode conferir a opção do próprio PC em **Painel P2P → Conexão**.

O serviço de retransmissão ainda vê seu IP. Outros membros podem ter visto seu endereço em chamadas anteriores. Eles ainda podem se conectar diretamente entre si. Essa opção pode elevar a latência e prejudicar o vídeo em HD. Os [retransmissores públicos do Iroh](https://www.iroh.computer/pricing) têm limite de tráfego e não oferecem garantia de disponibilidade.

Se o grupo preferir operar a própria retransmissão, o responsável encontra o [pacote para Windows e Linux](../../mesh/relay/README.md#build-or-unpack) junto aos arquivos da versão. Sigam o [passo a passo de relay próprio](relay.md) antes de criar o servidor. Cada participante importa a rede uma vez e recebe o convite da sala separadamente.

![Exemplo local de servidor Híbrido com relay próprio e Só relay ativado.](guide/rede.png)

## 3. Convide os amigos

O **Painel P2P** é exclusivo do proprietário. O Manga reconhece a chave do dispositivo que criou aquele servidor. Mudar seu nome ou avatar mantém suas permissões. **Ctrl + Shift + P** abre o painel nos servidores que você criou. Nos demais, abre **Minha rede**, com seus ajustes pessoais.

1. Dentro do servidor, clique em **Convidar** ou abra **Painel P2P → Convites**. Em **Acesso**, escolha **Servidor inteiro** ou apenas **Gameplay**.
2. Deixe a validade em **1 hora** e **Uso único, para um dispositivo** ligado. Clique em **Gerar convite** e depois **Copiar convite**.
3. Envie o código iniciado por `P2P2-` a apenas uma pessoa. Gere outro para a próxima. Fique online até que cada uma conclua a primeira entrada.
4. O amigo clica na seta verde abaixo do **+** ou escolhe **Entrar com convite** no Início, cola o código com **Ctrl + V** e clica em **Continuar**. Ele confere o nome do grupo, escolhe o apelido e pode revisar os detalhes em **Opções avançadas**. Se tiver dúvida, comparem a chave pública completa por outro canal confiável.
5. O amigo clica em **Entrar** e depois em **Gameplay**. Assim que a entrada é autorizada, o servidor fica salvo na barra dele. Enquanto aparece **Conectando…**, clicar no ícone retoma a tela de entrada. É possível cancelar nessa tela.

O convite é uma credencial. Ele pode permanecer no histórico da área de transferência do Windows. A validade limita a primeira entrada. Quem já recebeu autorização pode voltar mesmo depois do vencimento.

> Um novo membro pode ler as mensagens ainda guardadas nos canais permitidos. Para receber alguém sem expor o histórico anterior, crie um novo canal e faça um convite limitado a ele.

## 4. Teste a continuidade

Com três pessoas em **Gameplay**, peça a um convidado para iniciar **Transmitir → Vídeo de teste → Iniciar teste**. A cena de teste não mostra o monitor e não inclui áudio. Peça ao outro convidado para clicar em **Assistir** no cartão da transmissão e confirmar que vê a imagem.

Antes de sair, o proprietário pode abrir **Painel P2P → Conexão → Ver rotas**. A lista mostra como o seu PC chega a cada pessoa e o tempo de ida e volta. **Direta** indica um caminho sem relay de transporte e **Relay** indica retransmissão. Um voluntário pode repassar vídeo em qualquer um desses caminhos.

Clique em **Conferir**. Cada dupla dos demais participantes da voz conta quando os dois informam contato entre si. Com três pessoas no canal, há uma dupla a conferir. Com cinco, há seis duplas. Aguarde a confirmação e pergunte se todos se ouvem. Se faltar um contato, confira os canais e tente de novo. O resultado é um indício recente e expira em 15 segundos. Ele não prevê uma mudança de rede.

![Consulta com dois convidados em rotas diretas no mesmo computador. O Manga recebeu os dois relatos de contato.](guide/rotas.png)

Agora o proprietário pode clicar com o botão direito no ícone do grupo e escolher **Desconectar servidor** ou usar **Sair do Manga** na bandeja. Se os dois convidados já tiverem uma rota válida entre si, a chamada pode continuar. Em **Conexão**, confiram a nova coordenação temporária. Ela organiza a sincronização. A administração dos canais e a autorização de novos membros continuam com o proprietário.

Se uma pessoa que transmite sair, só o vídeo dela termina. As outras transmissões continuam. Se restar alguém sozinho, essa pessoa pode continuar no canal. Quando todos saírem, a chamada termina e os servidores salvos continuam no computador de cada membro.

## 5. Transmita a partida

### Escolha qual tela assistir

Você entra só na voz. Os cartões ficam centralizados abaixo do vídeo. O grupo acompanha o centro da imagem quando você abre ou fecha o chat. Cada pessoa tem um cartão com nome, avatar e estado do microfone. Quem transmite aparece com um cartão adicional **Ao vivo** ao lado do seu. A contagem da chamada continua mostrando o número de pessoas.

1. Clique em **Assistir** para receber a imagem e o som daquela tela. O destaque indica qual transmissão você está vendo.
2. Se os cartões não couberem, use as setas laterais ou a roda do mouse para ver os demais. Com o teclado, use **←** e **→**, **Home** e **End**. Pressione **Enter** no cartão da tela para ativá-lo. Navegar pela faixa mantém o vídeo atual.
3. Para trocar, escolha **Assistir** em outra tela. Para voltar só à voz, clique no cartão em destaque ou em **Parar de assistir**. Se a transmissão terminar, você continua na conversa e pode escolher outra.

![Três pessoas com os cartões centralizados abaixo da área de transmissão e o chat aberto.](guide/participantes.png)

![Cinco pessoas e duas transmissões na mesma chamada. A faixa fica abaixo do vídeo e acima dos controles de voz.](guide/telas.png)

Você também pode transmitir enquanto assiste a outra pessoa. **Sua tela** volta à sua prévia. Encerrar a sua transmissão mantém as outras no ar. Para que todos possam escolher entre várias telas, usem o Manga 1.10.0 ou mais recente.

### Compartilhe sua tela

Abra o jogo e mantenha a janela restaurada. Entre no canal de voz e clique em **Transmitir**. As prévias da Galeria ficam no PC e são liberadas ao sair do menu. A miniatura pode cortar as bordas para preencher o cartão. A transmissão mostra a fonte inteira. Selecione a fonte e confira o resumo no rodapé antes de clicar em **Transmitir**.

- Em **Janelas**, pesquise pelo título ou pelo aplicativo. Confira a miniatura ao vivo, o nome e o ícone. Conteúdo protegido pode aparecer sem prévia. O **Som do app** começa ligado e pode incluir outras janelas do mesmo aplicativo.
- Em **Telas**, escolha um monitor pela prévia. **Tudo o que aparecer nele ficará visível, inclusive notificações.** O **Som do PC** começa ligado e inclui os sons do sistema e dos outros aplicativos. O áudio do próprio Manga fica de fora.
- Para transmitir em silêncio, desligue o som antes de confirmar. A Galeria mantém sua escolha separadamente para janelas e telas enquanto estiver aberta. O microfone da chamada tem controle próprio. **Vídeo de teste** usa um padrão em movimento sem enviar áudio ou capturar sua área de trabalho.

![Painel de transmissão do Windows com vídeo de teste, seleção de resolução, taxa de quadros e uso de internet.](guide/qualidade.png)

Comece com **1080p a 60 FPS**. Em **Uso de internet**, escolha **Automático** para reduzir a qualidade se faltar upload. **Economizar dados** usa menos internet. **Equilibrado** combina nitidez e consumo moderado. **Mais detalhes** prioriza a nitidez. Para ver a meta em Mbps por cópia, passe o mouse sobre uma opção.

No Híbrido e no Comunitário, o modo **Automático** começa com uma meta de 8 Mbps por cópia em 1080p a 60 FPS. No Isolado, a opção inicial é **Mais detalhes**. O Manga aceita até **1440p a 60 FPS**, conforme o equipamento e a conexão.

Para trocar a fonte ou o som, clique na engrenagem do vídeo. Se já estiver transmitindo o monitor, as prévias começam ocultas. **Ver prévias** pode revelar as outras janelas para quem estiver assistindo à tela.

Se as filas de envio continuarem cheias para a maioria dos destinatários imediatos, a taxa adaptativa reduz a qualidade por etapas. O vídeo pode pausar por um instante a cada troca. A resolução e a frequência podem cair até **720p a 30 FPS** e a meta até 750 kbps. A voz permanece conectada. Para recuperar a qualidade depois que o upload melhorar, abra **Ajustar transmissão**, confira a seleção e clique em **Aplicar**. A qualidade não volta a subir sozinha.

Se só um espectador tiver problemas, confiram as rotas dele. Quedas de FPS já no transmissor podem indicar sobrecarga do codificador. Nesse caso, experimente **720p a 30 FPS**.

Clique nos números de FPS na parte de baixo do vídeo. Para quem transmite, **Perfil** mostra a meta adaptativa quando ativa. **Taxa de vídeo** mede uma cópia codificada. **Upload P2P de vídeo** soma as cópias que seu PC enfileira para envio, inclusive os repasses. Por exemplo, um vídeo de 10 Mbps enviado a três amigos pode usar cerca de 30 Mbps de upload antes da sobrecarga de rede. Um voluntário pode assumir parte desse envio.

Para quem assiste, **Origem** indica que o transmissor envia o vídeo a você. **Voluntário** indica que alguém repassa o vídeo. **Direta** e **Relay** descrevem a rede usada nesse último trecho. A ida e volta exibida corresponde a esse trecho. Na origem, a tela mostra a maior ida e volta entre os destinatários imediatos.

Use **F11** para ampliar, **Esc** para voltar e **Ctrl + Shift + S** para abrir ou encerrar a transmissão. **Ctrl + Shift + H** sai da voz sem apagar o servidor.

## Escolha a política do grupo

| Política | Onde funciona | Quem pode repassar vídeo |
| --- | --- | --- |
| **Isolado** | Rede IPv4 privada selecionada, inclusive uma rede virtual compatível | A transmissão vai direto de quem publica a cada espectador |
| **Híbrido** | Internet, com rotas diretas e apoio do Iroh | Espectadores que optarem por ajudar |
| **Comunitário** | Internet, com o mesmo transporte do Híbrido | Também aceita voluntários do canal que estejam sem assistir |

Para criar um segundo grupo, clique no **+** da barra superior. Abra **Opções avançadas** se quiser escolher outra política. Quando estiver dentro de um servidor, pode copiar a estrutura dos canais dele. Cada grupo tem chaves, conversas e permissões próprias. Os membros de um grupo não recebem a lista dos demais.

**Isolado** é indicado para uma LAN em que os computadores conseguem se alcançar diretamente. Selecione o adaptador certo em cada PC. A opção **Somente neste PC** limita a conexão ao próprio computador. Uma rede virtual pode depender de serviços próprios. Alterar a política de um servidor existente exige criar outro e convidar os membros novamente.

Nos dois modos de internet, participantes com conexão direta podem descobrir seu IP. Um retransmissor pode observar endereços, horários, identificadores de conexão e volume. A lista de servidores e o histórico não são publicados em um catálogo central. Um membro autorizado pode copiar mensagens e gravar o que vê. O protocolo ainda é experimental.

## Controle o upload de vídeo

Abra a engrenagem ao lado do fone e selecione **Configurações → Rede e contribuição → Repasse de vídeo**. O repasse ajuda outras pessoas a assistir à tela que você escolheu. O Manga soma todos os repasses deste PC, mesmo em servidores diferentes.

![Em Rede e contribuição, 50% de 40 Mbps permitem repassar até 20 Mbps.](guide/contribuicao.png)

### Escolha quanto upload usar

Em **Upload total do PC**, use **−** ou **+** para mudar o percentual em passos de 5 pontos. A escolha fica salva neste PC.

- **50%** é o padrão. Com 40 Mbps disponíveis, o Manga pode usar até 20 Mbps para repassar vídeo.
- Com **75%**, o teto sobe para 30 Mbps nessa mesma conexão.
- **Sem limite** remove o teto de velocidade do PC. Clique em **Usar 50%** para voltar ao padrão.

**Seguir o PC** usa esse ajuste sem um teto extra. Se o servidor já tiver um limite menor, ele continua valendo. Para removê-lo, clique em **Seguir o PC** ao lado do valor em Mbps. No Início, esse limite extra vale para novos servidores.

**Cota por sessão** limita o total de dados repassados nesse servidor. O padrão para novos servidores é **Sem limite**, salvo se você já escolheu uma cota no Início. O Manga preserva as cotas salvas.

- Para definir uma cota, clique em **Usar 1 GiB** ou no valor oferecido e ajuste com **−** e **+**.
- Para removê-la, clique em **Sem limite** ao lado da cota. O consumo da sessão continua visível. A velocidade do servidor e o percentual do PC permanecem iguais.
- Perto do limite, o Manga reserva espaço para pacotes em trânsito e pausa o repasse. Aumente ou remova a cota para retomar. Sua transmissão, a voz e o chat ficam fora dessa contagem.

### Quando o repasse acontece

No Híbrido e no Comunitário, o padrão é **Enquanto assisto**. Você pode ajudar até três pessoas a assistir à tela selecionada. Ao trocar de tela, o repasse muda junto. Ao parar de assistir, ele termina. Selecione **Nunca** para desativar a contribuição. O Manga mantém as escolhas já salvas.

A opção **Mesmo sem assistir** existe apenas no Comunitário. Quem ajuda sem assistir repassa vídeo cifrado sem receber a chave de vídeo ou o áudio do jogo. No Isolado, cada pessoa recebe a imagem diretamente de quem transmite.

### Se a conexão piorar

O Manga acompanha o upload pelo Windows e observa o atraso e as perdas da chamada. Ele considera o uso de outros programas e só repassa quando há espaço para uma cópia inteira. Um vídeo em 1080p a 60 FPS, por exemplo, precisa de uma margem de 18 Mbps por espectador. Com um percentual definido, o repasse aguarda uma estimativa de upload.

Mesmo em **Sem limite**, a voz tem prioridade. Se a rede ficar congestionada, o Manga reduz ou pausa o repasse. Quem transmite pode enviar a imagem diretamente aos espectadores. Quando a rede melhora, o repasse volta aos poucos na mesma chamada. Isso também funciona na bandeja, com as métricas desativadas e sem iniciar outro teste de internet.

## Volte sem outro convite

Entre com o mesmo usuário do Windows e clique nas iniciais do servidor na barra superior. Passe o mouse sobre cada ícone para conferir o nome, o estado e o início do ID. O ID ajuda a distinguir grupos com nomes iguais. Use o botão direito no ícone para abrir as opções do servidor.

- **Início** mantém as conexões abertas, inclusive a chamada.
- **Desconectar servidor** encerra a conexão com aquele grupo e mantém o acesso salvo.
- **X** mantém a sessão na bandeja. **Sair do Manga** encerra todas as conexões nesse PC. Ao reabrir, clique nas iniciais do servidor e depois no canal de voz.
- **Esquecer neste PC** remove o acesso local após confirmação. Use essa opção apenas se quiser excluir o acesso. Quem tem a única chave do proprietário pode perder a administração para sempre.

Se o grupo não aparecer, abra a lista de servidores no topo e confira a conta do Windows. O Manga mostra os acessos protegidos deste perfil. Grupos antigos de FX1 ou FX2 precisam de um novo servidor e de novos convites.

Se todos estavam offline e os endereços mudaram, duas pessoas já autorizadas podem restabelecer o contato.

1. Ambas abrem o mesmo servidor salvo, mesmo que apareçam sozinhas.
2. Uma abre **Configurações → Rede e contribuição → Métricas e conexão → Reconectar → Copiar código de reconexão** e envia o código `P2PR2-` em particular.
3. No modo isolado, **Reconectar** fica direto em **Rede e contribuição**. A outra pessoa abre **Reconectar** no mesmo servidor, cola o código e clica em **Reconectar**. As duas precisam ter pelo menos um canal em comum.
4. Confiram a lista de participantes. Depois de conectado, o grupo atualiza os contatos que cada pessoa pode conhecer.

Um código de reconexão contém a rota e uma prova pública de acesso. Ele serve para reencontrar alguém já autorizado. Para admitir um dispositivo novo, use **Convites** com o proprietário online.

## Gerencie acessos e dados

### Controle o espaço dos arquivos

Em **Configurações → Armazenamento e dados**, há quatro opções independentes para todos os servidores deste PC. Todas começam ligadas.

- **Baixar fotos de perfil** busca automaticamente as miniaturas que faltam. Se ninguém tiver uma cópia disponível, aparece o avatar padrão. O Manga tenta de novo assim que o autor ou outra fonte autorizada se conectar. Desligar a opção preserva as cópias já recebidas.
- **Compartilhar fotos em cache** permite enviar cópias verificadas a membros autorizados do mesmo servidor com acesso a um canal em comum. Desligue a opção para parar de fornecer essas cópias. Para mudar quem recebe a sua própria imagem, use **Meu perfil → Compartilhar foto**.
- **Baixar sons ao conectar** busca os efeitos que faltam. Se desligar, clique no cartão com a nuvem para baixar e ouvir só aquele som.
- **Compartilhar sons em cache** permite enviar cópias verificadas a outros membros autorizados. Desligar interrompe o envio das cópias de terceiros e mantém disponíveis os sons que você cadastrou.

Em **Cache**, use as setas para ajustar o limite de espaço e o prazo desde o último uso. Os valores iniciais são **256 MiB** e **30 dias**. Você pode escolher de 16 a 2.048 MiB e de 1 a 90 dias. Ao atingir o limite, o Manga descarta primeiro as cópias usadas há mais tempo.

![Em Cache, os controles para baixar e compartilhar fotos e sons ficam no rodapé.](guide/cache.png)

Use **Limpar cache → Confirmar limpeza** para apagar as cópias temporárias. As fotos escolhidas, os fundos de canais, os sons que você enviou, as identidades, os convites e os históricos permanecem guardados. Ao reabrir o perfil, o Manga pode recriar a miniatura.

Em **Por servidor**, confira o espaço usado por imagens, sons e outros arquivos. Cada perfil tem sua própria lista de arquivos. O total em disco conta uma única vez os arquivos idênticos, mesmo quando aparecem em mais de uma linha.

### Mude a pasta dos servidores

Na primeira abertura, o Manga usa a pasta padrão ou a pasta do seu perfil anterior. Você pode mudar o local depois em **Configurações → Armazenamento e dados → Pasta**.

1. Clique em **Escolher pasta** e indique onde criar a subpasta **Servidores**. Prefira uma pasta local que esteja sempre disponível.
2. Confira o destino e clique em **Mover agora**. O Manga verifica os dados copiados antes de mudar para a nova pasta. Se a cópia falhar, a origem continua em uso.
3. Para desfazer a mudança, use **Voltar ao padrão** e confirme. Se desconectar a unidade, reconecte-a antes de abrir os servidores.

As fotos e o cache acompanham a pasta dos servidores. As preferências gerais, as atualizações e as métricas continuam na pasta do aplicativo. A proteção das identidades está ligada à conta do Windows. Mover a pasta não transfere o acesso para outra pessoa.

### Cuide dos acessos

- **Revogar** impede o uso futuro de um convite. A pessoa que já entrou mantém a autorização.
- **Painel P2P → Acessos → Bloquear** remove um dispositivo e revoga todos os convites abertos. Compare as chaves completas se duas pessoas usarem o mesmo apelido. Um participante pode copiar a própria chave em **Rede e contribuição → Métricas e conexão → Reconectar → Copiar chave**.
- Um grupo temporariamente desconectado pode demorar a descobrir um bloqueio. A remoção não apaga cópias que alguém já salvou.
- Para esquecer um servidor, desconecte-o, abra **Esquecer neste PC** e digite o nome solicitado. A exclusão abrange a identidade, o histórico e os ajustes locais desse servidor. O Manga não tem uma central de recuperação.
- O Manga guarda a identidade P2P e o histórico permitido com proteção vinculada à conta do Windows. São até 200 registros de mensagem por canal. Os históricos privados ficam separados, apenas nos dispositivos participantes. A gravação de diagnósticos é opcional.

## Resolva problemas frequentes

| Sintoma | O que verificar |
| --- | --- |
| Recebi um código FX1 ou FX2 | Peça a quem criou o grupo que crie um servidor no Manga atual e envie um convite `P2P2-`. |
| Convite vencido ou já utilizado | Se já entrou neste PC, abra o servidor salvo. Para outro dispositivo, peça um novo convite. Confira o relógio do Windows. |
| Só aparece uma pessoa | Verifique se todos abriram a mesma identidade de servidor e se têm um canal em comum. Tente um código de reconexão recente. |
| A chamada usa relay | A rota direta pode estar bloqueada pelo roteador, CGNAT ou pela rede. Teste uma qualidade menor. A velocidade do retransmissor público varia. |
| A voz falha | Confira o microfone e a saída, use fones e verifique as permissões do Windows. Marque **Voz** nas métricas se a coleta estiver ligada. |
| O vídeo aparece preto ou sem imagem | Confira se a tela está ligada, restaure a janela e teste o modo sem bordas. Alguns jogos e conteúdos protegidos impedem captura. Compare com o vídeo de teste. |
| A captura de jogo não abre | Confira se o FFmpeg veio junto do executável. Se estiver usando o ZIP, extraia toda a pasta. |

A referência atual admite até 12 participantes visíveis por dispositivo e até 24 canais por servidor. Comece com três pessoas antes de aumentar o grupo. Para comparar as chamadas, consulte [Como medir as partidas](metricas.md) e [Painel de métricas](metricas.md#como-ler-o-painel).
