# Manga 2.4.0 para avaliação

## Experimentar o hub de arquivos

Abra **Experimentar-Manga** e aguarde **Demonstração local** no Orbit Club. Nina e Caio são convidados de teste. Os arquivos são gerados neste computador e passam por conexões P2P locais. Ao lado de **Experimentar-Manga**, abra **Amostras → Circuito do Vale**. Os seis arquivos incluem duas etapas com nomes iguais em subpastas diferentes e o áudio **Treino/Volta.wav**, de 11,5 MB. Escolha uma pasta de testes para os downloads. As cópias concluídas continuam nessa pasta quando você fecha a prévia.

1. Em **Hub de arquivos**, procure **Noite na serra**. Marque como favorito e confira as fontes. Abra **Escolher arquivos**, expanda **Trilha** e marque só **01 - Abertura.wav**. Escolha a pasta e confirme. Verifique que só a faixa escolhida aparece no destino.
2. Em **Transferências**, pause, retome ou selecione mais arquivos. Quando o download terminar, entre em **Meus envios**. A cópia verificada já aparece em envio. Use **Stop · Parar envio** em uma faixa e confira que o arquivo continua no disco. Reative quando quiser.
3. Procure **Farol** e verifique a disponibilidade parcial. Compare com **Manga • Ícone.png**, que tem duas fontes completas. No avulso **Sinais da partida.wav**, entre na fila e observe a retomada quando Caio voltar.
4. Em **Nova publicação**, escreva um título e uma descrição. Adicione uma pasta de teste e arquivos avulsos. Você também pode soltá-los no catálogo ou no formulário. Confira os caminhos, desmarque um item, revise e publique. Em **Meus envios**, edite os detalhes e retire o anúncio. Confira se os originais foram mantidos.

## Experimentar arquivos no PV

1. Abra o privado da Nina. No cartão **Horizonte**, escolha apenas **Horizonte.wav**, com mais de 10 MiB. Confira o tamanho e o destino. Depois do download, use **Stop** no arquivo. Volte à conversa e confira o estado no cartão.
2. Na conversa com Nina, abra **+ → Enviar arquivos** ou solte uma pasta de teste. Revise o título e o destinatário e confirme **Enviar no privado**. Abra **+ → Arquivos privados** e confira o novo envio. Volte ao hub do servidor e ao PV de Caio. O pacote deve aparecer apenas no PV de Nina.
3. Crie um grupo com Nina e Caio para testar o mesmo fluxo entre os três. Apagar seu histórico local mantém as transferências. Use **Stop** em **Meus envios** para interromper o compartilhamento de uma cópia.
4. Use **Demonstração local → Reabrir offline** para conferir a seleção e o estado de envio no mesmo perfil. Fechar a prévia pelo **X** descarta esse perfil e os downloads incompletos. No cliente normal, as escolhas persistem ao reabrir.

O Manga não impõe limite de tamanho por arquivo no hub nem no PV. O espaço no disco e o sistema de arquivos determinam o que cabe. Um pacote pode ter até 4.096 arquivos com índice de até 1 MiB. O seed automático funciona enquanto o servidor estiver aberto e o arquivo disponível.

## Experimentar o corte de áudio

1. Abra **Experimentar-Manga** e aguarde **Demonstração local**. A chamada é local, com convidados simulados e microfone de teste.
2. Clique no botão de ondas ao lado de **Transmitir tela**. No **Soundboard**, clique em **Adicionar** e escolha um arquivo de exemplo MP3, WAV ou OGG de até 128 MiB.
3. Para cortar, arraste as alças ou digite os tempos. Num áudio com mais de 75 segundos, experimente começar em **1:12,250** e terminar em **1:14,750**. Isso seleciona 2,5 segundos. Use a lupa para ver os detalhes e clique em reproduzir para ouvir a prévia privada.
4. Clique em **Adicionar som** para salvar o trecho no servidor temporário. Os fones do cartão tocam a prévia, o botão superior esquerdo pausa o som da chamada e o botão direito abre o ajuste de volume.
5. Feche a prévia pelo **X**. Os cortes desta demonstração são descartados. Os arquivos que você escolheu permanecem intactos.

## Experimentar em um servidor descartável

