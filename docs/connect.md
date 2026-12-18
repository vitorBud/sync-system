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

## Conectividade fora da rede

| Método | Disponibilidade nesta entrega |
| --- | --- |
| RustDesk | A solicitação usa o ID cadastrado e pode ser aberta mesmo quando o SYNC Connect está sem comunicação. O cliente RustDesk resolve a rota direta ou via relay e informa a autenticação, a aprovação e o resultado da sessão. O destino precisa estar ligado e pronto para receber a conexão. |
| SYNC Connect | Descoberta, presença autenticada, pesquisa e arquivos dependem de uma rota IPv4 aceita pela política local. A consulta de presença atualiza endereço e última comunicação, sem alterar o nome do cadastro. |
| Wake-on-LAN | O SYNC envia o pacote localmente. Com um endereço privado específico, confere se o endereço se encontra no prefixo de uma interface ativa e vincula a saída a essa interface. `255.255.255.255` é broadcast limitado à rede atual. Um prefixo igual em duas redes não comprova que a máquina está em casa. |

O aviso **Sem rota local** indica que o SYNC verificou as interfaces e encontrou nenhuma rota de enlace para o endereço configurado. O diagnóstico distingue esse caso de uma verificação indisponível. O envio bem-sucedido informa a entrega do pacote ao sistema operacional. Na Home, um destino vinculado pode exibir a comunicação posterior confirmada pelo Connect. [RustDesk Client](https://rustdesk.com/docs/en/client/) · [Endereços das interfaces no Windows](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getadaptersaddresses)

### Estratégia para despertar remotamente

1. **SYNC Bridge futuro.** Use um aparelho de confiança que fique ligado na rede doméstica, com o PC alvo conectado por Ethernet. O Bridge guardará o MAC, a interface ou VLAN e o broadcast em um alvo local nomeado. Antes de sair de casa, será necessário parear o computador solicitante e autorizar expressamente esse alvo para ele. O Bridge deverá validar a identidade em TLS mútuo, deduplicar solicitações recentes por operação, limitar a taxa por remetente e verificar a autorização vigente antes de cada envio. Revogar o alvo ou o pareamento deverá invalidar pedidos ainda pendentes. A resposta deve distinguir rejeição, pacote enviado e comunicação posterior.
2. **Infraestrutura existente.** Se o roteador tiver um recurso oficial de Wake-on-LAN na interface privada de administração, configure o destino por MAC e teste enquanto estiver em casa. Para usá-lo fora, acesse o painel privado por uma VPN autorizada ou use a VPN para acessar um aparelho doméstico que execute o envio localmente. Confirme antes da viagem que a origem VPN consegue alcançar esse equipamento ativo e que ele consegue emitir o broadcast na VLAN do destino. Uma VPN de camada 3, por si só, não entrega um broadcast na rede doméstica. Nesta versão, esses mecanismos são usados fora do SYNC. [WoL em redes roteadas](https://extreme-networks.my.site.com/ExtrArticleDetail?an=000091023)
3. **Integrações oficiais.** Um roteador ou serviço do fabricante pode ser integrado futuramente após verificar API oficial, autenticação de menor privilégio e revogação. A integração do RustDesk atual só encaminha conexões e não fornece um canal de despertar. Nenhuma credencial desses serviços precisa ser armazenada no SYNC nesta etapa.
4. **Relay próprio futuro.** O relay poderá encaminhar conexões autenticadas quando NAT ou firewall impedirem uma rota direta. A identidade e o consentimento ficam nas pontas. O relay não recebe a chave privada das pontas nem autoridade para ligar, transferir dados ou controlar dispositivos.

`connect/route.rs` seleciona o endereço candidato, `connect/transport.rs` negocia TLS e `connect/service.rs` aplica a política do Connect. O Wake-on-LAN usa o transporte UDP local separado em `integrations/power.rs`, com adaptadores em `integrations/network.rs`. A fronteira permite acrescentar rotas autorizadas sem mudar as permissões do Memory. O protocolo atual rejeita operações de despertar remoto e execução de comandos. O Bridge e o relay permanecem planejados.

### Validação física com PC Gamer, Avell e MacBook M1

1. Na rede doméstica, confirme que os três cadastros mostram os nomes escolhidos. Em **Dispositivos**, vincule os pareamentos aos cadastros correspondentes e vincule o alvo do Wake-on-LAN ao PC Gamer. Faça uma consulta compartilhada do Memory como referência.
2. Com o Avell suspenso, selecione-o na Home e solicite acesso. Confira a mensagem e eventuais erros na janela do RustDesk. Repita com o PC Gamer desligado. Feche e reabra o SYNC e confira os mesmos nomes e vínculos.
3. Com o MacBook ligado na rede doméstica, use **Enviar despertar** no PC Gamer. Confira a espera na Home e verifique fisicamente se o PC ligou. Quando pareado, aguarde uma comunicação confirmada pelo Connect e só então valide a sessão no RustDesk.
4. Conecte o MacBook a um hotspot ou à rede de trabalho enquanto o PC Gamer estiver ligado e com RustDesk pronto. Solicite acesso mesmo com o Connect sem comunicação. Confira o resultado no RustDesk. Teste também com o PC desligado e o Avell suspenso. O nome e a posição dos cartões devem permanecer estáveis.
5. Salve o broadcast específico de casa e, na segunda rede, confira **Sem rota local** no diagnóstico quando os prefixos diferirem. Se houver um roteador com despertar autorizado ou um equipamento doméstico acessível por VPN, use esse mecanismo para enviar o pacote dentro de casa e depois repita a conexão RustDesk. Se ambos os aparelhos de casa estiverem desligados e o roteador não oferecer o recurso, o cenário exige infraestrutura adicional.
6. Volte à rede de casa, desconecte e reconecte o Wi-Fi e suspenda e retome o MacBook. Verifique mudanças de endereço local, presença e última comunicação. Repita a consulta Memory e, com um pareamento de teste, verifique que revogar o compartilhamento ou o pareamento bloqueia os acessos que dependem daquela permissão.
