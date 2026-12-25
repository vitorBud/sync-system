# SYNC Anywhere

## O que está disponível

Este guia trata da rota por uma VPN sua. Para usar sem VPN, veja [Connect pela internet](internet.md).

O Connect tenta a LAN primeiro e usa a rota privada cadastrada se a conexão local não responder. A presença passa a indicar a rota autenticada. O Memory continua pesquisando o índice local e os metadados remotos permitidos na mesma tela. As transferências usam a conexão confirmada com aprovação, escolha da pasta, progresso, velocidade, cancelamento e SHA-256.

Cada computador precisa estar ligado com o SYNC Connect ativo para responder ou transferir. O Memory pode mostrar a última cópia recebida de uma origem sem comunicação. A cópia tem horário de sincronização e pode estar desatualizada, inclusive após uma revogação feita no outro computador enquanto ele estava inacessível. Revogar na origem interrompe novos envios imediatamente. A cópia remota recebe a revogação na próxima sincronização autenticada.

## Configurar com o assistente

1. Ligue a mesma VPN nos dois computadores e conecte os dois à rede local de casa.
2. Em Dispositivos, abra o computador pareado e escolha "Usar fora de casa" e "Configurar".
3. Escolha o endereço deste computador na rede privada. O SYNC já indica uma porta livre, a partir da 44763.
4. Aceite o pedido no outro computador e escolha o endereço dele.
5. O SYNC grava os dois endereços e testa a rota.

A troca só acontece pela rede local, entre computadores já pareados, e exige um gesto em cada lado. Ela não muda o pareamento nem as permissões. "Testar rota" repete a verificação e diz se o outro computador respondeu, se outro computador atende naquele endereço ou se falta configurar o outro lado. Os dois precisam desta versão; com a 0.2.3, use "Preencher manualmente".

Um adaptador de VPN nunca conta como rede local, mesmo quando se apresenta ao sistema como placa comum. Por isso, um pareamento novo não funciona pela VPN, e o endereço local de um computador só é usado na mesma rede. A porta da rede local fica igual entre reinícios. Se outro programa a ocupar, o SYNC usa outra naquela sessão.

## Escolher uma rede privada

