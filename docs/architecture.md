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

`controls.json` guarda o destino Wake-on-LAN. `remote-computers.json` guarda nomes e IDs das outras máquinas. Os arquivos ficam no diretório de configuração desta instalação e são substituídos de forma atômica. A confirmação ou senha da sessão de acesso remoto fica a cargo do RustDesk.

`automations.json` guarda as rotinas. A leitura carrega rotinas cujos gatilhos e ações ainda são suportados. Uma rotina com uma ação descontinuada fica indisponível por inteiro para evitar a execução de uma sequência parcial.

## Memory

O [serviço local do SYNC Memory](memory.md) possui banco e ciclo de inicialização próprios. Uma falha nesse serviço é reportada pelos comandos do Memory e permite que os controles e integrações deste documento continuem disponíveis.

O Memory mantém histórico de observações e um índice de metadados no mesmo SQLite. Os trabalhadores de coleta, Git e indexação têm cadências independentes. Transações curtas amarram a gravação do índice à autorização e à geração atuais. As relações estruturais são derivadas de fontes, UUIDs e pertencimento a projetos. As relações observadas e sugeridas usam os registros de atividade e podem ser reconstruídas.

Para uma integração futura com Connect, os contratos de consulta carregam UUID da instalação, IDs das entidades e fonte autorizada. Os cadastros remotos continuam apenas cadastros. Para Assistant, busca e detalhamento expõem metadados limitados e evidência, enquanto ações aceitam IDs e revalidam a permissão no Rust. Nenhum dos contratos atuais resolve identidade remota, transfere dados ou autoriza operações entre instalações. [Memory](memory.md)

O esquema v5 acrescenta revisão por entidade, estado local do repositório e agendamento de recuperação do índice. Relações projetadas têm IDs derivados dos extremos e do tipo. O contexto de retomada usa um ID estável do projeto, origem, observação e evidências pagináveis no histórico. Uma futura sincronização deverá associar remoções a IDs da origem e registrar revogação explicitamente, pois a exclusão local remove os dados do índice. A identidade da instalação serve à origem e à deduplicação. Autenticação e consentimento para compartilhamento terão contratos próprios.

## Validação

- `npm test` verifica capacidades, confirmação, concorrência e tratamento de erros.
- `npm run build` verifica TypeScript e gera o frontend.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib` verifica o núcleo nativo, a validação das configurações, as rotinas, as integrações de jogos e a persistência do Memory em bancos isolados.

## Movimento da interface

O [SYNC Motion System](motion-system.md) define tokens, transições, acessibilidade e o roteiro de validação para qualquer alteração de interface.
