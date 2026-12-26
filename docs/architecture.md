# Núcleo de dispositivos e ações

## Organização

- `src/core/devices.ts` define o catálogo, as ações e as configurações de energia.
- `src/core/controlCenter.ts` coordena ações, capacidades e confirmações.
- `src/platform/controlTransport.ts` liga os controles ao Tauri e fornece dados para a prévia no navegador.
- `src/features/overview` apresenta os computadores cadastrados e encaminha as conexões ao mesmo cliente da aba Dispositivos.
- `src-tauri/src/core` valida os comandos de energia e reúne ações, eventos, bancos e notificações.
- `src-tauri/src/automations` guarda as regras, observa os gatilhos e executa as sequências.
- `src-tauri/src/clipboard` lê e escreve a área de transferência, filtra o que não pode sair e guarda o histórico opcional. Veja [clipboard.md](clipboard.md).
- `src-tauri/src/remote_computers.rs` guarda a lista de computadores cadastrados.

## Dispositivos e configuração

`local_pc` representa o computador desta instalação. O desligamento local exige confirmação na aba Dispositivos. `gamer_wake` representa o destino configurado para Wake-on-LAN e informa se há um destino salvo. O envio do pacote só confirma que o comando foi enviado.

`controls.json` guarda MAC, endereço e vínculo opcional do Wake-on-LAN com o UUID do cadastro. `remote-computers.json` guarda UUID, nome de exibição, tipo escolhido, nome de sistema quando disponível e vínculo explícito à chave de um pareamento existente. O ID do RustDesk gravado até a 0.7.1 continua no arquivo, sem uso e sem chegar à tela. O Connect mantém endereço, presença, UUID da instalação e identidade criptográfica no próprio banco. A leitura migra os cadastros antigos e grava os UUIDs em uma substituição atômica. As alterações do formulário operam sobre um registro pelo UUID, com o arquivo serializado no backend.

O React projeta a lista por UUID e só combina um cadastro com presença quando há vínculo explícito à identidade criptográfica. O nome anunciado pertence à origem e fica protegido. O [acesso remoto](remote.md) usa a identidade do pareamento, e nunca o cadastro sozinho.

`automation-rules.json` guarda as automações. Uma regra que esta versão não entende por inteiro fica no arquivo como estava, desativada, e aparece em "Regras de outra versão". Ela nunca é executada em parte nem apagada ao salvar. Um arquivo ilegível ou de versão mais nova não é substituído. O motor e a passagem das regras antigas estão em [automations.md](automations.md).

## Registro de ações

`src-tauri/src/core/actions` reúne o que o SYNC consulta e faz. A lista é fechada e tipada, sem ação genérica de shell, SQL ou caminho. Cada ação declara os campos, o risco e a permissão conferida pelo serviço que a executa.

| Risco | Tela | Automação | Assistente |
| --- | --- | --- | --- |
| Consulta | livre | livre | livre |
| Reversível | um gesto | regra ativa | aprovação de uso único |
| Sensível | confirmação própria | autorização na regra | aprovação de uso único |

A aprovação vale para uma ação exata, por 120 segundos, e é consumida mesmo quando não serve. O resultado distingue `completed` de `requested`: um pedido entregue ao sistema ou ao Bridge nunca vira "concluído". `activity.sqlite3` registra ação, origem e resultado por até 90 dias ou 2.000 linhas, sem alvo nem conteúdo. Sem esse registro, uma ação sensível só roda por confirmação na tela.

Para criar uma ação: acrescente a variante em `Action`, a entrada em `CATALOG` e o efeito em `effects.rs`. A autorização do domínio continua no serviço.

## Idioma

Os textos ficam em português no código. O plugin `scripts/texts.mjs` os troca na compilação por consultas ao catálogo de `src/i18n`. `src/platform/invoke.ts` traduz as frases que o Rust devolve à tela, e `core/language.rs` cuida das que o sistema mostra: avisos, bandeja e janelas de escolha. Como acrescentar um texto: [i18n.md](i18n.md).

## Módulos e atualização

Cada tela é um arquivo próprio, carregado ao abrir, com uma proteção contra falhas só dela. `features/updates/updates.ts` guarda as fases da atualização: procurar, baixar, instalar e reiniciar. Uma falha volta para a fase que pode ser repetida. O pacote só é aceito com a assinatura do projeto.

## Eventos internos

`core/events.rs` leva eventos tipados entre módulos, dentro do processo. Cada assinante tem uma fila limitada: quem fica para trás recebe `Missed` e relê o estado. Quem publica nunca espera.

| Evento | Origem | Condição |
| --- | --- | --- |
| Presença | Connect | Duas tentativas sem resposta antes de avisar que o par parou de responder |
| Rede | Connect | Enquanto o Connect está ativo |
| Transferência e pedido | Connect | Sempre |
| Arquivo indexado | Índice pessoal | Nome novo numa pasta autorizada. A primeira varredura não gera eventos |
| Aplicativo | Memory | Coletor de aplicativos autorizado |
| Programa | `core/processes.rs` | Só os programas citados em regras ativas |

