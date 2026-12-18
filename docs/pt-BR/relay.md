# Relay próprio para o grupo

**Opcional.** Para uma chamada comum entre amigos, criem o servidor no Manga em **Híbrido**. Vocês podem usar os relays públicos disponíveis. O modo Isolado funciona em uma rede privada com conectividade entre os PCs e dispensa esse serviço.

Um relay próprio ajuda quando o grupo quer escolher quem opera a retransmissão. O programa recebe conexões autenticadas e encaminha pacotes cifrados. Ele pode observar IPs, identificadores de conexão, horários e volume. Mantenha-o ligado enquanto houver participantes que dependam dele. A lista de servidores, as chaves de administração e o histórico das conversas ficam com os clientes.

Se você já opera um relay, mantenha a pasta de dados original e use apenas o comando `serve`. A troca do nome do cliente não exige gerar outra identidade de rede.

## Teste no mesmo PC com Windows

Extraia `dTalk-Relay-Draft-1-v1.13.0-x64.zip`. Abra o PowerShell na pasta **Room-Relay**. Os exemplos abaixo rodam com uma conta comum. Use uma pasta de dados **nova**, privada, fora de pastas sincronizadas.

```powershell
$Pasta = Join-Path $env:LOCALAPPDATA 'dTalk-Relay-Teste'
.\Windows-x64\room-relay.exe init $Pasta 127.0.0.1 8443
.\Windows-x64\room-relay.exe check $Pasta
.\Windows-x64\room-relay.exe serve $Pasta 127.0.0.1 80 16
```

Espere aparecer **Ready** e mantenha o terminal aberto. Use **Ctrl + C** para parar. Para iniciar de novo, defina `$Pasta` e repita somente o comando `serve`. O endereço `127.0.0.1` serve apenas para testar no próprio PC. Você pode importar a rede e criar um servidor local de teste com **Só relay**. Para conversar entre casas, siga a próxima seção.

## Hospede um relay para amigos de outras redes

Escolha um PC ou uma máquina virtual sob seu controle que aceite conexões externas. É preciso ter um nome DNS estável ou IP acessível pelo grupo. Se sua casa está atrás de CGNAT, uma máquina com IP público costuma ser mais simples. Nesses exemplos, substitua `relay.example.org` pelo nome real, sem protocolo, porta ou barra.

No Linux x86-64, na pasta **Room-Relay**, use um usuário comum dedicado ao serviço.

```sh
chmod u+x ./Linux-x64/room-relay
pasta="$HOME/dtalk-relay"
./Linux-x64/room-relay init "$pasta" relay.example.org 8443
./Linux-x64/room-relay check "$pasta"
./Linux-x64/room-relay serve "$pasta" 0.0.0.0 12 32
```

No Windows x64, abra o PowerShell em **Room-Relay** e use os comandos equivalentes.

```powershell
$Pasta = Join-Path $env:LOCALAPPDATA 'dTalk-Relay'
.\Windows-x64\room-relay.exe init $Pasta relay.example.org 8443
.\Windows-x64\room-relay.exe check $Pasta
.\Windows-x64\room-relay.exe serve $Pasta 0.0.0.0 12 32
```

- **Exposição de rede.** `0.0.0.0` escuta em todas as interfaces IPv4. Prefira o IP local da interface escolhida quando possível. Autorize o tráfego do grupo em TCP 8443 para HTTPS e UDP 7842 para descoberta de endereço. Ajuste o encaminhamento no roteador se necessário. O programa deixa DNS, firewall e roteador como estão.
- **Certificado.** Deixe a conexão TLS chegar ao programa. Um proxy que substitua o certificado impede a validação. Se mudar a porta TCP ao criar a rede, use o mesmo número por dentro e por fora. A porta UDP é fixa.
- **Privacidade.** Guarde `operator.json` em segredo com backup cifrado. Ele contém a chave privada do operador. O arquivo `network.txt` também é secreto. Só quem vai usar a rede precisa receber esse segundo arquivo. Guarde os dois fora do repositório, de relatórios e da pasta de distribuição.
- **Custos.** Os dois números finais limitam a entrada de dados por conexão em Mbps e a quantidade de conexões admitidas. O padrão é 12 e 32. Escolha entre 1 e 1.000 Mbps e entre 1 e 512 conexões. Descoberta UDP, negociações recusadas e sobrecarga do transporte ficam fora desse cálculo. A descoberta UDP pode responder antes da autenticação.
- **Tráfego.** Uma cópia contínua a 8 Mbps equivale a cerca de 3,6 GB por hora em cada sentido do relay. Três cópias podem gerar cerca de 10,8 GB de saída por hora. As rotas diretas poupam esse tráfego. Ajuste o orçamento e os alertas no provedor. Estes limites permitem picos e não garantem um teto mensal de cobrança nem proteção contra ataques.

## Autorize o relay em cada computador

1. O operador envia o conteúdo de `network.txt`, que começa por `P2PN1-`, por um canal privado a cada participante de confiança. Passe o **Network ID** completo por um segundo canal autenticado. Qualquer pessoa com o código pode consumir os recursos do relay.
2. No Manga, abra **Início → Relay próprio → Colar → Conferir rede**. Confira o endereço e compare o identificador inteiro antes de clicar em **Salvar rede**. Se houver divergência, cancele. O Manga protege a cópia local com a conta do Windows. O histórico da área de transferência pode reter outra cópia.
3. O proprietário abre **Criar servidor → Opções avançadas**, escolhe **Híbrido** ou **Comunitário** e usa as setas abaixo da política para escolher o relay salvo. Ative **Só relay** para testar uma chamada que depende dele. Cada convidado pode selecionar essa opção ao entrar.
4. O proprietário gera um convite individual `P2P1-` para cada amigo. Envie o convite em particular. As autorizações da rede e do servidor são separadas. Quem só tem o código da rede ainda precisa do convite.
5. Peçam ao proprietário para conferir **Painel P2P → Conexão → Ver rotas**. Se ele ativou **Só relay**, cada rota do PC dele deve indicar **Relay**. A cada minuto o terminal mostra conexões ativas, aceitações e recusas acumuladas. Os contadores ajudam a detectar problemas sem imprimir mensagens ou endereços dos participantes.

Se o relay ficar indisponível, conexões diretas já estabelecidas podem continuar. Quem depende da retransmissão ou precisa descobrir os demais pode ficar desconectado. O Manga mantém a rede escolhida para o servidor e não recorre automaticamente aos relays públicos.

## Substitua um código comprometido

Pare o relay com **Ctrl + C**. Na mesma pasta do pacote, execute `rotate` com o diretório de dados. Por exemplo, no PowerShell, use `.\Windows-x64\room-relay.exe rotate $Pasta`. No Linux, use `./Linux-x64/room-relay rotate "$pasta"`. Repita `check` e `serve` com os parâmetros originais.

Distribua o novo `network.txt` aos participantes autorizados. Cada pessoa deve importá-lo de novo em **Relay próprio**, clicar em **Atualizar código** e clicar com o botão direito no ícone do grupo e escolher **Desconectar servidor** antes de abri-lo novamente pela barra lateral. O código anterior perde o acesso ao relay reiniciado. Endereço, certificado, identificador de rede e chaves das salas permanecem os mesmos. Bloqueie também no servidor um dispositivo que deva perder o acesso à conversa.

Se a chave privada do operador vazar ou for perdida, crie outra rede e outro servidor. Trocar apenas o código de acesso mantém a mesma chave privada.

Este programa é experimental e destinado a grupos pequenos de confiança. O pacote inclui instruções em inglês em `README.md` e as licenças na pasta `licenses`.
