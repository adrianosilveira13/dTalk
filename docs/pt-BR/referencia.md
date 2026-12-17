# Registro histórico de referência e testes da versão 1.1

O cliente na versão 1.3.0 usa servidores P2P em uma única janela. Os testes desta página descrevem a implementação anterior, retirada da versão atual. Consulte `docs/pt-BR/validacao.md` para os novos resultados.

Este documento registra os ensaios anteriores ao P2P. Os resultados e as instruções para a versão 1.2.0 ficam em `docs/pt-BR/validacao.md` e no [guia de validação local](http://127.0.0.1:47683/testes).

O desenho de servidores, canais de voz e texto, compartilhamento de janela e acesso de um espectador segue os fluxos públicos descritos pelo Discord em [Go Live e compartilhamento de tela](https://support.discord.com/hc/en-us/articles/360040816151-Go-Live-and-Screen-Share) e [conversas dos canais de voz](https://support.discord.com/hc/en-us/articles/4412085582359-Text-Channels-Text-Chat-In-Voice-Channels).

Para separar os componentes da experiência, foram inspecionados os metadados do instalador x64 obtido pelo [canal oficial do Discord](https://discord.com/download). O pacote 1.0.9274 tinha assinatura Authenticode válida de Discord Inc. Os manifestos identificavam Electron 44.9.3 e módulos distintos para o núcleo e a voz. O instalador não foi executado. O cliente usa código, protocolo e identidade visual próprios. Nenhuma conta do Discord foi acessada.

SHA-256 do instalador analisado

`8cd197b8fdc0620dbf7aa15484bdd68f63536bce7ce6e290e301742de47bcb1e`

## Testes locais de desenvolvimento

Uma janela de teste independente desenhou um padrão animado e uma marca de tempo legível nos pixels. O cliente capturou essa janela com Windows Graphics Capture, codificou em H.264, transmitiu pela conexão cifrada no mesmo computador e decodificou o vídeo. Os tempos foram calculados sobre quadros depois da fase inicial.

| Configuração | Taxa recebida | Tempo mediano até decodificar | Percentil 95 |
| --- | --- | --- | --- |
| Janela animada 1920 × 1080, AMD, saída 1080p60 | 59,97 FPS | 50 ms | 51 ms |
| Mesma janela, AMD, saída 1440p60 | 59,94 FPS | 52 ms | 53 ms |
| Mesma janela, CPU, saída 720p30 | 30,00 FPS | 81 ms | 82 ms |

O gerador em 2560 × 1440 nativos também entregou 59,89 FPS em um teste separado. Em rede virtual, cada um dos três receptores recebeu 600 quadros, 1.000 blocos estéreo de jogo, 1.000 blocos mono de voz e cinco mensagens. A revogação fechou a porta de entrada.

Os números são de um PC Windows 11 com Radeon RX 9070 XT. A medida termina na entrega do quadro decodificado, antes da apresentação no monitor. Jogos reais, microfone físico, captura do monitor inteiro e dois computadores físicos ficaram fora dos testes. O teste de áudio abriu apenas o processo gerador com a saída silenciada. O desempenho do seu jogo e da sua rede pode variar.

## Internet na versão 1.1.0

O modo **Internet** usa identificadores temporários e a [configuração mínima do Iroh](https://docs.rs/iroh/latest/iroh/endpoint/presets/struct.Minimal.html) com os retransmissores públicos predefinidos. O convite contém o identificador, uma referência ao retransmissor, uma chave de acesso e uma soma de verificação. Não contém um endereço IP literal. Os IPs dos participantes podem ser expostos durante a negociação de um caminho direto. Se for necessário encaminhamento por terceiros, [a capacidade do retransmissor pode variar](https://www.iroh.computer/pricing). O modo **IP direto** só utiliza a conexão com o endereço do convite. Os dois modos usam [Opus](https://www.rfc-editor.org/info/rfc6716/) para voz e jogo.

### Ensaios no mesmo PC

O teste de carga no Windows usou quatro participantes sintéticos. Uma fonte enviou a transmissão ao anfitrião, que a encaminhou para dois espectadores. As três conexões QUIC estavam diretas antes do início da carga. As medidas abaixo correspondem ao vídeo H.264 da fonte, sem incluir áudio, cabeçalhos nem retransmissões de rede.

| Vídeo de teste em 1080p60 | Meta | Média medida | Quadros por receptor |
| --- | --- | --- | --- |
| Econômica | 3 Mbps | 3,33 Mbps | 600 de 600 |
| Equilibrada | 8 Mbps | 9,32 Mbps | 600 de 600 |
| Alta | 18 Mbps | 21,38 Mbps | 600 de 600 |

Em cada execução, os três receptores também receberam 1.000 blocos de som do jogo, 1.000 de voz e cinco mensagens. O teste verifica a entrega de quadros válidos. A decodificação na interface foi verificada separadamente em duas janelas, com cerca de 60 FPS.

Em outro ensaio, um anfitrião temporário no WSL recebeu o aplicativo instalado no Windows como convidado. A entrada por FX2 ocorreu em 2,9 segundos, com microfone desligado. Foi confirmada a negociação de rota direta e a execução do decodificador no convidado durante o envio de 180 quadros em 1080p60.

O teste com rotas IP diretas desativadas usou um retransmissor público e verificou autenticação, restrição de canal, mensagem, amostras pequenas de mídia e revogação. Não foi medido o desempenho de vídeo em alta definição por essa rota. Não houve teste entre provedores residenciais diferentes. O upload do anfitrião, o número de espectadores e a disponibilidade de uma rota direta influem no resultado.
