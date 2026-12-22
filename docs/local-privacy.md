# Privacidade local e recuperação no Manga 2.3

O Manga usa a conta do sistema para abrir os dados deste computador. Para trocar de PC, prepare uma cópia de recuperação enquanto você ainda consegue abrir os servidores. Sem a chave do sistema e sem uma cópia válida com senha, não há uma conta central para recuperar a identidade ou o histórico.

## Ao atualizar da versão 1.20.0

1. Feche o Manga e mantenha a pasta de dados na conta original do sistema. Se quiser preservar a opção de voltar à versão antiga, guarde uma cópia protegida da pasta completa e da pasta externa de servidores, quando houver. Essa cópia ainda depende do cofre original e pode incluir as preferências antigas em texto legível.
2. Abra a versão 2.0.2 na mesma conta. No Linux, desbloqueie o cofre da sessão. O Manga conserva a referência `.cofre` e a chave correspondente. No Windows, usa a proteção da mesma conta. As preferências de `perfil.json` passam para `perfil.mgp` com verificação antes de apagar o original.
3. Confira seus servidores, histórico e arquivos. Crie a cópia de recuperação com senha descrita abaixo. Uma versão antiga pode deixar de ler dados gravados pela versão 2.0.2. Evite alternar as duas versões na mesma pasta.

A foto do servidor é escolhida pelo proprietário. Depois de salvar, o Manga compartilha com os membros uma miniatura de 48 × 48 pixels e a assinatura vinculada à revisão do servidor. O caminho, a foto original e os metadados ficam fora desse envio. Os membros podem repassar a miniatura enquanto o proprietário estiver offline. Escolher e salvar um símbolo substitui a foto na próxima sincronização. Cópias de recuperação anteriores ainda podem conter a miniatura.

Se o cofre falhar, feche o Manga e confira se entrou com a conta correta. Preserve a referência, a chave e a pasta de dados. Se a chave se perdeu, use a cópia com senha em um perfil separado. Quem não tem uma cópia pode solicitar um novo convite, que cria outra identidade e não recupera os dados locais antigos.

## Hub de arquivos

O Manga guarda no perfil um registro protegido por servidor com os caminhos, o progresso, os favoritos e a escolha de envio de cada arquivo. Os índices de verificação também ficam no perfil. A recuperação de acesso exclui esses dados. Os originais, as cópias salvas para enviar uma colagem grande e os downloads concluídos ficam nas pastas escolhidas, como arquivos comuns do sistema.

No Manga 2.4, outros participantes autorizados podem receber partes verificadas durante o download. **Cada novo arquivo conferido vira seed automaticamente.** Em **Meus envios**, use **Stop · Parar envio** por arquivo ou pacote. O Manga guarda sua escolha ao reabrir o servidor. **Pausar** conserva o download incompleto. Ao confirmar o cancelamento, o Manga tenta excluir o temporário `.manga-….part` na pasta escolhida. Antes de esquecer o servidor, conecte os discos usados para downloads.

Os arquivos de um PV ou grupo privado ficam restritos aos participantes da conversa. **Apagar histórico local** mantém as transferências. Para conferi-las, abra **+ → Arquivos privados** na mesma conversa. Quem publicou pode retirar o anúncio ou excluir a mensagem de envio para todos. Quando a retirada chega aos participantes, os downloads incompletos são cancelados. As cópias já concluídas permanecem nos dispositivos. Confira a origem antes de abrir um arquivo.

## Conversas privadas desde a 2.2.0

O Manga mantém até mil mensagens por conversa nos dispositivos dos participantes. A identidade do servidor, a identidade local e as identidades completas dos participantes separam as conversas. Um apelido igual em outro servidor não dá acesso ao histórico. O proprietário que não participa de um privado não recebe o conteúdo. Para mídia incorporada à mensagem, o autor precisa estar online com o arquivo. Pacotes do hub ou da conversa podem vir de outro participante que esteja oferecendo os dados.

