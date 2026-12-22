# Manga no Linux

O Manga reúne chat, chamadas de voz e compartilhamento de tela. Esta é uma compilação experimental para Linux x86-64, preparada no Bazzite com KDE Plasma e Wayland.

## Abrir o aplicativo

Para avaliar o chat com pessoas simuladas, abra **Experimentar-Manga** na pasta extraída da prévia. A prévia cria um perfil temporário e começa do zero a cada abertura. A versão portátil normal usa o perfil da sua conta. Os pacotes de avaliação são locais. As versões publicadas ficam na [página de lançamentos](https://github.com/adrianosilveira13/dTalk-releases/releases).

Se você recebeu o pacote portátil 2.4.0 e seu arquivo `.sha256`, confira a soma e extraia a pasta inteira.

```sh
sha256sum --check Manga-Linux-2.4.0-x86_64.tar.gz.sha256
tar -xzf Manga-Linux-2.4.0-x86_64.tar.gz
./Manga-Linux-2.4.0-x86_64/Manga
```

**Para instalar no menu de aplicativos**, feche o Manga, abra a pasta extraída no terminal e execute `bash instalar.sh` na sua conta, sem `sudo`. Procure **Manga** no menu. O instalador copia os arquivos para uma pasta da versão em `~/.local/opt` e atualiza o atalho. O perfil e as versões anteriores são preservados.

Você também pode usar o aplicativo portátil. Mantenha `dfn3_ll.nnef.tar` ao lado do executável para o filtro de voz. O Manga usa PipeWire com suporte a PulseAudio, o comando `pactl` e o cofre de senhas do sistema.

Para fechar de vez, segure **Shift** e clique no **X**, ou escolha **Sair do Manga** no ícone da bandeja. Um clique simples no **X** minimiza a janela e mantém a chamada. Em Wayland, você também pode reabrir o Manga pela barra de tarefas.

## Compartilhar arquivos no servidor

Em **Hub de arquivos → Nova publicação**, adicione arquivos ou pastas, escreva o título e a descrição e confira o público antes de publicar. No PV ou no grupo privado, use **+ → Enviar arquivos** ou arraste uma pasta para a conversa. No PV individual, o contato precisa estar online com o Manga 2.4 ou mais recente. Em um grupo com a 2.4, o cartão pode aguardar cada pessoa. Para baixar, é preciso encontrar alguém que tenha as partes do arquivo. Só eles recebem o cartão e podem trocar os arquivos.

Abra a publicação ou o cartão e marque o que quiser baixar. Confira a pasta de destino e o espaço livre. O Manga não limita o tamanho por arquivo. Um pacote aceita até 4.096 arquivos e um índice de até 1 MiB. As partes verificadas podem ser enviadas durante o download. Cada arquivo concluído vira seed automaticamente. Em **Meus envios**, use **Stop · Parar envio** por arquivo ou pacote. O disco mantém sua cópia e o Manga lembra a escolha quando você voltar. Em **+ → Arquivos privados**, você pode gerenciar os envios mesmo depois de apagar seu histórico local.

## Cortar áudio no Soundboard

Entre em uma chamada, abra o **Soundboard** e clique em **Adicionar**. Escolha um MP3, WAV ou OGG de até 128 MiB. Arraste as alças ou digite o início e o fim. A lupa amplia o trecho. Ouça a prévia privada e clique em **Adicionar som**. Só o corte de até um minuto entra na biblioteca. O arquivo original fica intacto. O controle de pausa fica no cartão. Clique com o botão direito para ajustar o volume individual.

## Atualizar o Manga

**Da 2.0.0 ou anterior**, escolha **Sair do Manga** na bandeja. Extraia a versão oficial, execute `bash instalar.sh` na pasta extraída e abra o Manga pelo menu de aplicativos. Use a mesma conta e desbloqueie o cofre original. Quem já usa a 2.0.0 mantém os servidores e os convites. Em grupos que vêm da 1.x, todos precisam da versão 2 e o proprietário gera novos convites `P2P2-`.

**A partir da 2.0.1**, abra **Configurações → Atualizações**. Clique em **Verificar e atualizar** e fique nessa tela. Se houver uma versão nova, o Manga confere o pacote, instala e reinicia. Se mudar de tela ou entrar em uma chamada, o Manga aguarda sua decisão de reiniciar.

Durante uma chamada ou transmissão, clique em **Verificar e baixar**. Para instalar mais tarde, escolha **Atualizar ao sair** e use **Sair do Manga** na bandeja ao terminar a conversa. **Reiniciar e atualizar** encerra a chamada e a transmissão.

Você pode desativar as verificações automáticas na mesma tela. Por padrão, o Manga consulta o GitHub ao abrir e a cada seis horas, quando estiver livre. O GitHub recebe seu IP e o nome do arquivo solicitado. Os dados das salas ficam de fora. A pasta anterior permanece no computador e o perfil fica separado.

Os servidores ficam no topo. À esquerda, alterne entre **Canais** e **Membros**. O chat da sala fica à direita. Para rever as seis etapas iniciais, pressione **F1**. Em **Configurações**, escolha o idioma ou abra **Aparência** para trocar a paleta e reduzir o movimento. O ícone do aplicativo acompanha a paleta.

### Chat

Clique em um nome em **Membros** ou use **Ctrl + K** para abrir mensagens privadas. O botão ao lado da busca cria um grupo de três a dez pessoas. Para enviar no PV individual, espere a pessoa entrar. Em grupos na 2.4, a mensagem aguarda cada participante. Qualquer pessoa do grupo com uma cópia pode entregá-la aos demais quando se conectarem. Clique em Responder para abrir a conversa lateral e no contador para retomá-la. A versão normal guarda até 1.000 mensagens por conversa nos dispositivos dos participantes. Para limpar sua cópia, use os três pontos da conversa e **Apagar histórico local**. O arquivo de recuperação não contém os privados.

Use **Ctrl + F** para buscar na conversa, **Ctrl + Shift + F** para buscar no servidor e **Ctrl + /** para ver os atalhos. **Ctrl + S** permite guardar rascunhos de texto. Em canais, arraste até quatro arquivos de 10 MiB cada ou cole uma imagem. Em um privado, o disco guarda a mídia incorporada à mensagem neste perfil. **Salvar em uma pasta** cria uma cópia externa. As prévias de vídeo usam o FFmpeg do sistema.

Abra **Privacidade** para comparar os oito grupos do código de cada dispositivo por um canal de confiança. Conexões diretas podem revelar seu IP. Com **Somente relay**, o Manga aguarda o retorno do relay se a rota ficar indisponível. Antes de trocar de PC, crie uma cópia criptografada em **Recuperação de acesso**. Guarde a senha separada do arquivo e restaure em um perfil vazio. Consulte `docs/local-privacy.md` na pasta do aplicativo.

## Entrar na primeira conversa

1. Em **Início**, escolha **Criar servidor** ou **Entrar com convite**. Para conversar apenas pela rede local, abra **Opções avançadas** e escolha **Isolado** ao criar o servidor.
2. O cofre de senhas pode pedir desbloqueio para proteger o seu acesso. Se você criou o servidor, use **Convidar** para gerar um código e envie-o em particular. Mantenha o servidor aberto enquanto a outra pessoa entra pela primeira vez.
3. Escolha um canal de texto para conversar. Ao entrar em um canal de voz, o Manga liga o microfone por padrão. Pressione **Ctrl + Shift + M** para silenciar. Use **Início → Áudio** para conferir os dispositivos.
4. Em **Transmitir tela → Janela**, clique no título da janela desejada ou em **Escolher janela**. No KDE, confirme a fonte no seletor do sistema. Só então o Manga pode exibir uma prévia. Escolha o cartão autorizado e clique em **Transmitir**. Você também pode trocar a fonte, adicionar outra opção ou cancelar.

## Imagem do servidor

Se você é o proprietário, clique no nome do servidor no topo e abra **Editar servidor**. Selecione um dos oito ícones ou use **Escolher foto do PC**. Ajuste o recorte, confira a prévia e clique em **Salvar**. Os membros com a 2.0.1 ou posterior recebem a miniatura. Para voltar a um ícone, selecione o símbolo e salve.

## Sons e fundos do servidor

- Na chamada, abra o **Soundboard** pelo ícone de ondas ou pelo atalho lateral ao lado de **Transmitir tela**. Clique no cartão para tocar. Cada clique substitui seu som anterior. O botão à esquerda pausa ou retoma seu último som. Os fones à direita controlam uma prévia privada. Use o botão direito para ajustar o volume ou editar sem tocar.
- Para encontrar sons, use **Ctrl + F**. A nuvem permite baixar o som antes de tocar. Quem possui uma cópia e permite o compartilhamento pode repassá-la mesmo com o autor offline. O escudo permite ao proprietário controlar a reprodução e a edição.
- Em **Armazenamento e dados**, ajuste **Baixar sons ao conectar** e **Compartilhar sons em cache**. **Limpar cache** remove as cópias temporárias e preserva seus envios.
- Clique na imagem ao lado de **Convidar** e escolha **Servidor → Enviar foto**. Só você e o proprietário veem a proposta até a aprovação. Em **Meus envios**, você pode retirar uma proposta pendente. O proprietário define a imagem fixa ou a sequência de **Slides** e usa **Aplicar a todos**.

## Diferenças desta versão

- **Janela** transmite vídeo sem áudio. **Tela → Som do PC** usa os aplicativos da saída padrão e exclui o próprio Manga. Outros aplicativos podem emitir notificações. Confira o que está visível e audível antes de transmitir.
- Em ambientes que restringem a lista de janelas, use o seletor do sistema. A confirmação final do portal determina o que será transmitido. **Vídeo de teste** exibe um padrão sem mostrar a área de trabalho. A transmissão requer FFmpeg com H.264 e GStreamer com o plugin PipeWire.
- **Apertar para falar** funciona com o Manga em foco. Os atalhos globais dependem da autorização do ambiente gráfico.
- A seleção de tela e a visibilidade do cursor são definidas pelo portal do sistema. Para mudar a fonte ou o cursor, abra o seletor novamente.
- O perfil fica em `~/.local/share/Manga` ou em `$XDG_DATA_HOME/Manga`. A pasta contém referências a chaves guardadas pelo cofre do sistema. Copiar só essa pasta para outro computador não transfere os acessos.
- A cópia portátil exige atualização manual. Para ativar as atualizações pelo aplicativo, use o instalador por usuário descrito acima.
