# Privacidade da rede no Manga 2

O Manga protege cada ligação entre dois dispositivos com [Noise XX](https://noiseprotocol.org/noise.html). A rede local usa TCP. Na internet a mesma proteção funciona dentro do QUIC autenticado do Iroh, inclusive quando um relay transporta os pacotes. O Manga verifica a identidade dos dois dispositivos e a autorização de cada operação. Uma conexão incompatível para antes do envio do convite, da conversa ou da mídia.

**Limite importante** para quem compartilha conteúdo. Os participantes autorizados a ouvir, ver ou baixar um arquivo podem copiá-lo. O servidor é um grupo de dispositivos, sem um serviço central capaz de apagar todas as cópias. Uma sessão isolada da rede pode continuar usando as últimas permissões confirmadas até receber a atualização assinada. A implementação desta versão ainda aguarda revisão de segurança independente.

## Quem pode ler cada conteúdo

| Conteúdo | Destinatários e encaminhamento |
| --- | --- |
| Mensagem direta | Os dois dispositivos da conversa. Cada um guarda seu próprio histórico privado, separado dos canais. |
| Grupo privado | Dispositivos do grupo fixo, entre três e dez participantes. Cada participante vê quem compõe o grupo. Na 2.4, quem receber uma cópia pode repassar a mensagem e as confirmações de entrega dentro do grupo. Cada destinatário confere a autoria com uma etiqueta própria. O proprietário só recebe o conteúdo se fizer parte do grupo. |
| Anexo no chat | O nome, o tamanho, o resumo de integridade e a identificação do arquivo acompanham a mensagem. Clientes compatíveis podem pedir os bytes ao autor. O autor precisa estar online e ainda ter o arquivo disponível. O destinatário pode salvar uma cópia ou encaminhá-la. |
| Texto, edição, reação e exclusão de canal | Membros autorizados para o canal. Uma cópia pode vir de outro membro com acesso. Cada registro mantém a assinatura, a prova de acesso e a identificação do servidor, canal e geração. Um membro novo pode receber o histórico ainda disponível desse canal. |
| Microfone e áudio do programa | O microfone vai aos participantes habilitados da mesma chamada. O áudio do programa vai a quem selecionou aquela transmissão. Cada destinatário recebe os dados em sua sessão protegida. |
| Transmissão de tela | O emissor cifra e assina o quadro antes de enviá-lo. Cada espectador autorizado recebe a chave da transmissão pela sua sessão privada com o emissor. Um voluntário que só encaminha recebe o quadro cifrado sem essa chave. Um voluntário que assiste também é um destinatário autorizado. |
| Hub de arquivos | Os membros autorizados recebem título, descrição, categoria, tags, caminhos relativos, tamanhos, autor, horário e resumos dos arquivos anunciados. Os participantes conectados podem ver quem oferece a cópia ou partes dela. Os caminhos locais absolutos permanecem no dispositivo. |
| Arquivos no PV e no grupo privado | Apenas os participantes daquela conversa recebem o cartão, a lista de arquivos e as informações de disponibilidade. Os downloads oferecem partes verificadas e viram seed automaticamente dentro da conversa. Use **Stop** em **Meus envios** para interromper o envio. Apagar o histórico local mantém as transferências. |
| Soundboard | O autor e os demais membros autorizados podem manter cópias. Um detentor pode servir a gravação com o autor offline. São verificados o servidor, as três permissões, a assinatura original, a revisão, o tamanho e o hash. A prova de autoria offline não cria um contato de rede. O clique de reprodução fica na chamada do participante que o acionou. |
| Foto do perfil | Uma miniatura pode ser entregue pelo autor ou por outro detentor autorizado, conforme as preferências de compartilhamento. São conferidos a identidade do autor, as permissões, a versão assinada e o hash. |
| Fundo enviado para aprovação | A proposta trafega entre quem a enviou e o proprietário. Após aprovação, a foto entra na galeria comum assinada pelo proprietário. Os membros autorizados do servidor podem compartilhar cópias aprovadas. A retirada de uma proposta ou de uma foto segue a revisão do catálogo. |
| Relay de transporte | Pode observar endereços, identificadores de transporte, horários, tamanhos e volume. Não recebe as chaves Noise dos pares nem as chaves de exibição. |

O histórico público e os arquivos replicados usam cópias nos dispositivos dos destinatários autorizados. Ao repassar uma cópia, um desses destinatários lê o conteúdo e o protege novamente na sessão com o próximo membro. O destinatário final valida a assinatura de origem e, para arquivos, os hashes. Esse fluxo é diferente do encaminhamento de tela por um auxiliar sem permissão de visualização. O Manga não implementa MLS ou SFrame. Os limites de gravação local, retenção, cópia de segurança e acesso físico continuam a depender do aplicativo e do sistema operacional.

## Entrega em grupos privados

O remetente cria uma etiqueta para cada outro membro. Cada dispositivo confere a sua e confirma que recebeu a cópia. Um terceiro integrante pode transportar a mensagem e o recibo. Ele não tem a chave que liga os outros dois dispositivos. Como cada ponta consegue gerar a mesma etiqueta do par, a etiqueta sozinha não serve de prova pública de autoria. O destinatário ainda pode mostrar a conversa, gravar a tela ou guardar uma cópia.

Quem repassa a mensagem não consegue conferir as etiquetas destinadas aos demais. Um remetente pode dificultar a entrega ou enviar versões diferentes. Cada aparelho aceita uma versão por vez. Não existe uma prova global de que todos viram o mesmo texto. O autor de uma mídia de sessão precisa estar conectado para enviá-la. Os pacotes privados podem ter várias fontes no grupo. Seus cabeçalhos `hub-package` e `hub-file` continuam assinados e podem associar o autor ao título, ao resumo dos arquivos, ao horário e aos destinatários.

O [protocolo de entrega](protocol/chat.md#optional-group-delivery) usa a chave persistente do dispositivo também para o acordo de chaves entre pares. As chaves de autenticação não têm sigilo futuro. A [biblioteca ed25519-dalek](https://docs.rs/ed25519-dalek/latest/ed25519_dalek/struct.SigningKey.html#method.to_scalar_bytes) em geral desaconselha o uso duplo. O uso da chave para as duas funções na versão 2.4.0 ainda aguarda revisão independente. A avaliação dos cabeçalhos de pacotes privados é separada.

## Identidade e troca de chaves

- Cada dispositivo cria uma identidade Ed25519 para **um servidor**. A chave pública do proprietário identifica esse servidor. Convites são segredos de entrada. Códigos de reconexão contêm uma autorização assinada e uma rota. Compartilhe ambos apenas por canais confiáveis.
- O perfil do [protocolo](protocol/transports.md) usa `Noise_XX_25519_ChaChaPoly_BLAKE2s` com [Snow](https://docs.rs/snow/0.10.3/snow/) e a identidade Ed25519 do Iroh. Em cada nova conexão os dois lados geram chaves X25519 novas para os papéis estático e efêmero do Noise. Como no [perfil Noise do libp2p](https://github.com/libp2p/specs/blob/master/noise/README.md), cada identidade assina a chave pública do papel estático. O Manga define a sua própria codificação, com o servidor e o transporte vinculados à negociação.
- Quem inicia verifica a chave pública esperada antes de responder com sua identidade. No QUIC cada prova também precisa bater com a identidade remota do Iroh. O convite só é enviado após essa validação. As duas direções usam cifras separadas. Controle, voz e vídeo no QUIC usam intervalos separados de contadores. O receptor só avança a janela de 128 datagramas depois de autenticar a voz, seguindo [Noise 11.4](https://noiseprotocol.org/noise.html#out-of-order-transport-messages).
- Para confirmar a pessoa, compare **os oito grupos completos** do código de verificação por outro meio confiável. O código depende do servidor e das duas chaves, conforme [a especificação](protocol/encoding.md#identifiers-and-authority). O nome, a foto e o número curto podem coincidir. Um perfil de mesmo nome não dispara um aviso de chave alterada.
- Ao reconectar um contato selecionado, um cartão válido para outra chave deixa o dispositivo apresentado em pausa. Uma reconexão genérica não suspende essa decisão. Compare o código e confirme apenas se reconhecer a outra ponta. Uma falha na negociação gera aviso para o contato conhecido, sem transferir confiança para uma nova chave.
- Um **bloqueio local** fecha o vínculo e impede uso e rediscagem daquela identidade neste dispositivo, inclusive após reabrir o servidor. Também oculta mensagens, miniaturas e sons desse autor e interrompe o repasse por este dispositivo. A decisão não retira o acesso dos outros membros. A galeria aprovada pertence ao servidor e pode permanecer disponível. Se o disco falhar, a restrição vale na sessão e aparece um aviso sobre a gravação. Desbloquear ou aceitar uma mudança exige gravação bem-sucedida.
- A **remoção pelo proprietário** exige uma atualização assinada e gravada antes de circular. Invalida os convites abertos, retira a chave da distribuição, cancela os envios ainda enfileirados para ela e elimina o acesso ao histórico e aos recursos revogados nos clientes atualizados. Um último aviso assinado pode comunicar a remoção sem descrições de canais. Dados já entregues ou em trânsito não podem ser recuperados.
- As sessões dos pares restantes têm chaves próprias que o dispositivo removido nunca recebeu. Quando muda a distribuição da tela, o emissor cria outra chave de conteúdo. Durante até 250 ms os receptores podem terminar quadros anteriores já em trânsito, com restrições de origem e de destinatários. Consulte [a proteção de mídia](protocol/media.md).
- Uma nova admissão após remoção exige chave nova e convite novo. Uma cópia antiga não autoriza o retorno perante um participante atualizado. A restauração legítima de uma cópia da identidade mantém a mesma chave privada. Guarde essa cópia como segredo. Se a chave do proprietário for comprometida, use outra identidade de servidor e distribua convites por um canal confiável.

## Rotas e exposição de IP

| Escolha | Comportamento |
| --- | --- |
| Rede local isolada | TCP em um adaptador IPv4 privado selecionado ou em loopback. Os pares conhecem o endereço local. Não inicia um endpoint público. |
| Internet com conexão direta habilitada | O Iroh pode sondar e selecionar uma rota direta, o que pode revelar o endereço IP aos participantes mesmo durante uma tentativa. Também pode usar um relay e mudar de caminho quando a rede muda. |
| Somente relay | O dispositivo elimina os transportes IP diretos antes de abrir o endpoint com [`clear_ip_transports`](https://docs.rs/iroh/1.7.0/iroh/endpoint/struct.Builder.html#method.clear_ip_transports). Verifica soquetes, endereços anunciados e caminhos. Sem relay disponível, a comunicação fica suspensa até que exista uma rota permitida. |

A preferência vale para os vínculos deste dispositivo naquele servidor. Outros membros continuam escolhendo as próprias rotas. Um relay recebe a conexão de rede e conhece o IP de origem. A preferência não apaga endereços vistos anteriormente e não garante anonimato. O programa não impede que outra aplicação use a rede. O operador de um relay privado também controla a disponibilidade e o limite de conexões. Para anunciar um relay IPv6, configure um nome DNS com registro AAAA. O cliente Iroh Relay 1.7 não aceita um literal IPv6 com colchetes como nome TLS. Veja [a configuração do operador](../mesh/relay/README.md).

No código, `View.links` mostra a rota observada por vínculo. Um caminho pendente ainda não está determinado. `View.security.relay` mostra se o modo privado é exigido e se está conectado, iniciando ou indisponível. Para trocar a opção, confirme a escolha, encerre a sessão antiga, aguarde `is_stopped()`, restaure com o mesmo `RelaySet` e grave `Device::set_relay_only` com acesso exclusivo ao cofre antes de abrir a próxima conexão. Se a gravação falhar, a opção antiga permanece. A configuração comum não pode remover uma restrição existente. A opção é incompatível com servidores de rede local.

## Compatibilidade

Todos os participantes precisam do protocolo 2. Use convites `P2P2-` e cartões `P2PR2-`. Um código da versão anterior precisa ser emitido de novo. A troca manual do prefixo falha na verificação de assinatura. O código de uma rede de relay particular continua sendo `P2PN1-` e deve ser entregue separadamente. Uma falha em uma rede privada não autoriza o uso dos relays públicos.

Ao abrir um servidor salvo na versão 1, o cliente pode manter a identidade, os acessos, o histórico autorizado e os contatos assinados. Um endereço antigo salvo serve como pista de discagem. A conexão exige novas provas. Os convites antigos são invalidados. O novo estado local usa o formato 2, com decisões de confiança. O cliente anterior não pode reabrir esse formato. O protocolo de migração e os domínios de assinatura estão em [conformidade](protocol/conformance.md#moving-from-draft-1).

## Como verificar

Execute os testes locais a partir da raiz. Os perfis, chaves, gravações e imagens de teste são descartáveis.

```sh
cargo test --locked -p peer-rooms --all-targets --features custom-relays
cargo test --locked --manifest-path mesh/relay/Cargo.toml --test route_privacy
cargo test --locked -p peer-rooms --release --lib protected_voice_and_screen_processing_time -- --ignored --nocapture
```

O ensaio de relay privado usa loopback IPv4 e, quando disponível, IPv6. Interrompe e reabre o serviço, testa nova discagem durante a falha e reabre uma identidade bloqueada após trocar a preferência. Os [exemplos em Python](../examples/python/README.md) verificam a interoperabilidade de admissão, histórico, descoberta, voz, tela e reconexão com as implementações Rust de Linux e Windows. Nesta rodada o Windows foi executado no Wine com tela e áudio virtuais.

Para reproduzir o experimento de rede, siga o [laboratório isolado de CGNAT](../tests/network-lab/README.md). Use `--mode all` para os cinco cenários de ligação e `--mode relay-only` para o ensaio com rota direta disponível e falha de relay. O laboratório mede o tráfego entre redes simuladas com contadores do firewall. Um simulador não cobre todas as combinações de provedores, roteadores e firewalls reais.

### Medições locais desta versão

- Na compilação otimizada em Linux, uma troca XX em memória entre dois lados levou aproximadamente 1,22 ms. Cifrar e abrir 1.000 blocos de voz de 256 bytes apresentou mediana de 2,05 µs e percentil 95 de 2,12 µs por bloco. Para 100 quadros de 96 KiB, a mediana foi 243 µs e o percentil 95 foi 247 µs por quadro. O ensaio mede a camada Noise, sem a rede, os codecs ou a captura.
- No laboratório com três redes, NAT doméstico e NAT de operadora, a amostra de oito segundos em modo somente relay entregou 800 blocos de voz e 480 quadros de vídeo sintético 1080p60. Os contadores registraram zero bytes entre residências e zero de descoberta por UDP desde a primeira abertura até depois da falha do relay. Os participantes permaneceram desconectados durante a indisponibilidade.
- Na troca permitida de conexão direta para relay e de volta para direta, a maior pausa de voz observada nessa rodada foi de 971 ms. A troca de rota pode interromper temporariamente a mídia. Esses valores descrevem o ensaio local e não constituem previsão de latência em outra máquina ou rede.

O código desta versão e sua integração ainda não tiveram auditoria independente. Os testes funcionais, de interoperabilidade e de simulação não substituem essa revisão.