- A pasta `Conversas` guarda registros protegidos `.mgc` para mensagens privadas, nomes locais de grupo, lembretes e marcações. Nos canais, a conversa continua no histórico assinado. O registro local guarda preferências e marcações. Quem ativa **Guardar rascunhos desta conversa** também guarda texto e referências de resposta. Essa opção começa desligada.
- Nos grupos na 2.4, cada participante guarda uma fila protegida `-q-` na pasta `Conversas`. Ela contém a versão atual de cada mensagem, o grupo de destino e confirmações por dispositivo. Cada destinatário confere a autoria com uma etiqueta que as duas pontas do par conseguem gerar. A etiqueta não comprova a autoria perante terceiros. O recebimento indica que um dispositivo aceitou a cópia. A fila pode sobreviver a uma reinicialização e serve de fonte só para o grupo. Uma confirmação pode demorar a chegar ao autor. O histórico de exibição, os rascunhos e os anexos guardados ficam separados.
- Ao aceitar um recibo, o aplicativo remove da mensagem a etiqueta destinada àquele membro. O recebimento por todos elimina as etiquetas da mensagem. As dos recibos permanecem para sincronizar contagens em outros dispositivos. A conta local protege a integridade do registro ao reabrir. As chaves derivadas ficam apenas em memória e não entram em arquivos, diagnósticos ou cópias de recuperação.
- Um participante pode conservar ou divulgar o que recebeu. Os cabeçalhos dos pacotes privados continuam assinados. A [descrição de privacidade da rede](network-privacy.md#entrega-em-grupos-privados) explica os limites da autenticação por destinatário e a revisão de segurança pendente.
- Os prazos dos lembretes ficam no dispositivo. O Manga verifica os prazos enquanto o servidor está aberto, inclusive ao voltar. Ctrl+Shift+R permite concluir ou adiar. Remover uma mensagem das salvas cancela o lembrete. As marcações dependem de a mensagem ainda estar no histórico.
- Um clique no disco de um anexo privado mantém o arquivo em um registro `.mga`. O limite é de 128 arquivos ou 128 MiB por servidor e identidade local. O Manga confere o vínculo com a conversa e a mensagem ao abrir. **Salvar em uma pasta** cria um arquivo comum fora do perfil, sob seu controle.
- A coleção pessoal de imagens, GIFs e figurinhas usa registros `.mgs`. Escolha o que adicionar. O catálogo fica neste dispositivo. Enviar um item cria uma mensagem com um anexo. Apagar a conversa mantém a coleção.
- **Apagar só para mim** remove uma mensagem do seu histórico. Nos três pontos da conversa, **Apagar histórico local** remove a cópia da conversa, as marcações, os rascunhos e os anexos guardados nela. Para remover todos os privados do servidor, use **Privacidade → Histórico e arquivos → Apagar conversas privadas**. Os outros participantes, as cópias externas e as importações para a coleção pessoal continuam independentes.
- Nos grupos na 2.4, **Excluir mensagem** propaga a exclusão autenticada pelo autor quando as cópias se encontram. O PV individual e mensagens de versões anteriores dependem da sessão ao vivo. Apagar a cópia local interrompe o repasse da mensagem neste dispositivo. Para interromper também os envios dos arquivos verificados, use **Stop** em **Meus envios**. Uma pessoa pode ter salvo, encaminhado ou fotografado o que recebeu. Um spoiler é apenas uma forma de ocultar o conteúdo na tela.

Os avisos discretos do computador começam desligados. Se você os ativar, um ponto no ícone indica mensagens não lidas. Em segundo plano, o Manga pode solicitar a atenção do sistema. No Linux e no Windows, o aviso contém apenas o nome do aplicativo e uma frase genérica. O sistema pode guardar o aviso e a hora ou mostrá-los na tela bloqueada, conforme suas preferências. O botão abre a janela. O Manga não informa ao serviço de notificações qual conversa recebeu a mensagem. `@silent` mantém a mensagem nas não lidas sem disparar um aviso.

A cópia de recuperação de acesso e os diagnósticos não incluem o conteúdo da pasta `Conversas`. Quem tem acesso à sua sessão desbloqueada pode ler as mensagens no aplicativo. Para avaliar com dados fictícios, use a prévia temporária e feche pelo X. Uma interrupção à força pode deixar a pasta temporária no disco.

## Como trocar de computador

1. Aguarde o fim dos envios. Feche as conexões para incluir as últimas alterações já gravadas.
2. Em **Configurações → Privacidade → Recuperação de acesso**, escolha **Criar cópia criptografada**. O mesmo recurso fica em **Histórico e arquivos** dentro de **Privacidade**. Use uma senha longa e exclusiva e confirme a digitação. O limite é de 12 a 1.024 bytes em UTF-8. Espaços nas pontas não contam para o mínimo, mas fazem parte da senha.
3. Confirme que guardou a senha. Clique em **Escolher pasta e criar cópia**, selecione a pasta e aguarde o aviso **Cópia criada**. Guarde o arquivo `Manga-recuperacao-….manga.age` e a senha em lugares separados. Quem obtiver ambos poderá usar sua identidade, inclusive as permissões de proprietário.
4. No computador de destino, use um perfil sem servidores abertos ou salvos. Pode haver um nome e uma foto de perfil local. Se usava um relay próprio, importe primeiro o código da rede original. A credencial fica fora da cópia.
5. Em **Recuperação de acesso**, escolha **Restaurar neste computador**, digite a senha exata e confirme que usará a identidade em um PC por vez. Clique em **Escolher arquivo e restaurar** e selecione a cópia. Aguarde **Acessos restaurados**. Uma senha incorreta ou uma cópia incompleta mantém o destino sem novos acessos.
6. Abra os servidores recuperados e confira o histórico antes de retirar o computador antigo de uso. Em uma rede local isolada, selecione novamente a interface de rede.

Cada servidor recupera a mesma identidade. Use-a em um computador por vez. Para manter dois aparelhos independentes, entre no segundo com um convite novo. Se houver risco de acesso por terceiros, peça ao proprietário que revogue a chave anterior. Uma revogação vale para todas as cópias daquela chave. Ao reconectar, o servidor verifica as permissões novamente. Uma cópia anterior à revogação pode conter dados já recebidos, mas não desfaz a revogação.

## O que a cópia contém

| Incluído por servidor | Permanece no computador |
| --- | --- |
| Identidade, prova de acesso, permissões, contatos, histórico persistido dos canais e preferências de confiança | Chave de proteção do sistema, perfil global, foto global e conteúdo da pasta `Conversas` |
| Preferências de mídia, foto escolhida especificamente para o servidor e gravações originais do Soundboard | Código de acesso do relay próprio, relatórios, arquivos exportados e atalho do último servidor |
| Fundos locais dos canais e imagens mantidas na galeria do servidor, inclusive as que aguardam moderação | Miniaturas descartáveis e cópias temporárias de sons e fotos de outros membros |

No destino, o Manga mantém o perfil global e a foto que já estão configurados. A coleta de métricas começa desativada e o endereço local volta ao padrão. A escolha **Somente relay** é preservada. A recuperação não conecta o aparelho à rede.

Limpar o cache remove as referências temporárias de todos os servidores. Um objeto que continua associado a uma foto selecionada, a um original, a um fundo local ou à galeria permanece protegido no disco. A contagem de arquivos da cópia considera cada conteúdo permanente uma vez. Cada servidor precisa de uma referência própria para acessá-lo.

## Proteção dos arquivos

- No Windows, a [DPAPI da conta atual](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata) protege os registros. Cada tipo de registro usa um contexto próprio. As identificações usadas pela versão 1.20 continuam válidas.
- No Linux, o Manga solicita ao [Secret Service da sessão](https://specifications.freedesktop.org/secret-service-spec/latest/) uma chave aleatória de 256 bits por perfil. A referência `.cofre` indica qual item abrir. A chave fica no cofre. O Manga usa AES-256-GCM pela biblioteca `ring`, com nonce aleatório e contexto autenticado por registro. Uma referência ausente com dados já protegidos, um item ausente ou mais de uma chave correspondente interrompem a abertura. Desbloqueie o cofre original ou recupere uma cópia em outro perfil.
- O índice e o conteúdo de cada servidor em `.fp2` são protegidos separadamente. O carregamento confere a identidade, a rede e o escopo com o registro de participação. As preferências de mídia `.fpc`, os índices de arquivos `.mfi` e os objetos `.mgb` também são protegidos. A leitura de um objeto confere seu conteúdo com o digest do índice.
- O programa reaproveita a pasta reconhecida do Manga, Moxim ou Fluxo. Ao migrar `perfil.json`, valida os dados, grava `perfil.mgp` de forma protegida e o reabre para comparar os bytes. Só então remove a cópia antiga, se ela não mudou. Uma interrupção pode deixar os dois arquivos. Se forem iguais, a migração termina na próxima abertura. Se divergirem, o Manga conserva os dois e sinaliza o problema.
- O atualizador e o instalador não precisam copiar a chave do cofre. Mantenha a mesma conta e a pasta do perfil durante uma atualização. Levar apenas a pasta de dados para outro sistema pode deixá-la inacessível.

A proteção local não impede que outro processo com acesso à conta desbloqueada leia os dados em uso. Nomes técnicos de arquivos, tamanhos e datas podem continuar visíveis no sistema de arquivos. Apagar um arquivo não garante a eliminação de cópias em snapshots, lixeiras, backups externos ou computadores de outros membros.

## Formato e validação da recuperação

A exportação usa [age v1](https://docs.rs/age/0.11.5/age/struct.Encryptor.html) em fluxo, com senha e [scrypt](https://docs.rs/age/0.11.5/age/scrypt/struct.Recipient.html) de fator 17. A senha não é gravada. O aplicativo limita uma transferência por vez, rejeita cabeçalhos acima de 4 KiB e recusa custos de scrypt superiores ao usado na criação. A gravação cria um arquivo novo e preserva qualquer arquivo preexistente.

O conteúdo interno começa com `Manga/Recovery/1` seguido de um byte zero. Depois da contagem de servidores, cada entrada contém o registro de identidade, as preferências de mídia e o índice de arquivos. Seguem a contagem e os objetos permanentes em ordem de digest BLAKE3, sem nomes de arquivo fornecidos pelo remetente. Contagens e comprimentos são inteiros de 32 bits em little-endian. A marca final `MangaEnd` tem de ser seguida pelo fim autenticado do fluxo.

A cópia deve ter menos de 4 GiB. Os limites são de 128 servidores, 8.192 objetos, 96 MiB por identidade, 128 KiB por bloco de preferências e 4 MiB por objeto ou índice, com até 32 MiB de índices. O leitor verifica os tamanhos antes de alocar, rejeita entradas repetidas, objetos sem referência, conteúdo trocado e arquivos incompletos. Não há descompactação de conteúdo da cópia.

Na recuperação, o Manga valida as participações, protege os registros com o cofre de destino e os reabre numa pasta temporária privada. Antes da ativação, confirma sob bloqueio que nenhum servidor apareceu no destino. Se a pasta padrão ainda não existia, a pasta preparada assume esse nome. Para preservar fotos e arquivos locais preexistentes, o Manga usa a mesma troca protegida da opção de mover a pasta de servidores. A pasta ativa pode passar a ficar em `Recuperacao-…/Servidores`. Após uma interrupção abrupta, pode sobrar uma preparação criptografada inativa. Confira a pasta ativa antes de remover qualquer sobra.

## Diagnósticos

Na distribuição de produção, a saída de erro e a janela de falha na inicialização indicam o tipo de problema sem despejar a cadeia de erros, o caminho do perfil ou o argumento de entrada. Uma falha interna gera um aviso fixo. Os avisos da rede usam mensagens conhecidas da interface e omitem detalhes externos de erros de leitura. O seletor de arquivos e a recuperação descartam os detalhes de erros do sistema. O ícone de bandeja não mostra o conteúdo de mensagens.

O seletor do próprio sistema e outros programas podem manter históricos independentes. O Manga pede ao Windows que não adicione esses arquivos à lista de recentes. As telas abertas continuam exibindo os dados que você escolheu consultar. Evite incluí-los em capturas e gravações para suporte.

As métricas locais protegidas têm retenção de até 30 sessões e 30 dias. A exportação manual recria JSON e CSV com os campos técnicos tipados e usa a posição da sessão dentro daquela exportação no lugar do identificador local. Os arquivos exportados ficam legíveis na pasta escolhida pelo aplicativo. Confira o conteúdo antes de compartilhá-lo. Apagar os relatórios locais não remove exportações anteriores.

## Verificação de desenvolvimento

Em um ambiente de testes com perfis descartáveis, execute `cargo test --locked --bin moxim -- platform::peers:: platform::protection:: platform::diagnostics:: platform::startup_failures_ ui::peer_notices ui::privacy::archive::`. A bateria cobre migração, importação sob outra chave, restauração de histórico, recusa de acesso revogado em rede local, isolamento do cache, arquivos danificados, limites, concorrência na ativação e avisos que ocultam dados privados.

No Linux, o ensaio adicional `platform::protection::keyring::tests::saved_key_can_reopen_a_linux_profile` requer uma sessão D-Bus isolada, um Secret Service descartável, diretórios pessoais temporários e `MANGA_TEST_KEYRING=disposable`. Ele cria um item real no cofre de teste. Não o execute na sessão pessoal.
