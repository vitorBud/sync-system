# Núcleo de dispositivos e ações

## Organização

- `src/core/devices.ts` define o catálogo, as ações e as configurações de energia.
- `src/core/controlCenter.ts` coordena ações, capacidades e confirmações.
- `src/platform/controlTransport.ts` liga os controles ao Tauri e fornece dados para a prévia no navegador.
- `src/features/overview` apresenta os computadores cadastrados e encaminha as conexões ao mesmo cliente da aba Dispositivos.
- `src-tauri/src/core` valida os comandos de energia e gerencia as rotinas locais.
- `src-tauri/src/remote_computers.rs` carrega a lista de computadores e solicita a conexão ao RustDesk pelo ID salvo.

## Dispositivos e configuração

`local_pc` representa o computador desta instalação. O desligamento local exige confirmação na aba Dispositivos. `gamer_wake` representa o destino configurado para Wake-on-LAN e informa se há um destino salvo. O envio do pacote só confirma que o comando foi enviado.

`controls.json` guarda MAC, endereço e vínculo opcional do Wake-on-LAN com o UUID do cadastro. `remote-computers.json` guarda UUID, nome de exibição, tipo escolhido, nome de sistema quando disponível, ID RustDesk e vínculo explícito à chave de um pareamento existente. O Connect mantém endereço, presença, UUID da instalação e identidade criptográfica no próprio banco. A leitura migra os cadastros antigos e grava os UUIDs em uma substituição atômica. As alterações do formulário operam sobre um registro pelo UUID, com o arquivo serializado no backend.

O React projeta a lista por UUID e só combina um cadastro com presença quando há vínculo explícito à identidade criptográfica. O nome anunciado pertence à origem e fica protegido. Uma solicitação de acesso usa somente o ID RustDesk validado do cadastro. O cliente externo determina a rota, disponibilidade e autenticação da sessão. O SYNC serializa as solicitações e distingue encaminhamento de confirmação.

`automations.json` guarda as rotinas. A leitura carrega rotinas cujos gatilhos e ações ainda são suportados. Uma rotina com uma ação descontinuada fica indisponível por inteiro para evitar a execução de uma sequência parcial.

## Memory

O [serviço local do SYNC Memory](memory.md) possui banco e ciclo de inicialização próprios. Uma falha nesse serviço é reportada pelos comandos do Memory e permite que os controles e integrações deste documento continuem disponíveis.

O Memory mantém histórico de observações e um índice de metadados no mesmo SQLite. Os trabalhadores de coleta, Git e indexação têm cadências independentes. Transações curtas amarram a gravação do índice à autorização e à geração atuais. As relações estruturais são derivadas de fontes, UUIDs e pertencimento a projetos. As relações observadas e sugeridas usam os registros de atividade e podem ser reconstruídas.

Os contratos de consulta carregam UUID da instalação, IDs das entidades e fonte autorizada. O Connect resolve identidade remota pelo par chave e UUID e transfere somente após consentimento. Para o futuro Assistant, busca e detalhamento expõem metadados limitados e evidência, enquanto ações aceitam IDs e revalidam a permissão no Rust. [Memory](memory.md) · [Contratos do Anywhere](anywhere.md#contratos-para-o-sync-assistant)

O esquema v5 acrescenta revisão por entidade, estado local do repositório e agendamento de recuperação do índice. Relações projetadas têm IDs derivados dos extremos e do tipo. O contexto de retomada usa um ID estável do projeto, origem, observação e evidências pagináveis no histórico. A sincronização do Connect aplica remoções por chave da origem e registra revisões no próprio SQLite do Connect. O UUID identifica a origem, enquanto TLS e as autorizações do compartilhamento determinam as operações aceitas.

## SYNC Anywhere

O Connect resolve candidatos de conexão em `connect/route.rs` e negocia o TLS em `connect/transport.rs`. O serviço mantém a autorização e a lógica do Memory, das transferências e do Bridge sobre a mesma conexão autenticada. A migração v3 do Connect guarda endereços privados separados e adiciona regras do Bridge com chaves estrangeiras ligadas aos pares. O esquema v5 do Memory permanece independente. [Arquitetura e configuração](anywhere.md#arquitetura-e-segurança)

## Validação

- `npm test` verifica capacidades, confirmação, concorrência e tratamento de erros.
- `npm run build` verifica TypeScript e gera o frontend.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib` verifica o núcleo nativo, a validação das configurações, as rotinas, as integrações de jogos e a persistência do Memory em bancos isolados.

## Movimento da interface

O [SYNC Motion System](motion-system.md) define tokens, transições, acessibilidade e o roteiro de validação para qualquer alteração de interface.
