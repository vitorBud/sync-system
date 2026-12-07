# SYNC Memory

O Memory é um módulo Rust local por instalação. A inicialização cria `memory.sqlite3` sob `app.path().app_local_data_dir()`. O Tauri resolve esse diretório no macOS e no Windows usando a identidade do aplicativo. Os outros módulos continuam com seus armazenamentos atuais.

## Banco e migrações

- `db.rs` prepara o diretório, abre a conexão, valida o banco e aplica a retenção. Em Unix, o arquivo novo recebe modo `0600` e o diretório, quando criado pelo Memory, recebe modo `0700`, sujeitos ao umask. No Windows, o arquivo herda as permissões do diretório de dados local. Arquivos e diretórios preexistentes mantêm as permissões.
- `migrations.rs` aplica as migrações e grava `PRAGMA user_version` na mesma transação. A versão 1 também define um `application_id` próprio. Bancos alheios, inválidos ou de versão superior são preservados. A falha é exposta pelo estado do Memory e o app continua com os demais módulos disponíveis.
- O UUID v4 é gerado na primeira migração junto das preferências. Ele identifica a instalação e permanece após reinício e limpeza do histórico. A identidade tem finalidade de origem e deduplicação futura. Autenticação exigirá um mecanismo próprio.
- A conexão usa chaves estrangeiras, `trusted_schema=OFF` e tempo limite de três segundos para bloqueios. A abertura rejeita links simbólicos no arquivo do banco. As operações aceitam dados apenas por parâmetros ou tipos de domínio.

| Tabela | Conteúdo |
| --- | --- |
| `devices` | UUID e data de criação da instalação. |
| `memory_settings` | Preferências em uma única linha, vinculada à identidade local. |
| `privacy_exclusions` | Par único de tipo e valor para aplicativos e pastas. |
| `activity_events` | Eventos pontuais com ID estável, origem, categoria, tipo e horário. Metadados opcionais limitados a 8 KiB para uso futuro. |
| `usage_sessions` | Sessões com início e, quando encerradas, término maior ou igual ao início. |

Datas e horários são inteiros em milissegundos UTC. Índices por hora, categoria e instalação preparam consultas por período e paginação futura. A retenção de sessões usa um índice parcial por data de encerramento. A interface poderá converter os horários para o fuso local na apresentação.

## Concorrência

