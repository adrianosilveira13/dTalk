# Como medir as partidas

O objetivo é saber se a chamada se mantém, se o vídeo chega com regularidade e quanto upload o repasse poupa para quem transmite. Cada pessoa escolhe se quer participar. O Manga nunca pede uma gravação da conversa nem precisa do conteúdo de uma mensagem para montar o relatório.

## Veja a banda em tempo real

Clique no indicador de FPS do vídeo. **Upload P2P de vídeo** estima a taxa de dados de vídeo protegido que este PC enfileirou para envio no último intervalo de cerca de um segundo. Cada cópia conta, inclusive quando você ajuda outra pessoa. Ficam de fora voz, áudio do jogo, controle e sobrecarga do transporte. O consumo efetivo no roteador pode ser diferente. A taxa também aparece em **Rede e contribuição** durante um repasse.

Em **Rede e contribuição**, **Upload total do PC** considera apenas as cópias de vídeo de outras pessoas, somadas em todos os servidores deste PC no último segundo. Sua própria transmissão pode fazer o indicador de upload P2P passar desse valor. Para conferir um repasse na exportação, use a diferença entre dois valores de `forwarded_bytes` da mesma sessão. A escolha do percentual e a estimativa do PC ficam fora do relatório.

Essas leituras imediatas funcionam mesmo com a coleta desligada. Elas não guardam histórico de rotas individuais. A latência da barra de voz é a maior ida e volta medida entre as pessoas do mesmo canal que chegaram a se conectar com você.

## Colete uma sessão

