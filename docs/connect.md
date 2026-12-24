# SYNC Connect

## Parear na rede local

1. Abra **Dispositivos → SYNC Connect** nas duas instalações. Dê um nome diferente para cada computador e ative o Connect.
2. Em um dos computadores, selecione **Parear** em **Dispositivos próximos**. Se o outro computador não aparecer, copie o endereço IPv4 e a porta que ele exibe e preencha **Parear por endereço**.
3. Em **Solicitações de pareamento**, compare os oito dígitos nas duas telas e clique em **Os códigos conferem** em ambos os computadores dentro de 75 segundos. Em **Dispositivos pareados**, o estado **SYNC online** confirma que o Connect autenticou a instalação. O estado pode levar alguns segundos para refletir uma queda da rede.

## Compartilhar e enviar

Em **Permissões de compartilhamento**, autorize cada categoria para o dispositivo escolhido. Arquivos e projetos exigem a seleção de uma pasta ou de um projeto já autorizado no Memory. A busca do Memory permite escolher a origem. O Neural Map lista os dispositivos pareados e seus resultados compartilhados. Continuidade usa a última atividade de projeto disponível, com horário, evidência e informações Git quando autorizadas.

As pastas oferecidas são as do **Índice pessoal**, em **Memória → Fontes e privacidade**. Uma pasta autorizada apenas nos coletores do histórico aparece na pesquisa local e fica fora do Connect. Para salvar a categoria de arquivos, escolha ao menos uma pasta. O cartão do pareamento avisa quando nenhuma fonte foi escolhida, quando uma fonte mudou ou está indisponível e quando a Memória está desativada. No outro computador, a pesquisa informa quais origens ainda não enviaram arquivos.

Acrescentar uma fonte envia somente os registros novos e mantém a cópia anterior. Retirar uma fonte ou categoria descarta a cópia do outro computador na próxima conexão autenticada e reenvia o que continua permitido. Uma falha interna na origem encerra a tentativa e preserva permissões e cópias.

O Connect compartilha metadados permitidos de arquivos, projetos, aplicativos, hardware, jogos, sessões resumidas, Git e continuidade. Os resultados recebidos ficam disponíveis offline e indicam a origem e o momento da última sincronização. Uma revogação bloqueia novos acessos imediatamente na máquina que a aplicou. Uma máquina que estiver offline pode ver sua cópia anterior até receber a atualização. **Limpar cópias recebidas** apaga as cópias atuais e mantém o ponto de sincronização para mudanças futuras. Remover o pareamento local apaga também as cópias dessa origem.

Em **Dispositivos**, use **Enviar arquivos** e escolha de um a quatro arquivos locais de até 512 MiB cada. Quem recebe confere origem, nome e tamanho e escolhe a pasta de destino. Para enviar a partir de uma busca, use **Solicitar arquivo** em um resultado compartilhado de origem online. Na origem, revise a solicitação em **Dispositivos** e confirme o envio. O Connect revalida a autorização, a revisão e o arquivo no disco. O destinatário confirma a pasta ao receber a oferta.

Os arquivos passam por um temporário, verificação SHA-256 e gravação com proteção contra sobrescrita. Uma colisão acrescenta um número ao nome. O histórico lista os resultados e permite abrir a pasta de destino. A V1 cancela sessões interrompidas e exige um novo envio para repetir a operação.

## Arquitetura