1. Se recebeu um ZIP da prévia, extraia a pasta inteira. Abra **Experimentar-Manga** no Linux ou **Experimentar-Manga.exe** no Windows. Deixe a pasta recursos ao lado do programa.
2. Aguarde alguns segundos enquanto entram Nina e Caio. Quando aparecer **Demonstração local** no topo, você estará como Alex no servidor Orbit Club.
3. Escreva em **#general**. Depois pressione **Ctrl+K** e escolha uma conversa em **Membros**. Os participantes são simulados neste computador. Eles respondem à primeira mensagem em cada conversa e tópico e também votam nas enquetes. O envio silencioso não provoca resposta automática.
4. Para testar o histórico, clique em **Demonstração local → Reabrir offline**. O servidor volta com os convidados desconectados. Se você estava em um privado com mensagens, a prévia tenta voltar a ele. Rascunhos não guardados e anexos pendentes são descartados.
5. Reabra o grupo com Nina e Caio offline. Envie um texto e confira **Entrega pendente**. Reabra offline de novo e confirme uma única cópia. Para testar o repasse real, use três perfis na versão 2.4 no mesmo servidor. Faça Nina se conectar ao autor e aguarde **Entregue a 1 de 2**. Feche o autor. Conecte Caio a Nina e confira o autor, o texto e o horário da mensagem. O teste de entrega entre perfis não depende da demonstração.
6. No privado, abra os três pontos e escolha **Apagar histórico local**. Confira a confirmação antes de apagar. Reabra offline outra vez para verificar que a cópia saiu do dispositivo.
6. Feche pelo X para encerrar a prévia. A próxima abertura pelo lançador começará do zero.

A prévia usa um perfil temporário e o microfone de teste. Ela não atualiza o Manga instalado. Use arquivos de exemplo. O que você salvar em uma pasta externa ou copiar para a área de transferência fica fora da limpeza automática. Se o processo for interrompido à força, a pasta temporária Manga-Test pode permanecer no computador.

## Abrir uma prévia pelo código-fonte

Com as dependências de desenvolvimento do seu sistema instaladas, execute na raiz do projeto. Esse caminho usa o mesmo lançador descartável e dispensa o instalador.

```sh
cargo build --locked --bin moxim
python3 scripts/package_chat_preview.py --run target/debug/moxim
```

Para gerar o ZIP otimizado da prévia no Linux, use `bash scripts/build_linux.sh --chat-preview`. O perfil `chat-preview` inclui os controles de teste usados pelo lançador. A compilação comum de distribuição deixa esses controles de fora.

No Windows, use `target/debug/moxim.exe`. No Mac com Apple Silicon, siga antes a preparação em `docs/macos.md`. Para ver vídeos nessa modalidade, deixe o FFmpeg no PATH.

## O que testar