| Opção | Infraestrutura e licença |
| --- | --- |
| WireGuard | Rede privada administrada por você, com endereços IPv4 e rotas configurados fora do SYNC. O componente de kernel Linux é GPLv2. Consulte o cliente da plataforma para a instalação. [WireGuard](https://www.wireguard.com/) · [Clientes](https://www.wireguard.com/install/) |
| Tailscale | Exemplo de teste entre redes com IPv4 estável no intervalo `100.64.0.0/10` e uma conta do próprio serviço. O repositório do cliente tem licença BSD de três cláusulas. A conta e o serviço são externos ao SYNC. [Configuração inicial](https://tailscale.com/docs/how-to/quickstart) · [Endereços](https://tailscale.com/docs/concepts/tailscale-ip-addresses) · [Licença do cliente](https://github.com/tailscale/tailscale/blob/main/LICENSE) |
| Headscale | Plano de controle auto-hospedado para clientes compatíveis com Tailscale. Exige administrar a infraestrutura do Headscale. Licença BSD de três cláusulas. [Projeto Headscale](https://github.com/juanfont/headscale) · [Licença](https://github.com/juanfont/headscale/blob/main/LICENSE) |

O SYNC usa somente uma conexão TCP pelo sistema operacional e o TLS do Connect. A mesma configuração serve para uma rota direta privada entre redes ou para uma VPN. O cliente da VPN, o DNS, a configuração de rotas e o serviço intermediário são escolhas externas. O SYNC não pede tokens desses serviços. O listener privado aceita exclusivamente um IPv4 RFC 1918 ou CGNAT vinculado a uma interface e uma porta TCP. A rota não deve ser exposta por redirecionamento público. Restrinja a porta ao aplicativo ou à interface e aos computadores autorizados, mantendo firewall e políticas da VPN ativos. [Grants do Tailscale](https://tailscale.com/docs/reference/syntax/grants)

## Configurar PC Gamer e MacBook

1. Abra esta versão de desenvolvimento do SYNC nos dois computadores. Com ambos na rede doméstica, ative **Dispositivos → SYNC Connect** e siga [o pareamento local](connect.md#parear-na-rede-local). O pareamento existente é reutilizado. Autorize uma pasta de teste em **Permissões de compartilhamento** e faça uma busca no outro computador para criar a referência local.
2. Conecte os dois computadores à mesma rede privada. No exemplo com Tailscale, use as instruções oficiais para [Windows](https://tailscale.com/docs/install/windows) e [macOS](https://tailscale.com/docs/install/mac), e copie o IPv4 de cada dispositivo no cliente. O IPv4 fica separado do endereço doméstico e do ID RustDesk.
3. No PC, abra **Dispositivos → Este computador → Fora de casa → Rede privada (VPN)**. Use o botão de olho para digitar **o IPv4 privado do PC e a porta dele** no campo desta instalação, separados por `:`. Pode usar `44763` se estiver livre. Salve e aguarde **Recebimento pela rede privada ativo**. Repita no Mac com **o IPv4 privado do Mac**. Cada máquina usa a própria combinação, e ambas podem usar a mesma porta em endereços distintos.
4. No PC, abra o cartão do Mac em **Dispositivos pareados → Rota privada** e salve **o endereço e a porta do Mac**. No Mac, faça o inverso. Salvar o endereço do par habilita o uso do listener privado para a identidade daquele par. Se houver restrição de rede, autorize explicitamente apenas a porta TCP escolhida para os dois dispositivos na VPN e no firewall do computador. Um listener ativo informa que a porta está disponível localmente. A confirmação do outro computador aparece quando o TLS e o pareamento forem verificados.
5. Deixe o SYNC ativo no PC. Você pode minimizar para a bandeja. Se quiser oferecer **Ligar e acessar**, vincule o cadastro do PC ao pareamento dele e configure o RustDesk conforme o [guia do Connect](connect.md#conectividade-fora-da-rede).

## Configurar o Bridge

1. Use um equipamento que possa permanecer ligado na rede doméstica, como o Avell. Ele precisa estar pareado com o MacBook solicitante e com o PC Gamer. Pareie também o MacBook com o PC Gamer. Configure a rota privada entre o solicitante e o Bridge, seguindo o roteiro acima para o par Mac–Avell.
2. No Avell, abra **Dispositivos → SYNC Connect → SYNC Bridge** e ative o Bridge. Configure o PC Gamer como destino. Informe o MAC da placa de rede que já aceita Wake-on-LAN e o broadcast específico de casa. A configuração de despertar existente no PC e o teste local pelo celular podem ajudar a confirmar os dados. Para a rede `192.168.1.0/24`, por exemplo, o broadcast é `192.168.1.255`. Valores variam com a rede. Assinale apenas o MacBook como solicitante e salve. O Bridge precisa estar na sub-rede de broadcast do PC e contar com uma única interface local correspondente.
3. No Mac, abra o PC pareado em **Dispositivos** e escolha **Despertar com Bridge**. Selecione o Avell, use **Verificar Bridge** e depois **Enviar despertar** ou **Ligar e acessar**. O Bridge confirma o recebimento e o resultado do envio UDP. Somente a comunicação posterior com o PC confirma que o Connect está disponível. RustDesk confirma a sessão na própria janela.
4. Use **Editar permissões** no Avell para tirar a autorização de um solicitante, **Remover destino** para revogar o alvo ou **Desativar Bridge** para interromper o recurso. O histórico local distingue recebimento, envio e falha. Se desistir de acompanhar no Mac, um pacote já enviado continua válido.

O Bridge usa o equipamento doméstico para enviar o pacote. Se o PC estiver desligado e nenhum mecanismo alcançável permanecer ativo na rede de casa, o SYNC não consegue ligá-lo remotamente. Para investigar a integração existente com a Alexa, [descubra primeiro qual serviço envia o pacote](internet.md#qual-serviço-a-sua-alexa-usa-para-ligar-o-pc). A implementação do Bridge é genérica e acompanha o app de desktop, inclusive quando minimizado. Um serviço Linux independente ainda requer empacotamento e validação.

## Teste com hotspot

1. Em casa, confirme **Conexão local** e faça uma busca por um arquivo novo, como `teste-anywhere.txt` numa fonte autorizada. Repita no sentido Windows → macOS e macOS → Windows.
2. Mantenha o PC no Wi-Fi ou Ethernet de casa. No Mac, mude para o hotspot do celular e confirme que a rede privada está conectada. Aguarde o próximo heartbeat ou use **Sincronizar novamente** no diagnóstico do pareamento. A tela deve mudar para **Rede privada** mantendo o nome, a ordem do cartão e o pareamento. A reconexão pode levar até o próximo intervalo de backoff e o tempo do handshake.
3. Indexe outro arquivo na origem. Confira que a busca unificada e a lista de origens mostram o registro novo no destino. Abra **Solicitar arquivo**, aprove na origem, escolha a pasta no destino e compare os hashes com `Get-FileHash -Algorithm SHA256` no Windows e `shasum -a 256` no macOS. Cancele outra transferência e confirme que o arquivo parcial não aparece como concluído.
4. Suspenda ou desconecte a origem. O cache disponível deve informar que representa a última cópia conhecida. Reconecte, revogue a pasta na origem e confirme a remoção remota dos resultados na próxima sincronização. Teste também a revogação do pareamento em um par de teste.
5. Deixe o Avell ligado e o PC desligado. Peça o despertar pelo Mac no hotspot. Confira o recebimento, o pacote enviado, a espera e a confirmação posterior do Connect. Revogue a permissão do Mac no Avell e repita para confirmar a recusa.
6. Volte o Mac à rede doméstica. Confira o retorno para **Conexão local**. Repita ao suspender e retomar o Mac, e em uma troca de Wi-Fi que mude o endereço local. Confira a Home com movimento padrão e modo reduzido.

## Arquitetura e segurança

- `connect/route.rs` ordena os candidatos. O SQLite do Connect guarda o endereço privado separado do endereço LAN observado. Endereço e rota nunca substituem o UUID da instalação ou a chave pareada. O listener privado fica restrito ao endereço informado, e a descoberta multicast continua local.
- `connect/transport.rs` preserva TLS 1.3 mútuo com Ed25519. Ao discar para um dispositivo conhecido, o cliente fixa a chave na verificação do servidor, antes da autenticação do cliente. O serviço confere o UUID e a identidade do par e revalida a autorização específica antes da operação. O pareamento por comparação de código permanece na LAN. As chaves continuam no DPAPI e no Keychain.
- O serviço mantém uma sincronização de saída por par, com heartbeat nominal de 13 segundos, reconexão com backoff até 60 segundos em falhas, janelas de leitura e tamanho limitados. Mudanças nos IPv4 ativos e uma pausa do loop provocam nova descoberta e nova verificação. Cancelar a sincronização interrompe o ciclo atual, preserva checkpoints já aplicados e mantém os ciclos automáticos seguintes.
- `connect/bridge.rs` recebe somente o UUID de um destino já configurado. A autorização é por identidade pareada e por alvo. O Bridge reserva o identificador no SQLite antes de emitir o UDP local e aceita pedidos com horário a até 90 segundos do relógio dele. Há limite de 2 pedidos por par e 8 no Bridge por minuto, com registro limitado. O MAC e o broadcast ficam no Bridge. Só o broadcast específico de uma interface local elegível é aceito.
- A transferência continua limitada a 512 MiB por arquivo, em blocos de até 64 KiB. A pasta escolhida é validada e o temporário é publicado sem sobrescrever após a conferência do SHA-256. No Windows, handles das pastas bloqueiam a substituição dos diretórios durante a recepção. No macOS, operações de gravação e publicação são relativas à pasta aberta. Se a sessão cair, comece um novo envio.
- A migração do SQLite preserva chaves, pares, cursores e autorizações. Os novos campos começam vazios e o Bridge começa desativado. O cache remoto segue as permissões locais do SQLite. Informações de diagnóstico ficam na instalação, e endereços, MACs e nomes anunciados ficam ocultos na interface por padrão.
- O transporte atual usa TCP com TLS nas pontas. A [conexão pela internet](internet.md) leva o mesmo TLS por outro transporte, com a mesma autenticação e as mesmas permissões por operação. Um relay público e um serviço VPN do SYNC ficam fora.

### Contratos para o SYNC Assistant

Use os comandos tipados já ligados ao `Connect`, ao `MemoryService` e ao gerenciador de transferências. A futura interface do Assistant precisará projetar somente os campos autorizados, além de obter confirmação nas operações com efeito externo.

| Operação | Contrato disponível |
| --- | --- |
| `list_devices`, `get_device_status` | Estado do Connect, UUID, última comunicação e tipo de rota. Use `projectDevices` para resolver o cadastro local. Filtre endereços e identificadores técnicos antes de expor o resultado. |
| `search_memory`, `get_recent_context` | Pesquisa e contexto tipados do Memory, `Search` e `SearchPage` do Connect para a cópia autorizada. |
| `request_wake` | Disponibilidade do Bridge, aceite explícito e `Receipt` com resultado estruturado. O salto para RustDesk depende de comunicação posterior. |
| `request_file`, `get_transfer_status` | Solicitação por entidade e revisão. A origem revalida a permissão e o destino indica a pasta, com estado e progresso nos contratos de transferência. |

`ConnectError` permite tratar falhas sem enviar mensagens, rotas ou chaves privadas do backend. O acesso do Assistant a decisões de consentimento e ferramentas continua para a etapa futura. Não há acesso direto ao SQLite nem ao shell por esses contratos.

## Checklist da v0.2.0

### Registro desta etapa

| Validação | Evidência |
| --- | --- |
| Frontend e compilação | 39 testes, TypeScript e bundle Vite no checkout Windows. Inclui rótulos de rota e identidade estável dos cartões. |
| Rust no Windows x64 | `cargo check --locked` e 74 testes. Inclui migração, escopo de pasta, criptografia, consentimento, duplicação e limites do Bridge. |
| WebView2 nativo | Instalação de teste com identificador e banco isolados. Confirmou os estados iniciais, recusou endereço público via IPC, persistiu a configuração privada sem expor o endereço no DOM e ativou e desativou o Bridge por IPC. |
| Integração em loopback | Duas instalações com bancos e identidades separados. Busca nos dois sentidos com perfis simulados, origem offline, rota privada, volta à LAN, transferências e revogação. |
| Equipamentos e redes físicas | Validar o MacBook M1 com Windows, troca de Wi-Fi, hotspot, suspensão e Wake-on-LAN real pelo Avell. Os testes automatizados do Bridge não enviam pacote a equipamento físico. |

### Antes de publicar

- [ ] Executar `npm test`, `npm run build`, `cargo check --locked --manifest-path src-tauri/Cargo.toml`, `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib` e `git diff --check`.
- [ ] Validar o app nativo no Windows x64 e no macOS Apple Silicon com bancos existentes, incluindo chave, pareamentos, seleção de arquivos, revogações, bandeja e movimento reduzido.
- [ ] Completar o roteiro LAN e hotspot nos dois sentidos, incluindo suspensão, fallback para LAN e cache offline.
- [ ] Confirmar Bridge físico com Avell ligado, PC Gamer desligado, revogação e transição opcional para RustDesk.
- [ ] Depois da aprovação, alinhar `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` e `src-tauri/tauri.conf.json` com a versão `0.2.0`.
- [ ] Usar o workflow de assinatura e publicação existente. Conferir Windows x64 e Apple Silicon no manifesto, instalar a partir da versão distribuída anterior e verificar a versão após reabrir.