O Tauri mantém um `MemoryService` compartilhado. Uma conexão é serializada por mutex. A inicialização e os comandos IPC executam em trabalhadores de operações bloqueantes, com transações curtas. O modo `DELETE` usa um journal de rollback transitório e simplifica a operação com um arquivo principal quando a conexão está ociosa. WAL poderá ser reavaliado quando houver leitores e gravações concorrentes. A cópia para backup deve ocorrer com o app fechado até existir uma rotina própria de backup. [PRAGMAs do SQLite](https://www.sqlite.org/pragma.html) · [Trabalhadores bloqueantes do Tauri](https://docs.rs/tauri/latest/tauri/async_runtime/fn.spawn_blocking.html)

## Consentimento, exclusões e retenção

O Memory inicia desativado, sem consentimento e com retenção de 90 dias. O backend exige aceite explícito da versão atual do consentimento. A desativação limpa a pausa e preserva a data e a versão do último aceite. Ativar após desativar exige novo aceite. Pausar e retomar preservam o aceite. O estado distingue o banco disponível, a preferência habilitada, a pausa e a disponibilidade efetiva de coleta. A coleta permanece indisponível nesta fase.

Exclusões de aplicativos aceitam identificadores ou nomes separados de caminhos, com normalização para minúsculas e limite de 255 bytes. Exclusões de pastas exigem caminhos absolutos do sistema, sem componentes de caminho pai e com limite de 4096 bytes. O Windows usa comparação normalizada em ASCII para caminhos. O módulo armazena essas regras localmente e evita acessar os caminhos cadastrados.

A retenção aceita 7, 30, 90, 180 e 365 dias, ou ilimitada, representada por `NULL`. Ela é aplicada na inicialização bem-sucedida e quando a retenção é salva. Uma alteração de prazo e a limpeza correspondente ocorrem na mesma transação. A limpeza remove eventos anteriores ao corte e sessões encerradas antes do corte, preservando sessões abertas. A retenção ilimitada pula a limpeza. A exclusão explícita, por sua vez, remove todo o histórico em uma transação, inclusive sessões abertas. Identidade, consentimento, preferências, exclusões e dados de outros módulos são preservados.

As permissões do sistema operacional protegem os dados locais. O SQLite convencional armazena o conteúdo sem criptografia em repouso. `secure_delete` reduz resíduos deixados pelas linhas no arquivo principal. A exclusão é lógica e cópias, journals, backups e vestígios físicos podem permanecer recuperáveis. Os erros IPC são códigos de domínio e deixam caminhos e valores privados fora dos logs.

## Comandos Tauri

Os comandos são registrados para uso pela janela principal e operam através do serviço. Os nomes dos argumentos IPC usam camelCase. A interface exibe a versão do consentimento no aceite e pede confirmação antes de limpar o histórico.

| Comando | Contrato |
| --- | --- |
| `memory_status` | Estado do banco, ativação, pausa, coleta e versão de consentimento exigida. |
| `memory_identity` | Identidade e horário de criação da instalação. |
| `memory_preferences` | Preferências, aceite e retenção atual. |
| `memory_counts` | Totais reais de eventos pontuais e sessões. |
| `memory_history` | `{ query: { fromUtcMs, toUtcMs, limit, after } }` devolve `{ records, nextCursor }`. `after` é nulo na primeira página ou o último cursor recebido. |
| `memory_enable` | `{ accepted: true, consentVersion: 1 }` registra o aceite. |
| `memory_disable` | Desativa o Memory. |
| `memory_set_paused` | `{ paused: boolean }` pausa ou retoma o Memory habilitado. |
| `memory_set_retention` | `{ retention: { mode: "limited", days: 90 } }` ou `{ retention: { mode: "unlimited" } }`. |
| `memory_exclusions` | Lista as exclusões normalizadas. |
| `memory_add_exclusion` | `{ exclusion: { kind: "app" ou "folder", value: string } }`. |
| `memory_remove_exclusion` | Mesmo argumento da inclusão. Retorna se houve remoção. |
| `memory_clear_history` | `{ confirmed: true }`. Retorna as quantidades removidas. |
| `memory_retry` | Repete a inicialização após falha e devolve o estado atual. |

## Interface da memória

Use **Memória** no dock para abrir a Timeline ou a Lista. As duas visualizações usam as mesmas páginas de registros. O seletor consulta um dia do calendário local, do início desse dia ao início do seguinte, convertido em UTC no IPC. A posição de cada registro segue a ordem cronológica, com distância visual uniforme para preservar a legibilidade. Cada sessão aparece no dia em que começou. O banco mantém o esquema v1.

A consulta combina eventos e sessões com filtros parametrizados. Aceita intervalos de até 32 dias e páginas de até 100 registros. O cursor ordena por horário, tipo de registro e ID, inclusive quando vários registros têm o mesmo horário. A resposta usa os campos necessários para os detalhes e omite o JSON de metadados. A interface usa o fuso local e calcula a duração das sessões encerradas.

O painel **Privacidade** reúne o aceite, o estado da memória, a identidade local, as contagens reais, a retenção, as exclusões e a limpeza confirmada. A preferência Timeline/Lista é salva no webview. As preferências de privacidade são gravadas no SQLite. A prévia web permite navegar pela composição e informa a indisponibilidade do banco nativo.

## Limites desta versão

O histórico começa vazio. Coleta automática, pesquisa textual, sincronização e integração com assistentes pertencem a etapas futuras. Futuros produtores devem usar operações de domínio validadas, conferir consentimento e exclusões na mesma operação de gravação e definir os esquemas de metadados por origem. Os IDs e os horários permitem evoluir para replicação autorizada, com autenticação, permissões e propagação de exclusões a definir em etapa própria.