1. Clique no servidor na barra esquerda e abra **Configurações → Rede e contribuição → Métricas e conexão**. No modo isolado, os controles já aparecem em **Rede e contribuição**. Ative **Salvar métricas deste servidor**. Também é possível ativar a coleta nas **Opções avançadas** ao criar ou entrar.
2. Faça a chamada normalmente. Se perceber um problema, abra **Métricas locais** na mesma seção e clique em **Voz**, **Vídeo** ou **Conexão** em **Marcar falha agora**. O Manga fecha a amostra atual e registra a categoria naquele instante. Espere um segundo entre marcações.
3. Anote o código de seis caracteres que aparece em **Esta sessão**. Para exportar sem interromper a chamada, mantenha essa opção e clique em **Exportar JSON e CSV**. A primeira amostra aparece depois de cerca de dez segundos ou de uma marcação. A exportação inclui as amostras já salvas.
4. Clique com o botão direito no ícone do servidor e escolha **Desconectar servidor** para concluir só aquela sessão. Na bandeja do Windows, **Sair do Manga** conclui todas as sessões abertas. O **X** da janela mantém a coleta ativa. A preferência fica ligada nesse servidor. **Desativar durante a coleta descarta o relatório em andamento.** Os anteriores ficam guardados.
5. Para obter a sessão completa, abra **Início → Métricas locais**. Use as setas para selecionar a última gravação pela data, hora local e código. Clique em **Exportar JSON e CSV**. O seletor começa na sessão mais recente. **Todas deste PC** inclui as sessões retidas de todos os servidores.
6. Clique em **Abrir painel** ou acesse o [painel de métricas](metricas.md#como-ler-o-painel), escolha **Escolher arquivos** e selecione `metricas.json`. Você pode importar os arquivos de outras pessoas que tenham decidido compartilhá-los. Abra `metricas.csv` em uma planilha se preferir analisar linha por linha.

![Janela Métricas locais durante a coleta. A opção Esta sessão exibe o código e os botões Voz, Vídeo e Conexão permitem marcar uma falha.](guide/coleta.png)

O painel valida o formato e mantém a exportação mais longa de cada sessão repetida. Se duas pessoas estiveram na mesma partida, os dados contam como **duas observações de dispositivos**. Não existe um identificador compartilhado do grupo. O painel aceita até 100 arquivos e 256 MiB por operação, com até 1.000 sessões e 300 mil amostras no conjunto.

## Primeiro roteiro com amigos

Faça duas rodadas de pelo menos dez minutos com o mesmo jogo, resolução, taxa, número de pessoas e redes, se possível. Mude uma condição de cada vez. Combine uma ordem entre vocês e anote o cenário à parte, sem colocar nomes nos relatórios.

| Rodada | O que fazer | O que comparar |
| --- | --- | --- |
| Direta | Híbrido, um transmissor e dois ou mais espectadores. Contribuição em **Nunca**. | Upload de vídeo na origem e regularidade do FPS recebido |
| Assistida | Repita com um espectador em **Enquanto assisto**. Confira se ele realmente repassou bytes. | Upload evitado na origem, tráfego do voluntário, trânsito do vídeo e lacunas |
| Continuidade | Um convidado transmite. O proprietário sai e reabre o servidor depois de 15 segundos. | Voz dos dois restantes, mudanças de coordenação, reconexões e marcas manuais |
| Saída do voluntário | Um voluntário que já repassou vídeo sai. O transmissor permanece. | Tempo até a imagem voltar, quedas, novos planos de entrega e upload da origem |
| Comunitária | Em outro servidor, um voluntário sem assistir ajuda dois espectadores. | Tráfego repassado, ausência de imagens decodificadas no voluntário e FPS nos espectadores |

Para medir o impacto de uma mudança, exporte as rodadas e compare a mesma versão e política. Guarde também resultados ruins. Um comparativo com várias redes e jogos serve para levantar hipóteses. Ele sozinho não identifica a causa do problema.

### Compare duas sessões

No painel, adicione os dois arquivos e confira os seis últimos caracteres de cada código. Em **Compare duas sessões**, escolha a referência em **A** e o novo teste em **B**. A última coluna mostra **B − A**. Um resultado de −5 Mbps no upload indica que B exigiu 5 Mbps a menos do transmissor. Uma redução de 3% para 2% nas lacunas de voz equivale a −1 ponto percentual.

O painel considera o tempo de vídeo entre duas amostras consecutivas com o mesmo papel, resolução, FPS alvo e, para o transmissor, os mesmos números de espectadores e ajudantes. Assim a prévia do transmissor não entra na taxa de quadros de quem assiste. A primeira amostra e as transições observadas ficam de fora. Mudanças que começam e terminam entre amostras podem passar despercebidas. Faça cada teste durar pelo menos três intervalos estáveis.

- **Upload de vídeo na origem** usa os bytes de vídeo por segundo com público. **Por espectador** divide os bytes pelo tempo acumulado de cada espectador. Duas pessoas assistindo por 10 segundos representam 20 segundos de audiência.
- **Tempo com repasse planejado** mostra a fração do tempo de transmissão com público em que o plano incluía algum ajudante. Verifique os bytes que o voluntário realmente encaminhou no relatório dele.
- **Quadros decodificados por segundo** usa as amostras do espectador com dados da janela ou registro de quadros decodificados. Um travamento com a janela ativa pode resultar em zero.
- **Maior espera pela primeira imagem** conta do momento em que o cliente identifica uma nova transmissão para assistir até concluir a decodificação da primeira imagem. A espera por um quadro chave e a abertura do decodificador entram nesse tempo. Uma coleta ligada no meio do vídeo não registra um novo início.
- **Maior intervalo entre imagens** mede a maior distância entre duas imagens decodificadas do mesmo vídeo. Uma pausa de 800 ms seguida de uma retomada aparece mesmo que a média fique perto de 60 FPS. O painel não mede quando o monitor apresentou o quadro.
- **Lacunas de voz**, percentis e **rotas diretas** usam a sessão inteira. Se a pessoa estiver em vários canais durante a sessão, os resultados podem incluir mais de uma partida.

## O que fica no computador

A coleta começa desligada. Cada servidor aberto com a coleta ativada produz um registro local protegido pela conta do Windows. O aplicativo grava aproximadamente a cada dez segundos, ao marcar uma falha e ao encerrar normalmente. Retém as 8.640 amostras mais recentes de cada registro. A limpeza mantém até 30 registros com última gravação nos últimos 30 dias. É aplicada na criação, consulta e exportação dos registros.

Os arquivos exportados ficam legíveis em uma pasta nova de **Exportacoes** dentro dos dados locais do Manga. Confira o conteúdo antes de enviar. Eles não incluem nome, IP, chave pública, identificador permanente, nome do canal ou servidor, conversa, imagem, áudio, título de janela ou horário absoluto de início. Ainda revelam o modo de conexão, hábitos de uso, duração e características de desempenho.

**Apagar dados** pede confirmação, interrompe a coleta nos servidores abertos e remove os registros protegidos de todos os servidores neste PC. Um servidor fechado com a coleta habilitada pode começar um novo registro na próxima vez que você o abrir. As cópias exportadas permanecem na pasta escolhida. **Limpar painel** remove as medições exibidas na aba. O painel funciona sem conta e não usa serviços de análise nem o armazenamento do navegador.

## Como ler o painel

- **Em voz com o grupo** soma as durações de amostras com duas ou mais pessoas em voz. É uma estimativa por dispositivo. Minutos de vários participantes podem representar a mesma partida.
- **Maior p95 de latência** é o maior p95 entre os intervalos medidos. Em cada amostra, aproximadamente 95% das leituras ficam até o valor indicado. O resultado não é um percentil calculado sobre todos os pacotes de todas as chamadas.
- **Lacunas de voz** divide os blocos que faltaram pela soma de blocos recebidos e ausentes estimados. A estimativa deixa de comparar um par de pacotes a partir de 500 ms de diferença no envio ou na chegada. Uma pausa perceptível pode aparecer mesmo com 0% de lacunas.
- **Intervalos de voz** mede a espera entre duas decodificações de voz originais de uma mesma pessoa. Se houver mais de um microfone ativo, vale a maior espera individual. Ela pode incluir silêncio na origem, processamento local ou problemas de rede. Uma pausa só entra na leitura quando chega o próximo bloco. Ao silenciar o microfone, ensurdecer, sair do canal ou reconectar, a referência se perde.
- **Mudanças de rota** mostra quantos enlaces já abertos passaram de diretos para relay e vice-versa. Confira se o pico de voz ou vídeo coincide com uma mudança. Um enlace pode mudar durante a negociação inicial ou pouco antes de alguém cair. Não é possível identificar a pessoa a partir da tabela.
- **Entrega de voz** compara por intervalo os blocos reordenados a tempo, os reconstruídos pelo Opus e os que chegaram tarde ou repetidos. Uma falha de rede pode aparecer em mais de uma série. Evite somar os três valores.
- **Upload evitado** estima quantos bytes de vídeo o transmissor teria enviado a mais se atendesse individualmente aos espectadores. A fração divide essa estimativa pela soma dela com os bytes de vídeo enviados na origem. Uma cópia entregue à fila do voluntário não comprova que o último espectador a recebeu.
- **Diretas** pondera o número de links diretos pelo tempo de cada intervalo e divide pelo tempo de todos os links com rota conhecida. Cada participante conectado conta um link. Uma rota direta do transporte pode levar quadros repassados por outro membro.
- **Traços e intervalos vazios** indicam ausência de medida ou denominador. O painel não transforma a falta de resposta em uma latência de zero.

No gráfico **Decodificação**, a espera aparece na amostra em que a primeira imagem ficou pronta. O intervalo aparece na amostra da segunda imagem de cada par. Os dois valores são máximos por amostra. Se a transmissão nunca começou a aparecer ou travou até o fim da sessão, o cliente não tem um quadro final para medir a espera. Marque **Vídeo** no momento do problema e confira também o número de quadros recebidos e decodificados.

Na linha do tempo, selecione o registro e o indicador. Mova o cursor, use as setas do controle deslizante ou clique numa marca de falha. Procure alterações próximas no FPS, tempo de ida e volta, uso de relay e upload. Uma marca de falha é uma observação de uma pessoa. Ela não confirma a causa técnica.

## Dicionário dos arquivos

O JSON contém uma lista de registros. Cada registro contém `build` com os três componentes da versão e `report` com `schema`, `draft`, `run`, `policy` e `samples`. Os valores de `gauges` descrevem o fim de cada amostra. Os de `totals` são acumulados desde a ativação da coleta. O CSV usa uma linha por amostra e contém 55 colunas. Os cinco campos de vídeo opcionais vêm de `gauges.video` no JSON. Sem transmissão ativa, suas células ficam vazias.

| Campo | Unidade e significado |
| --- | --- |
| `build`, `schema`, `draft` | Versão do aplicativo, formato do relatório e versão experimental do protocolo |
| `run` | Valor aleatório novo em cada coleta. O painel usa o valor completo para eliminar exportações repetidas. Os seis caracteres finais servem de referência visual |
| `policy` | Isolado, Híbrido ou Comunitário. Os nomes técnicos são `isolated`, `hybrid` e `community` |
| `elapsed_ms` | Milissegundos desde a ativação da coleta |
| `issue` | Falha marcada pela pessoa. `voice`, `video`, `connection` ou vazio |
| `peers`, `voice` | Outros dispositivos conectados e pessoas no canal de voz atual incluindo você. Fora da voz, o segundo campo vale zero |
| `direct`, `relay` | Links diretos e por retransmissor com rota conhecida |
| `fps_in`, `fps_out` | Taxas recentes de decodificação e envio, em quadros por segundo |
| `video_role` | Papel de vídeo no fim do intervalo. `source` transmite, `viewer` assiste e pode ajudar, `helper` repassa sem assistir |
| `video_height`, `video_target_fps` | Altura alvo em pixels e quadros por segundo configurados. Correspondem a `height` e `target_fps` no JSON |
| `viewers`, `helpers` | Números de espectadores e ajudantes previstos no plano. Só o transmissor informa esses campos |
| `cpu_permille`, `memory_mib` | CPU em milésimos da capacidade total e memória residente do processo Manga em MiB. Divida a CPU por 10 para obter a porcentagem. Com vários servidores abertos, os dois valores representam o aplicativo inteiro. Evite somar registros simultâneos. Os processos do FFmpeg ficam fora |
| `rtt_p50_ms`, `rtt_p95_ms` | Mediana e p95 do tempo de ida e volta aos pares, em ms |
| `voice_interval_max_ms` | Maior intervalo em ms entre blocos de voz originais decodificados na mesma trilha. Exclui o som do jogo e as reconstruções do Opus |
| `jitter_p95_ms` | P95 da variação absoluta entre os intervalos de envio e chegada de voz, em ms |
| `video_transit_p95_ms` | P95 do tempo estimado entre envio e chegada antes da decodificação, em ms. A estimativa usa os relógios dos pares |
| `first_frame_max_ms` | Maior tempo em ms até a primeira imagem decodificada de uma nova transmissão assistida |
| `decode_interval_max_ms` | Maior intervalo em ms entre imagens decodificadas do mesmo vídeo, incluindo pares que atravessam amostras |
| `handover_max_ms` | Maior intervalo nessa amostra entre o último pacote do antigo coordenador e a detecção de sua saída. Não mede silêncio audível |
| `up_bytes`, `down_bytes` | Bytes de aplicação enfileirados para envio e recebidos em links admitidos. Não incluem os cabeçalhos do transporte |
| `forwarded_bytes` | Bytes de vídeo de terceiros enfileirados para repasse por este dispositivo |
| `opens`, `reconnects`, `departures` | Links admitidos, reaberturas com pares já vistos e perdas de links, inclusive saídas normais |
| `handovers` | Saídas detectadas do coordenador local. Uma saída do canal com o link ainda aberto pode alterar a coordenação sem entrar nesse contador |
| `path_to_relay`, `path_to_direct` | Mudanças observadas em conexões QUIC ativas. Amostragem da rota a cada segundo. A primeira observação de cada conexão fica de fora e trocas rápidas podem passar despercebidas |
| `quic_sent`, `quic_lost` | Pacotes enviados e perdas indicadas pelo QUIC nas rotas de internet. Retransmissão pode evitar falha perceptível |
| `voice_in`, `voice_gap`, `game_in` | Blocos de voz decodificados, ausências estimadas de voz e blocos de som do jogo. Cada bloco representa 10 ms |
| `voice_reordered` | Blocos de voz que chegaram fora de ordem, preencheram um espaço na sequência e foram decodificados a tempo. Já entram em `voice_in` |
| `voice_late` | Blocos de voz descartados porque chegaram depois do prazo ou em duplicidade |
| `voice_concealed` | Blocos de voz reconstruídos pelo Opus e enfileirados para reprodução. A lacuna permanece em `voice_gap` |
| `video_encoded`, `video_received`, `video_displayed` | Quadros produzidos, aceitos pela fila da aplicação e decodificados pela janela. A última medida não comprova exibição física no monitor |
| `video_dropped`, `queue_dropped` | Descartes ou lacunas de vídeo e falhas de fila. A fila inclui descartes locais por sobrecarga no envio ou na recepção. As duas contagens podem se sobrepor. Não some para obter perda de rede |
| `rekeys` | Planos de vídeo publicados com chave nova, inclusive o primeiro |
| `video_source_bytes`, `video_avoided_bytes` | Bytes de vídeo enfileirados pela origem e estimativa de cópias poupadas pela ajuda |
| `video_fallbacks`, `video_gaps` | Pedidos aceitos pela origem para trocar um voluntário e intervalos acima de 500 ms entre quadros protegidos recebidos por um espectador |

Os histogramas de latência, variação e trânsito têm resolução de 1 ms e saturam em 2.000 ms. Para calcular Mbps a partir de um contador de bytes, divida a diferença entre duas amostras pelo tempo transcorrido em milissegundos e multiplique por 0,008. Para somar sessões, use apenas o último total de cada uma. O JSON representa medidas indisponíveis por `null`. No CSV, a célula correspondente fica vazia.

Se uma sessão ultrapassar a janela de retenção, o primeiro intervalo restante pode não ter uma referência anterior. O painel usa o total desde a ativação para os contadores e evita apresentar um pico inventado na taxa de tráfego.