`core/processes.rs` é a única leitura de processos do SYNC e dorme quando nenhuma regra precisa dela.

## Notificações

`core/notifications.rs` assina o barramento e usa as notificações do sistema. O texto é fixo por tipo de evento e não leva nome, arquivo ou endereço, porque pode aparecer na tela bloqueada. As preferências ficam em `notifications.json`.

## Cópias de segurança dos bancos

`core/backup.rs` guarda uma cópia verificada em `backups/` antes de cada migração, pela API de backup do SQLite. Se a cópia falhar, a migração não acontece. A restauração valida integridade e versão, guarda o banco substituído e reduz permissões: a Memória volta pausada, e o Connect volta sem compartilhamentos e com a época das permissões avançada, para que um computador pareado descarte cópias antigas. Bancos novos usam `core/database.rs`, que aplica as mesmas proteções.

## Memory

O [serviço local do SYNC Memory](memory.md) possui banco e ciclo de inicialização próprios. Uma falha nesse serviço é reportada pelos comandos do Memory e permite que os controles e integrações deste documento continuem disponíveis.

O Memory mantém histórico de observações e um índice de metadados no mesmo SQLite. Os trabalhadores de coleta, Git e indexação têm cadências independentes. Transações curtas amarram a gravação do índice à autorização e à geração atuais. As relações estruturais são derivadas de fontes, UUIDs e pertencimento a projetos. As relações observadas e sugeridas usam os registros de atividade e podem ser reconstruídas.