- `src-tauri/src/connect/{protocol,transport,keys,service}.rs` implementa descoberta passiva IPv4 por multicast UDP `239.255.93.81:44762` com TTL 1, negociação TLS 1.3 mútua com chaves Ed25519 e verificação do dispositivo pareado pelo SHA-256 da chave pública. O código de comparação vem do exportador TLS e do identificador da solicitação. A chave fica protegida com DPAPI no Windows e Keychain no macOS. O Connect começa desativado e não abre regras de firewall. [RFC 8446](https://www.rfc-editor.org/rfc/rfc8446.html#section-7.5) · [RFC 7250](https://www.rfc-editor.org/rfc/rfc7250.html) · [DPAPI](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata) · [Keychain](https://developer.apple.com/documentation/security/keychain-services)
- `connect/{schema.sql,store,shared}.rs` e `memory/connect_export.rs` implementam permissões e mudanças paginadas por origem com cursor, exclusões e cache separado. O diário tem limite de tamanho e pode exigir uma nova cópia da seleção em reconexões longas. Caminhos absolutos, conteúdos, credenciais, URLs de remotos e mensagens Git ficam fora da projeção. Um peer pode receber até 1.000 metadados de arquivos por seleção.
- `connect/transfer.rs` transmite blocos de até 64 KiB pelo canal autenticado, limita filas e confirma arquivos com gravação sem sobrescrita. O backend valida caminho local, reparse points no Windows, links simbólicos, espaço em disco e nomes inválidos. `src/features/connect` integra controles aos painéis existentes. [Referência do código](../src-tauri/src/connect/transfer.rs)
- Dependências diretas novas no Rust: `rustls`, `ring`, `zeroize` e `libc` no macOS. A interface reaproveita os seletores nativos do Tauri.

## Negociação de funções

O TLS oferece `sync-connect/2` e, em seguida, `sync-connect/1`. Um computador com a 0.2.3 escolhe a segunda e continua com as funções que já tinha. Entre versões novas, cada lado informa os nomes das funções que suporta (`connect/features.rs`). Uma função ausente devolve `connectUpdateRequired`, e a tela pede a atualização daquele computador. Ela nunca altera pareamento, permissões ou cópias.

O serviço fica dividido em `connect/service/`: pareamento, sincronização, transferências, Bridge (`relay`), rotas, sessão e funções.

## Validação

Os checkpoints A, B e C estão implementados no código. Os testes locais cobrem pareamento e chave persistida, recusa de código e identidade, isolamento do Memory, paginação, duplicação, remoção e fluxo de transferência com duas instâncias Windows em loopback. Loopback usa bancos, identidades e arquivos temporários independentes. A validação física de A a D continua pendente.

Na raiz do repositório, use `npm run desktop` para testar o app local, `npm test` para a suíte de frontend e `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib` para os testes nativos. Use `npm run build` para compilar o frontend.

Para validar no PC Gamer e no MacBook, ative e pareie enquanto ambos estão na mesma rede IPv4. Autorize uma pasta de teste no PC Gamer, busque um documento no MacBook, confira a origem e solicite o arquivo. Aprove na origem e escolha o destino no receptor. Compare os SHA-256 com `Get-FileHash -Algorithm SHA256` no Windows e `shasum -a 256` no macOS. Consulte um projeto autorizado e o contexto dele. Depois desconecte a máquina de origem, confira a pesquisa offline, reconecte e teste revogar primeiro a pasta e depois o pareamento. Repita com o Avell. Se a descoberta falhar, teste também o endereço manual e confira se a rede permite comunicação entre os computadores.

Próxima ação: executar esse roteiro físico, incluindo a proteção da chave no Keychain e os seletores de arquivos e de destino nos dois sistemas. O pareamento usa IPv4 local. Redes que isolam clientes podem impedir a conexão. Para comunicação após o pareamento em outra rede, consulte o [SYNC Anywhere](anywhere.md).

## Conectividade fora da rede

- **SYNC Connect.** O Anywhere usa a LAN primeiro e permite autorizar uma rota IPv4 privada para um dispositivo já pareado. Memory e transferências preservam as permissões existentes. A autenticação confirma a identidade mesmo quando o endereço muda. [Configurar Anywhere e testar no hotspot](anywhere.md)
- **RustDesk.** O SYNC encaminha a solicitação pelo ID cadastrado, inclusive sem comunicação no Connect. O cliente RustDesk resolve alcance, autenticação e resultado da sessão. O destino precisa estar ligado e preparado para aceitar a conexão. [RustDesk Client](https://rustdesk.com/docs/en/client/)
- **Wake-on-LAN.** O envio local usa uma interface ativa da sub-rede do destino. O SYNC Bridge permite pedir esse envio de outro computador pareado, com autorização explícita para o alvo. O pacote confirma o envio no Bridge, e a presença do Connect confirma separadamente que houve resposta do destino. Para reaproveitar um recurso de roteador ou da Alexa, identifique primeiro o mecanismo de envio. [Configurar Bridge](anywhere.md#configurar-o-bridge)

O aviso **Sem rota local** compara o broadcast configurado com as interfaces ativas. Um prefixo igual em duas redes, sozinho, não confirma que o equipamento está em casa. O Bridge restringe o envio ao broadcast específico de uma interface elegível.

### Roteiro de referência da v0.1.13

Use este roteiro para comparar o comportamento da versão publicada anterior com os testes do Anywhere.

1. Na rede doméstica, confirme que os três cadastros mostram os nomes escolhidos. Em **Dispositivos**, vincule os pareamentos aos cadastros correspondentes e vincule o alvo do Wake-on-LAN ao PC Gamer. Faça uma consulta compartilhada do Memory como referência.
2. Com o Avell suspenso, selecione-o na Home e solicite acesso. Confira a mensagem e eventuais erros na janela do RustDesk. Repita com o PC Gamer desligado. Feche e reabra o SYNC e confira os mesmos nomes e vínculos.
3. Com o MacBook ligado na rede doméstica, use **Enviar despertar** no PC Gamer. Confira a espera na Home e verifique fisicamente se o PC ligou. Quando pareado, aguarde uma comunicação confirmada pelo Connect e só então valide a sessão no RustDesk.
4. Conecte o MacBook a um hotspot ou à rede de trabalho enquanto o PC Gamer estiver ligado e com RustDesk pronto. Solicite acesso mesmo com o Connect sem comunicação. Confira o resultado no RustDesk. Teste também com o PC desligado e o Avell suspenso. O nome e a posição dos cartões devem permanecer estáveis.
5. Salve o broadcast específico de casa e, na segunda rede, confira **Sem rota local** no diagnóstico quando os prefixos diferirem. Se houver um roteador com despertar autorizado ou um equipamento doméstico acessível por VPN, use esse mecanismo para enviar o pacote dentro de casa e depois repita a conexão RustDesk. Se ambos os aparelhos de casa estiverem desligados e o roteador não oferecer o recurso, o cenário exige infraestrutura adicional.
6. Volte à rede de casa, desconecte e reconecte o Wi-Fi e suspenda e retome o MacBook. Verifique mudanças de endereço local, presença e última comunicação. Repita a consulta Memory e, com um pareamento de teste, verifique que revogar o compartilhamento ou o pareamento bloqueia os acessos que dependem daquela permissão.