- **Escrita.** Digite `**confirmado** às 20h ||mapa secreto|| :rocket`. Use Tab para completar o emoji, Shift+Enter para quebrar a linha e Enter para enviar. Selecione palavras e abra **Aa** para formatar. Para criar um link, selecione uma palavra e cole um endereço HTTPS. Ao clicar no link enviado, confira o endereço de destino e use Esc para voltar. A seta para cima com o campo vazio edita sua última mensagem.
- **Sugestões.** Digite `/`, percorra os 24 comandos com as setas, Page Up, Page Down ou a roda do mouse e confirme com Tab. Teste `/details`, `/drafts` e `/reminders`. Digite `@` em um privado para conferir quem aparece e `:` para procurar um emoji no meio da frase.
- **Menus no chat.** Abra os emojis e o botão **+** com o chat na lateral da chamada. Confira a posição acima do campo, a rolagem, a troca de menu e o fechamento com Esc e clique fora. Passe o ponteiro sobre o avatar, ouça uma mensagem de voz e reaja com 👀.
- **Respostas.** Passe o mouse sobre a mensagem ou abra o menu com o botão direito. Deixe um rascunho no chat, clique em **Responder** e escreva no painel lateral. Volte ao rascunho e reabra o fio pelo contador. Teste alternar entre as duas conversas, ativar ou desativar a menção, reagir, salvar, fixar, encaminhar para até cinco destinos, citar e iniciar um tópico. O ícone de conversas no cabeçalho lista os tópicos. Copie o link de uma mensagem de canal, abra outro canal e cole em **Ctrl+Shift+K** para voltar ao trecho.
- **Privado e grupos.** Em Membros, use o botão de novo grupo ao lado da busca. Selecione Nina e Caio. Envie uma mensagem. Clique no avatar do grupo para rever os participantes ou dar um nome local ao grupo. Use **Ocultar conversa** nos três pontos e o ícone de olho em **Ctrl+K** para reabrir.
- **Avisos do proprietário.** Comece com `@ever`, complete com Tab e teste voltar antes de confirmar. Experimente `@here` para alcançar quem está disponível. A menção coletiva só vale em canais.
- **Som e enquetes.** Comece com `@silent ` ou clique com o botão direito em Enviar para alternar o envio sem som. Os três pontos no canal permitem ligar os avisos de novas mensagens. Crie uma enquete com até dez respostas. Clique no total para ver ou retirar seus votos e abra o menu da mensagem para encerrar a votação.
- **Anexos de canal.** Em um canal, arraste até quatro arquivos de teste de até 10 MiB cada. Reordene as miniaturas arrastando ou usando as setas. Use a lupa para conferir uma imagem e o lápis para renomear o anexo. A legenda vai na primeira mensagem. Cole uma captura de tela, marque-a como spoiler e envie. Escreva uma legenda com dois spoilers, como `||Azul|| ou ||Verde||`. Clique em um deles e confira se o outro e o arquivo continuam ocultos. Revele a imagem e clique para ampliar. Na galeria, tente a roda do mouse, arrastar, as setas e o duplo clique.
- **Mídia.** Clique no microfone para gravar um tom de teste e ouça antes de enviar. Abra Ctrl+E, escolha um tom de pele pela mão e use Shift para inserir vários emojis. Digite `:polvo` e pressione Tab. Experimente Ctrl+G para a coleção de GIFs e Ctrl+Shift+G para figurinhas. A coleção aceita imagens suas.
- **Busca.** Ctrl+F pesquisa a conversa atual. Experimente `tem:imagem`, `de:eu` ou `tem:enquete -tem:link` e os filtros visuais. Ctrl+Shift+F pesquisa o servidor. A inclusão de privados exige uma escolha explícita. Ctrl+Shift+I abre as não lidas.
- **Lembretes.** No menu de uma mensagem escolha **Lembrar mais tarde**. Clique no relógio da mensagem para mudar o prazo. Ctrl+Shift+R mostra os prazos deste servidor. Se você abriu a lista de um canal, ative **Incluir privadas** para ver os demais. Teste adiar por uma hora e concluir. A mensagem continua em **Mensagens salvas** enquanto estiver no histórico.
- **Detalhes.** Clique no nome no alto do PV. Feche o painel e pressione Ctrl+Shift+L. Em Pessoas, abra um privado pelo balão. Em Arquivos, procure a imagem que recebeu e use a seta para voltar à mensagem. Em Links, confira se o endereço oculto por spoiler fica fora da lista. Reduza a janela e repita o teste.
- **Navegação.** Use as setas do topo ou Alt+← e Alt+→ para voltar e avançar entre canais, tópicos e privados deste servidor. Os botões laterais do mouse também funcionam se estiverem livres do atalho de falar. A busca do servidor aparece na barra superior quando há espaço.
- **Teclado.** F6 coloca o foco nas mensagens. Se F6 já estiver em uso para falar, use F8. Navegue com as setas. Use R para responder, Q para citar, S para salvar e Esc para voltar. Ctrl+/ mostra os atalhos.
- **Preferências.** Abra os três pontos e **Ajustes do chat**. Teste o modo compacto, tamanho da fonte, espaçamento, envio por Ctrl+Enter e a opção de ocultar quando você digita. Ctrl+S abre os rascunhos da conversa.
- **Avisos discretos.** Em **Ajustes do chat**, ative **Avisos discretos no computador**. Um ponto no ícone indica que há mensagens para ler. Use Shift+Esc para marcar o servidor como lido. A prévia deixa os avisos de sistema desligados mesmo quando você testa o ponto.

## O que muda no aplicativo normal

A prévia descarta o perfil ao fechar. Na compilação normal, o histórico de cada privado ou grupo fica nos dispositivos dos participantes, com até 1.000 mensagens por conversa e por servidor. Para apagar a própria cópia, abra os três pontos da conversa e **Apagar histórico local**. Em **Privacidade**, também é possível limpar os privados desse servidor. Apagar a cópia local preserva a dos outros participantes.

Guardar uma mídia incorporada à mensagem privada no histórico exige uma ação separada. O botão de salvar em pasta cria uma cópia externa. Os rascunhos de texto só persistem entre sessões se você ativar essa opção em Ctrl+S. Um anexo pendente ou uma gravação não enviada fica apenas na sessão atual.

No PV individual, o contato precisa estar online. Em um grupo na 2.4, a mensagem pode esperar no dispositivo do autor e seguir por qualquer participante que recebeu a cópia. O grupo tem de três a dez pessoas e composição fixa. O histórico já disponível continua consultável quando alguém sai. Para receber uma mídia incorporada à mensagem pela primeira vez, o autor precisa estar online com a mídia disponível. Para baixar arquivos pelo cartão do PV, as partes podem vir de qualquer participante da conversa. As prévias de áudio e vídeo cobrem até um minuto. Vídeo usa FFmpeg, incluído nos pacotes para Windows e Mac e fornecido pelo sistema no Linux.

A demonstração local tem um lançador próprio para avaliação. Nenhum instalador ou canal de atualização é necessário para abrir a prévia.