Os contratos de consulta carregam UUID da instalação, IDs das entidades e fonte autorizada. O Connect resolve identidade remota pelo par chave e UUID e transfere somente após consentimento. Para o futuro Assistant, busca e detalhamento expõem metadados limitados e evidência, enquanto ações aceitam IDs e revalidam a permissão no Rust. [Memory](memory.md) · [Contratos do Anywhere](anywhere.md#contratos-para-o-sync-assistant)

O esquema v5 acrescenta revisão por entidade, estado local do repositório e agendamento de recuperação do índice. Relações projetadas têm IDs derivados dos extremos e do tipo. O contexto de retomada usa um ID estável do projeto, origem, observação e evidências pagináveis no histórico. A sincronização do Connect aplica remoções por chave da origem e registra revisões no próprio SQLite do Connect. O UUID identifica a origem, enquanto TLS e as autorizações do compartilhamento determinam as operações aceitas.

## SYNC Anywhere

O Connect resolve candidatos de conexão em `connect/route.rs` e negocia o TLS em `connect/transport.rs`. O serviço mantém a autorização e a lógica do Memory, das transferências e do Bridge sobre a mesma conexão autenticada. A migração v3 do Connect guarda endereços privados separados e adiciona regras do Bridge com chaves estrangeiras ligadas aos pares. O esquema v5 do Memory permanece independente. [Arquitetura e configuração](anywhere.md#arquitetura-e-segurança)

`connect/internet.rs` acrescenta a rota pela internet como um transporte de bytes, com runtime próprio e ligado só quando a pessoa escolhe. `Channel` corre o mesmo TLS sobre TCP ou sobre um túnel, e `Candidate` ordena local, privada e internet. A migração v9 guarda a chave geral, o servidor e, por par, a permissão e o identificador informado. [Escolha, segurança e servidor](internet.md)

`remote` guarda o acesso remoto próprio. `host.rs` é o computador controlado: permissão, aceite, aviso, registro e fim. `viewer.rs` é quem vê. `desk.rs` separa os dois do sistema, com uma versão simulada nos testes, e `mac` e `win` trazem captura, codificação e gestos. `connect/service/remote.rs` liga tudo à conexão autenticada. A migração v10 guarda as permissões por par e as sessões. O aviso é uma janela própria, `indicator.html`, com acesso só aos comandos dela. No Windows, `guard` é o serviço opcional da tela de login: `station.rs` é o serviço sem nada do sistema, `attendant.rs` é o SYNC falando com ele, e `win/guard` traz o canal, a instalação e o processo que filma a área protegida. A sessão com senha termina no serviço, por um TLS dentro do canal que o SYNC repassa. [Decisão, segurança e medições](remote.md)

`storage` analisa as pastas autorizadas e faz a limpeza. `place` decide onde a análise entra e, à parte e do zero, o que a limpeza pode tocar. `sweep` procura sobras num disco inteiro, com a mesma leitura e as mesmas conferências, e guarda o resultado só na memória. A limpeza fica fora do catálogo de `core/actions`, então automações e Assistente não têm como pedi-la. O banco é próprio, e a migração v11 do Connect guarda quais pares podem ver os totais. [Regras e limites](storage.md)

`workspace` divide projetos. `rules` decide o que pode sair, `scan` lê a pasta, `merge` compara versões, `ground` é o único que toca a pasta, `sync` faz a troca com um diário que termina ou desfaz cada passo depois de uma queda, e `wire` valida o que chega. O outro computador só responde perguntas: não existe mensagem para gravar, excluir ou abrir. `memory/project_git/remote.rs` busca e envia pelo Git com o destino confirmado, sem os comandos que um projeto pode definir. O banco é próprio, e a migração v12 do Connect guarda a permissão por par. [Funcionamento e limites](workspace.md)

`games` monta a Biblioteca. Cada leitor de `readers` roda isolado, e um pânico ou arquivo ilegível vira um aviso daquela plataforma. `library` junta cópias pelo nome, `ledger` guarda coleções, tempos e listas de outros computadores, `tracker` mede o tempo pelo caminho dos programas abertos, `account` fala com a Steam só depois de um clique, e `trip` conduz o percurso até outro computador, com uma evidência por fase. `wire` limita e valida o que chega. O Connect só troca a lista: não existe mensagem para abrir um jogo. A migração v13 guarda a permissão por par. `core/registry` e `core/bundle` leem o registro do Windows e os pacotes do macOS para a Biblioteca e a Memória. [Plataformas e limites](games.md)

### Banco danificado

Um banco que não abre por dano vai para `backups/` por 30 dias, e o módulo recomeça vazio, com as permissões desligadas e um aviso na tela. O histórico da área de transferência é a exceção: o arquivo danificado é apagado, para respeitar o prazo escolhido. Na Memória e no Connect, a pessoa confirma antes. Disco cheio, permissão negada ou versão mais nova não contam como dano.

## Validação

- `npm test` verifica capacidades, confirmação, concorrência e tratamento de erros.
- `npm run build` verifica TypeScript e gera o frontend.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib` verifica o núcleo nativo, a validação das configurações, as rotinas, as integrações de jogos e a persistência do Memory em bancos isolados.

## Movimento da interface

O [SYNC Motion System](motion-system.md) define tokens, transições, acessibilidade e o roteiro de validação para qualquer alteração de interface.

## Eventos do sistema

`integrations/system_events.rs` recebe suspensão, retomada, bloqueio e troca de rede do próprio sistema e os publica no barramento (`core/events.rs`) como `Power` e `Network`.

| Aviso | Windows | macOS |
| --- | --- | --- |
| Suspensão e retomada | `PowerRegisterSuspendResumeNotification` | `IORegisterForSystemPower` |
| Bloqueio da tela | `WTSRegisterSessionNotification`, numa janela só de mensagens | Notificações `com.apple.screenIsLocked` e `screenIsUnlocked`, sem documentação oficial |
| Rede | `NotifyUnicastIpAddressChange` | `SCDynamicStore`, chaves IPv4 |

Vários avisos de rede seguidos viram um evento, e só se os endereços mudaram. Se o registro nativo de energia ou rede falhar, uma verificação a cada 3 segundos assume. O salto do relógio continua como indício de retomada.

- O Connect confere rotas e pares assim que recebe a retomada ou a troca de rede.
- As automações reavaliam os horários na retomada, com a mesma janela de 10 minutos.
- O bloqueio e a suspensão escondem os dados sensíveis revelados na tela.
- Com o Connect ativo, o SYNC pede ao macOS para não ser desacelerado em segundo plano (App Nap). O computador ainda suspende normalmente.

Fechar a janela pelo sistema minimiza. No macOS, clicar no ícone do Dock traz a janela de volta. Sair fica na barra superior, na bandeja ou em ⌘Q.

## Diagnóstico de uso

`core/diagnostics.rs` mede o processo principal, sem o WebView: processador no último segundo e desde a abertura, memória e tamanho dos três bancos. `core/metrics.rs` guarda em memória a duração de quatro operações: receber mudanças, preparar a lista compartilhada, ler uma pasta e consultar um projeto Git. Não há telemetria nem registro em disco.

O relatório só aceita números e nomes fixos do SYNC. Um campo novo com nome, caminho, endereço ou mensagem de erro não pode entrar nele. A exportação grava apenas no arquivo escolhido no seletor do sistema.

| Dado | Limite |
| --- | --- |
| Histórico da Memória | Retenção escolhida pela pessoa, 90 dias por padrão. Aviso acima de 1 GiB |
| Itens na busca | 50 mil por pasta e 300 mil no total. O que passa disso aparece como leitura parcial |
| Mudanças guardadas para o Connect | 4.096 por computador |
| Registro de ações | 90 dias e 2.000 entradas |
| Cópias de segurança | 3 por banco, por até 30 dias |

Um banco é compactado na abertura quando tem ao menos 16 MiB e um quarto das páginas sem uso, ou pelo botão "Compactar bancos". Sem espaço em disco, ele fica como estava.
