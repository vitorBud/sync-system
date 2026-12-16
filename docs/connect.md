# SYNC Connect V1

## Parear na rede local

1. Abra **Dispositivos → SYNC Connect** nas duas instalações. Dê um nome diferente para cada computador e ative o Connect.
2. Em um dos computadores, selecione **Parear** em **Dispositivos próximos**. Se o outro computador não aparecer, copie o endereço IPv4 e a porta que ele exibe e preencha **Parear por endereço**.
3. Em **Solicitações de pareamento**, compare os oito dígitos nas duas telas e clique em **Os códigos conferem** em ambos os computadores dentro de 75 segundos. Em **Dispositivos pareados**, o estado **SYNC online** confirma que o Connect autenticou a instalação. O estado pode levar alguns segundos para refletir uma queda da rede.

## Compartilhar e enviar

Em **Permissões de compartilhamento**, autorize cada categoria para o dispositivo escolhido. Arquivos e projetos exigem a seleção de uma pasta ou de um projeto já autorizado no Memory. A busca do Memory permite escolher a origem. O Neural Map lista os dispositivos pareados e seus resultados compartilhados. Continuidade usa a última atividade de projeto disponível, com horário, evidência e informações Git quando autorizadas.

O Connect compartilha metadados permitidos de arquivos, projetos, aplicativos, hardware, jogos, sessões resumidas, Git e continuidade. Os resultados recebidos ficam disponíveis offline e indicam a origem e o momento da última sincronização. Uma revogação bloqueia novos acessos imediatamente na máquina que a aplicou. Uma máquina que estiver offline pode ver sua cópia anterior até receber a atualização. **Limpar cópias recebidas** apaga as cópias atuais e mantém o ponto de sincronização para mudanças futuras. Remover o pareamento local apaga também as cópias dessa origem.

Em **Dispositivos**, use **Enviar arquivos** e escolha de um a quatro arquivos locais de até 512 MiB cada. Quem recebe confere origem, nome e tamanho e escolhe a pasta de destino. Para enviar a partir de uma busca, use **Solicitar arquivo** em um resultado compartilhado de origem online. Na origem, revise a solicitação em **Dispositivos** e confirme o envio. O Connect revalida a autorização, a revisão e o arquivo no disco. O destinatário confirma a pasta ao receber a oferta.

Os arquivos passam por um temporário, verificação SHA-256 e gravação com proteção contra sobrescrita. Uma colisão acrescenta um número ao nome. O histórico lista os resultados e permite abrir a pasta de destino. A V1 cancela sessões interrompidas e exige um novo envio para repetir a operação.

## Arquitetura

- `src-tauri/src/connect/{protocol,transport,keys,service}.rs` implementa descoberta passiva IPv4 por multicast UDP `239.255.93.81:44762` com TTL 1, negociação TLS 1.3 mútua com chaves Ed25519 e verificação do dispositivo pareado pelo SHA-256 da chave pública. O código de comparação vem do exportador TLS e do identificador da solicitação. A chave fica protegida com DPAPI no Windows e Keychain no macOS. O Connect começa desativado e não abre regras de firewall. [RFC 8446](https://www.rfc-editor.org/rfc/rfc8446.html#section-7.5) · [RFC 7250](https://www.rfc-editor.org/rfc/rfc7250.html) · [DPAPI](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata) · [Keychain](https://developer.apple.com/documentation/security/keychain-services)
- `connect/{schema.sql,store,shared}.rs` e `memory/connect_export.rs` implementam permissões e mudanças paginadas por origem com cursor, exclusões e cache separado. O diário tem limite de tamanho e pode exigir uma nova cópia da seleção em reconexões longas. Caminhos absolutos, conteúdos, credenciais, URLs de remotos e mensagens Git ficam fora da projeção. Um peer pode receber até 1.000 metadados de arquivos por seleção.
- `connect/transfer.rs` transmite blocos de até 64 KiB pelo canal autenticado, limita filas e confirma arquivos com gravação sem sobrescrita. O backend valida caminho local, reparse points no Windows, links simbólicos, espaço em disco e nomes inválidos. `src/features/connect` integra controles aos painéis existentes. [Referência do código](../src-tauri/src/connect/transfer.rs)
- Dependências diretas novas no Rust: `rustls`, `ring`, `zeroize` e `libc` no macOS. A interface reaproveita os seletores nativos do Tauri.

## Validação

Os checkpoints A, B e C estão implementados no código. Os testes locais cobrem pareamento e chave persistida, recusa de código e identidade, isolamento do Memory, paginação, duplicação, remoção e fluxo de transferência com duas instâncias Windows em loopback. Loopback usa bancos, identidades e arquivos temporários independentes. A validação física de A a D continua pendente.

Na raiz do repositório, use `npm run desktop` para testar o app local, `npm test` para a suíte de frontend e `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib` para os testes nativos. Use `npm run build` para compilar o frontend.

Para validar no PC Gamer e no MacBook, ative e pareie enquanto ambos estão na mesma rede IPv4. Autorize uma pasta de teste no PC Gamer, busque um documento no MacBook, confira a origem e solicite o arquivo. Aprove na origem e escolha o destino no receptor. Compare os SHA-256 com `Get-FileHash -Algorithm SHA256` no Windows e `shasum -a 256` no macOS. Consulte um projeto autorizado e o contexto dele. Depois desconecte a máquina de origem, confira a pesquisa offline, reconecte e teste revogar primeiro a pasta e depois o pareamento. Repita com o Avell. Se a descoberta falhar, teste também o endereço manual e confira se a rede permite comunicação entre os computadores.

Próxima ação: executar esse roteiro físico, incluindo a proteção da chave no Keychain e os seletores de arquivos e de destino nos dois sistemas. A V1 depende de IPv4 e da rota local disponível. Redes que isolam clientes podem impedir a conexão.
