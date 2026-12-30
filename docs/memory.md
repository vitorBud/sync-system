# SYNC Memory

O Memory é um módulo Rust local por instalação. A inicialização cria `memory.sqlite3` sob `app.path().app_local_data_dir()`. O Tauri resolve esse diretório no macOS e no Windows usando a identidade do aplicativo. Os outros módulos continuam com seus armazenamentos atuais.

## Banco e migrações

- `db.rs` prepara o diretório, abre a conexão, valida o banco e aplica a retenção. Em Unix, o arquivo novo recebe modo `0600` e o diretório, quando criado pelo Memory, recebe modo `0700`, sujeitos ao umask. No Windows, o arquivo herda as permissões do diretório de dados local. Arquivos e diretórios preexistentes mantêm as permissões.
- `migrations.rs` aplica as migrações e grava `PRAGMA user_version` na mesma transação. A versão 1 também define um `application_id` próprio. Bancos alheios, inválidos ou de versão superior são preservados. A falha é exposta pelo estado do Memory e o app continua com os demais módulos disponíveis.
- `schema_v2.sql` acrescenta as tabelas dos coletores. A migração preserva o UUID, as preferências, as exclusões e o histórico da v1. As três novas autorizações começam desativadas.
- `schema_v4.sql` cria `memory_index_sources` e `memory_index_entities`, com chave estrangeira em cascata e índices por fonte, identidade, caminho e recência. A migração preserva o histórico e as autorizações anteriores e começa com o índice vazio.
- O UUID v4 é gerado na primeira migração junto das preferências. Ele identifica a instalação e permanece após reinício e limpeza do histórico. A identidade tem finalidade de origem e deduplicação futura. Autenticação exigirá um mecanismo próprio.
- A conexão usa chaves estrangeiras, `trusted_schema=OFF` e tempo limite de três segundos para bloqueios. A abertura rejeita links simbólicos no arquivo do banco. As operações aceitam dados apenas por parâmetros ou tipos de domínio.

| Tabela | Conteúdo |
| --- | --- |
| `devices` | UUID e data de criação da instalação. |
| `memory_settings` | Preferências em uma única linha, vinculada à identidade local. |
| `privacy_exclusions` | Par único de tipo e valor para aplicativos e pastas. |
| `activity_events` | Eventos pontuais com ID estável, origem, categoria, tipo e horário. Metadados opcionais limitados a 8 KiB para uso futuro. |
| `usage_sessions` | Sessões com início e, quando encerradas, término maior ou igual ao início. |
| `collector_permissions` | Estado, versão e data do aceite para aplicativos, arquivos e Downloads. |
| `watched_folders` | Pastas selecionadas, finalidade da autorização e data do aceite. |
| `foreground_sessions` | Nome, identificador de aplicativo, plataforma e última atividade confirmada, vinculados a `usage_sessions`. |
| `file_activities` | Nome e caminho relativo do arquivo, vínculos com o evento e a pasta autorizada. Remover a autorização preserva o evento anterior. |

Datas e horários são inteiros em milissegundos UTC. Índices por hora, categoria e instalação preparam consultas por período e paginação futura. A retenção de sessões usa um índice parcial por data de encerramento. A interface poderá converter os horários para o fuso local na apresentação.

## Concorrência

O Tauri mantém um `MemoryService` compartilhado. Uma conexão é serializada por mutex. A inicialização e os comandos IPC executam em trabalhadores de operações bloqueantes, com transações curtas. O modo `DELETE` usa um journal de rollback transitório e simplifica a operação com um arquivo principal quando a conexão está ociosa. WAL poderá ser reavaliado quando houver leitores e gravações concorrentes. A cópia para backup deve ocorrer com o app fechado até existir uma rotina própria de backup. [PRAGMAs do SQLite](https://www.sqlite.org/pragma.html) · [Trabalhadores bloqueantes do Tauri](https://docs.rs/tauri/latest/tauri/async_runtime/fn.spawn_blocking.html)

Um trabalhador Rust controla os coletores durante a execução do SYNC, inclusive com a janela minimizada. Fechar a janela minimiza o SYNC. Ao sair, o trabalhador encerra a sessão e libera os observadores. O serviço aplica alterações de privacidade e limpeza sob o mesmo mutex usado pela gravação. Uma revisão de configuração invalida as filas antigas e reinicia os coletores com as permissões atuais. Sessões e lotes de arquivos usam transações separadas.

## Consentimento, exclusões e retenção

O Memory inicia desativado, sem consentimento e com retenção de 90 dias. O backend exige aceite explícito da versão atual do consentimento geral e, separadamente, de cada coletor. Pausar ou desativar interrompe todos os coletores. Reativar exige um novo aceite geral e retoma as autorizações individuais que continuarem habilitadas. Arquivos e Downloads exigem também uma pasta autorizada para a finalidade correspondente.

Exclusões de aplicativos aceitam nome, identificador de bundle ou executável, com normalização para minúsculas e limite de 255 bytes. No Windows, o executável pode ser informado com ou sem `.exe`. Exclusões de pastas exigem caminhos absolutos, sem componentes de caminho pai e com limite de 4096 bytes. A coleta aplica as exclusões a todos os subdiretórios e compara esses caminhos sem distinção de caixa no Windows e no macOS, de forma conservadora inclusive em volumes que distinguem caixa. O histórico anterior é preservado ao adicionar exclusões.

A retenção aceita 7, 30, 90, 180 e 365 dias, ou ilimitada, representada por `NULL`. Ela é aplicada na inicialização, ao salvar o prazo e a cada hora de execução nas plataformas com coletores. A limpeza periódica remove eventos anteriores ao corte e sessões encerradas antes do corte, preservando sessões abertas. A exclusão explícita remove todo o histórico em uma transação, inclusive sessões abertas. A identidade, os consentimentos, as pastas autorizadas, as exclusões, as preferências e os arquivos do computador são preservados.

As permissões do sistema operacional protegem os dados locais. O SQLite convencional armazena o conteúdo sem criptografia em repouso. `secure_delete` reduz resíduos deixados pelas linhas no arquivo principal. A exclusão é lógica e cópias, journals, backups e vestígios físicos podem permanecer recuperáveis. Os erros IPC são códigos de domínio e deixam caminhos e valores privados fora dos logs.

## Memory 1.3 · Aplicativos

- No macOS, o AppKit fornece o aplicativo em primeiro plano, seu nome e o identificador de bundle. O Quartz fornece o tempo agregado desde a última interação e o estado da sessão de console. A indicação de tela bloqueada usa uma chave não documentada quando disponível. A saída do console e o processo de login também interrompem a sessão. [NSWorkspace](https://developer.apple.com/documentation/appkit/nsworkspace/frontmostapplication) · [CGSession](https://developer.apple.com/documentation/coregraphics/cgsessioncopycurrentdictionary%28%29?changes=_9&language=objc)
- No Windows, a janela em primeiro plano identifica o processo e `QueryFullProcessImageNameW` fornece o nome do executável. Só o nome sem diretório é salvo para agrupar sessões. Executáveis diferentes com o mesmo nome podem compartilhar um identificador. `GetLastInputInfo` fornece o tempo agregado e a API de sessões do Windows fornece o estado de bloqueio. [GetLastInputInfo](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getlastinputinfo) · [QueryFullProcessImageNameW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-queryfullprocessimagenamew) · [WTSINFOEX_LEVEL1_W](https://learn.microsoft.com/en-us/windows/win32/api/wtsapi32/ns-wtsapi32-wtsinfoex_level1_w)
- A amostra é feita a cada 2 segundos enquanto o coletor está autorizado. Duas amostras do mesmo aplicativo com intervalo mínimo de 1,8 segundo confirmam a abertura e registram o primeiro horário observado. Uma troca encerra a sessão anterior. Focos curtos demais para confirmação podem ficar de fora e alternâncias breves podem dividir uma sessão em duas.
- Aos 5 minutos sem interação, a sessão termina na última evidência de uso dentro da sessão. Bloqueio, perda do primeiro plano e intervalos entre amostras superiores a 7 segundos também encerram a sessão, sem contar o intervalo interrompido. Vídeos, leitura e jogos com controles podem ter o tempo subestimado. O coletor guarda uma referência de atividade a cada 20 segundos de avanço confirmado. Após uma falha, a inicialização usa a última referência persistida como término.
- A identificação dispensa títulos de janelas e argumentos de processos. O coletor usa somente tempo agregado de interação, sem registrar teclas, capturar a tela ou solicitar permissões amplas de Acessibilidade ou Gravação de Tela.

## Memory 1.4 · Arquivos e Downloads

- O seletor nativo autoriza até 24 pastas específicas da pasta pessoal local, incluindo a opção de começar pelo diretório Downloads. São recusados a pasta pessoal completa, pastas sobrepostas, caminhos fora do escopo, links simbólicos, junctions e travessias para outros volumes. O sistema operacional ainda pode exigir acesso a pastas protegidas. [Tauri Dialog](https://v2.tauri.app/plugin/dialog/)
- O `notify` usa FSEvents no macOS e o observador nativo do Windows. O coletor reage a notificações de criação, alteração e exclusão de arquivos. Renomeação e movimentação exigem um par antigo/novo fornecido pelo sistema. Quando o par falta, uma alteração detectável aparece como **Alteração detectada**. Exclusões ambíguas podem ser descartadas quando o tipo não puder ser confirmado. [notify](https://docs.rs/notify/8.2.0/notify/)
- Salvamentos repetidos no mesmo caminho são agrupados em uma janela de 700 ms. Uma criação ou renomeação correlacionada de um temporário para um nome final na pasta autorizada de Downloads precisa manter tamanho e data de modificação por 1,5 segundo para virar **Novo arquivo em Downloads**. Um candidato que segue instável pode expirar após 120 segundos. O mesmo caminho com os mesmos metadados é deduplicado por 15 segundos. A classificação não inclui URL ou prova de origem.
- A política exclui componentes que começam com ponto, `node_modules`, `target`, `dist`, `build`, `venv`, `__pycache__`, caches, `Library`, `AppData`, diretórios de credenciais, logs e arquivos comuns de chaves privadas. Arquivos temporários como `.crdownload`, `.part` e `.download` só são considerados para interpretar uma renomeação correlacionada. O Memory guarda metadados de atividade, sem conteúdo, cópias ou hashes de arquivos.
- A fila de eventos e o lote pendente têm limite de 256 entradas cada. O trabalhador processa notificações a cada 500 ms com um observador ativo. Sob sobrecarga ou erro do observador, eventos podem se perder, o estado passa a **Erro** e o trabalhador tenta reiniciar a observação. O Memory evita varreduras periódicas de arquivos. CPU, memória, disco e bateria ainda não foram medidos.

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
| `memory_set_collector` | `{ kind, enabled, accepted, consentVersion }` autoriza ou desativa `applications`. O histórico de arquivos é ligado por pasta. |
| `memory_folders` | Lista única de pastas: histórico, busca, disco, motivo de indisponibilidade e subpastas que ficaram de fora. |
| `memory_choose_folder` | `{ uses, otherDisk, accepted, consentVersion }` abre o seletor nativo. `uses` aceita `history` e `search`. Retorna a lista ou `null` quando cancelado. |
| `memory_set_folder_use` | `{ folderId, folderUse, enabled, accepted, consentVersion }` liga ou desliga um uso de uma pasta já listada. |
| `memory_remove_folder` | `{ folderId }` retira todos os usos e retorna a lista. Arquivos e histórico ficam. |
| `memory_record_location` | `{ recordId }` retorna o caminho revalidado e informa se o arquivo está presente. Retorna `null` quando a localização não pode mais ser consultada. |

## Pastas

**Memória → Fontes e privacidade → Pastas** mostra uma lista só. Cada pasta tem três permissões independentes:

- **Busca neste computador**. Guarda nome, extensão, tamanho e datas. Desligar apaga esses dados e encerra o compartilhamento da pasta.
- **Histórico**. Registra alterações de arquivos ou, na pasta de downloads do sistema, só os downloads concluídos. Ligar numa pasta não liga nas outras. Desligar mantém o que já foi registrado.
- **Compartilhamento**. Exige a busca ligada e continua sendo escolhido por computador, em **Dispositivos**.

A migração (esquema v6) leva cada escolha anterior para a mesma pasta, sem ligar nada. Uma pasta que estava só no histórico continua só no histórico, e uma pasta cujo coletor estava desligado continua sem histórico.

Pastas em outro disco fixo exigem marcar essa opção ao autorizar. A permissão vale para aquele disco: outro disco montado no mesmo lugar não a herda. Pendrives, imagens de disco, pastas de rede, raízes de disco, pastas do sistema e perfis de outras pessoas são recusados, com o motivo na tela. Projetos continuam restritos à pasta do usuário.

Depois de cada leitura, a pasta informa quantas subpastas ficaram de fora e por quê. Nomes de pastas de senha, chave ou perfil não são guardados.

O Connect só refaz a lista compartilhada quando muda algo que aquele computador pode receber. Triggers do banco marcam mudanças no índice, nos projetos, no histórico, nas sessões e nas exclusões. Sessões, Git e continuidade são revistos também a cada hora.

## Interface da memória

Use **Memória** no menu para abrir a Timeline ou a Lista. As duas visualizações usam as mesmas páginas de registros. O seletor consulta um dia do calendário local, convertido em UTC no IPC. A posição de cada registro segue a ordem cronológica, com distância visual uniforme para preservar a legibilidade. Cada sessão aparece no dia em que começou.

A consulta combina eventos e sessões com filtros parametrizados. Aceita intervalos de até 32 dias e páginas de até 100 registros. O cursor ordena por horário, tipo de registro e ID, inclusive quando vários registros têm o mesmo horário. A resposta usa os campos necessários para os detalhes e omite o JSON de metadados. A interface usa o fuso local e calcula a duração das sessões encerradas.

O painel **Privacidade** reúne o aceite, o estado de cada coletor, as pastas autorizadas, a identidade local, as contagens, a retenção, as exclusões e a limpeza confirmada. O evento Tauri `memory:changed` sinaliza quando atualizar o estado, o histórico e as contagens. A interface agrupa notificações por 500 ms quando está visível. A indicação **Em utilização** mostra o tempo confirmado mais recente. Os detalhes de arquivo consultam o caminho apenas ao abrir o registro, e sinalizam quando o arquivo está ausente ou a localização perdeu a autorização.

## Sprint 1 · Projetos, contextos e continuidade

- **Contextos** é a visualização inicial. A Memória também oferece **Timeline**, com opção de **Lista**, e **Resumo**. A pesquisa combina termos, categoria, projeto e o dia selecionado ou os 30 dias terminados nessa data. O resumo usa todos os registros correspondentes no banco local.
- Em **Gerenciar projetos**, selecione uma pasta na janela nativa e edite seu nome. A autorização de projeto é separada das pastas do coletor de arquivos. Para ver alterações de arquivos de um projeto, ligue o histórico de uma pasta que o inclua em **Fontes e privacidade → Pastas**. O projeto autorizado mais específico recebe a relação com cada arquivo. O identificador do projeto continua estável se ele for revogado e autorizado novamente.
- A leitura Git exige consentimento por projeto e usa o Git de instalações convencionais do Windows ou macOS. Uma subpasta é identificada como parte do repositório. Para consultar o Git, autorize a raiz. Worktrees vinculadas usam os metadados locais validados da árvore principal. A leitura tem tempo e saída limitados e usa comandos sem gravação nem busca remota. O estado de alterações Git conta arquivos no índice. O histórico mostra alterações em arquivos observados pelo coletor separadamente.
- A primeira leitura define uma referência inicial. As leituras seguintes registram mudanças de branch e commits novos para o observador quando a referência avança no histórico consultado. Um commit identificado pode ter chegado por outra pessoa ou por sincronização Git externa. Mudanças de referência que extrapolam a janela de 50 commits aparecem como mudanças de referência. **Consultar Git** lê os 50 commits mais recentes da referência atual sob demanda.
- Mensagens de commit exigem outra escolha explícita. O Memory limita o assunto a 160 caracteres e omite assuntos que sinalizem credenciais em formatos conhecidos. Revogar o projeto ou desligar a opção remove os assuntos armazenados. Os registros originais de atividade continuam disponíveis conforme a política de retenção.
- Os contextos mantêm os registros originais. Evidências diretas do mesmo projeto e dispositivo agrupam-se com um intervalo máximo de 20 minutos. Uma sessão de aplicativo pode ser sugerida se estiver a até oito minutos de um único grupo com evidências. Em páginas incompletas, a sugestão exige cobertura da janela anterior. Sessões consecutivas do mesmo aplicativo podem agrupar-se com até dois minutos de intervalo. O cartão mostra a origem da associação e os registros podem ser expandidos.
- **Continuar de onde parei** usa os últimos 30 dias de histórico. Ações de projeto recebem um identificador, revalidam a pasta autorizada e permitem abrir a pasta ou o Visual Studio Code quando o usuário o configurar naquele projeto. Revelar um arquivo exige a autorização de pasta de origem e um caminho existente e revalidado.
- A migração SQLite v3 preserva o banco local e adiciona projetos e detalhes Git. Busca e estatísticas são consultas locais. O serviço continua respeitando a pausa, exclusões, revogações e a retenção de eventos.

Validação da sprint no Windows x64 executada com o build frontend, as suítes TypeScript e Rust, repositórios Git de teste e a interface Chromium com IPC simulado. A aprovação no WebView nativo do aplicativo instalado e a validação no macOS Apple Silicon estão pendentes.

## M1.1 · Visão Geral e SyncMind 3D

A **Visão Geral** centraliza o SyncMind e a busca dos últimos 30 dias. **Explorar por categoria** reúne Arquivos, Projetos, Aplicativos, Atividades, Dispositivos e Jogos. Projetos abre o gerenciamento de pastas autorizadas. Dispositivos e Jogos abrem seus painéis do SYNC. **Continue de onde parou** destaca os itens mais recentes e revela as ações de projeto ou arquivo quando o usuário expande o item. **Fontes e privacidade** continua no cabeçalho.

**Explorar** usa os contextos e filtros existentes. **Timeline** mantém a linha horizontal e a opção **Lista**. **Insights** consulta o resumo existente. Os filamentos e as partículas usam um relógio independente do histórico local.

O SyncMind usa WebGL e uma malha procedural com duas superfícies corticais, cerebelo e tronco. Perspectiva, teste de profundidade, filamentos sobre a superfície e iluminação translúcida compõem a cena. O agendador de quadros compartilhado preserva a fase ao alternar de aba ou pausar a janela. O modo Econômico usa uma malha mais leve, menos partículas, menor resolução e meta de 30 quadros por segundo. Os modos Reduzido e Desligado exibem um quadro estático. Uma imagem WebP da própria cena mantém a composição disponível em caso de perda ou indisponibilidade do WebGL.

O refinamento foi conferido no Chromium do Windows com IPC simulado em 760×540, 980×660, 1160×760, 1440×900 e 1920×1080. O teste cobriu busca, abertura de categorias pelo teclado, privacidade, ações de retomada, Timeline, Lista, cadastro, estado sem registros, preservação de foco durante atualização do histórico, animação com janela oculta, modos Econômico e Reduzido e recuperação do WebGL. TypeScript, bundle e os 25 testes do frontend passaram. A aprovação visual e a medição de desempenho no WebView2 do Windows e no WKWebView do macOS ainda estão pendentes.

## M2 · Mapa da memória

- **Visão Geral** abre o mapa pelo SyncMind ou pelo atalho. O menu lateral mantém a navegação do aplicativo. A busca da Memória pode receber foco com **Ctrl+K** ou **Cmd+K** quando o módulo está aberto.
- **Mapa** usa SVG para filamentos e botões HTML para os nós. A exploração começa pelas categorias, abre em ramos de até quatro nós por página e oferece uma lista com o mesmo conteúdo. O painel contextual reutiliza localizações e ações autorizadas. As conexões distinguem categoria, evidência direta, sugestão temporal e registro original.
- **Fontes do mapa** incluem projetos autorizados, consultas de histórico dos últimos 30 dias, leitura Git sob demanda, identidade da instalação, cadastros em Dispositivos e catálogo da Biblioteca. As ramificações de histórico usam a primeira página de cada consulta. A busca completa e as páginas adicionais continuam em **Explorar**. Cadastros de dispositivos representam configuração e identidade, com presença remota indisponível nesta etapa.
- **Timeline** oferece Momentos e Atividades em linha horizontal ou lista. Os Momentos usam os agrupamentos existentes. **Explorar** apresenta resultados por categoria, contexto e abertura do registro no mapa. **Insights** compara períodos usando os resumos existentes. A busca, a Timeline e os Insights guardam seus próprios filtros. **Fontes e privacidade** organiza o consentimento e as pastas por fonte, com pausa, retenção, exclusões e histórico no mesmo painel.

Validação no Chromium do Windows com IPC simulado em 760×540, 980×660, 1160×760, 1440×900 e 1920×1080. Foram exercitados os seis ramos, seleção e retorno, lista, busca, detalhes, ações por identificador, comparação de períodos, scroll após atualização, teclado, modos Econômico e Reduzido, pausa da janela, estado sem registros, cadastro e consentimento. O bundle, o TypeScript e 27 testes de lógica passaram. Maximização nativa, WebView2 e WKWebView ainda precisam de teste. A aprovação visual depende da avaliação do usuário.

O ponto de retomada para M3 é validar a experiência nos WebViews instalados e tratar a política de atualização das consultas com os eventos dos coletores reais. O mapa pode passar a consumir relações nativas mais abrangentes quando estiverem disponíveis.

## Experiência espacial unificada

A navegação do módulo ficou em **Visão Geral**, **Timeline** e **Insights**. Na Visão Geral, o mesmo SyncMind 3D dá origem aos filamentos e se desloca conforme a categoria escolhida. **Visualizar lista** oferece os mesmos ramos em uma lista. **Ver contextos** e **Ctrl+K** ou **Cmd+K** dão acesso às consultas existentes, com filtros, período e contexto na tela principal.

Projetos, arquivos e atividades recentes abrem no mesmo painel contextual usado pelos ramos. Ao abrir um resultado, o mapa procura o registro pelo tipo e pelo identificador. Caso ele esteja fora do recorte carregado, o painel exibe o registro dentro da categoria correspondente. Fechar o detalhe volta ao ramo anterior e devolve o foco ao controle de origem quando ele permanece visível. Novos eventos entram no mapa ao voltar à composição inicial. Revisões explícitas de projetos ou do histórico ainda invalidam a consulta. Os contratos IPC seguem a M2.

TypeScript, build Vite e 28 testes passaram. A verificação no Chromium do Windows com IPC simulado cobriu cinco dimensões entre 760×540 e 1920×1080, foco, busca, retomada, estado sem registros, atualização durante exploração, Timeline, Insights e pausa do Canvas. A conferência visual no WebView2 e no WKWebView segue pendente.

## Núcleo funcional (M3–M5)

### Fontes e estabilidade

Em **Fontes e privacidade**, cada fonte exige aceite próprio. Para arquivos preexistentes, use o seletor nativo e escolha uma pasta específica, como Documentos ou uma pasta de projeto. A autorização do histórico de alterações, dos Downloads ou do Git continua com seu próprio escopo.

| Fonte | Dados disponíveis |
| --- | --- |
| Pastas selecionadas | Nome, extensão, formato, tamanho, datas, localização relativa e disponibilidade. Uma pasta de projeto validada pode dar contexto ao arquivo. |
| Aplicativos instalados | Registros de instalação no Windows e nomes de bundles nas pastas convencionais no macOS. O inventário é parcial. Sessões ficam no histórico de uso. |
| Este computador | UUID da instalação, nome e sistema, arquitetura, CPU, núcleos lógicos disponíveis, RAM total e dados de armazenamento conforme a plataforma. |
| Biblioteca do SYNC | Nome, identificador, launcher e origem. Jogos cadastrados e identificados ficam distintos. |

A coleta continua em segundo plano. A tela agrupa notificações rotineiras do histórico em até 20 segundos com a janela visível. O botão **Atualizar memória** consulta o estado atual e o histórico sob demanda. Expansão e seleção do mapa e posição da Timeline são preservadas em atualizações de rotina. Revogação e exclusões invalidam a projeção imediatamente.

### Indexação e privacidade

`personal_index/worker.rs` roda separado dos coletores e do Git. O SQLite recebe lotes de até 48 entradas. Cada varredura tem limites de 50 mil entradas por pasta, 150 mil itens visitados e profundidade 32. O observador nativo agrupa eventos de arquivo a cada 12 segundos e enfileira uma reconciliação limitada em mudanças de diretório ou perda de eventos. Aplicativos, hardware e jogos têm atualização manual após a primeira leitura. Uma geração da fonte bloqueia lotes antigos após pausa, cancelamento ou revogação.

O scanner trabalha com atributos e valida confinamento, exclusões e caminhos novamente ao disponibilizar ações. Links simbólicos, junctions, arquivos com múltiplos links, credenciais conhecidas, perfis e dependências ficam fora do índice. Identidades nativas permitem acompanhar renomes detectáveis dentro da mesma fonte. Para localizar um resultado, o IPC recebe seu UUID e revalida o arquivo e sua identidade. O SQLite guarda metadados autorizados localmente, sob as permissões do usuário do sistema.

Pausar ou cancelar preserva os metadados já coletados. Revogar uma fonte apaga suas entradas e os vínculos derivados, sem afetar os arquivos originais. A retenção escolhida em Privacidade controla o histórico. O índice mantém itens disponíveis enquanto a fonte estiver autorizada e descarta entradas marcadas como ausentes depois de 30 dias ou ao ultrapassar as 2 mil ausências mais recentes, na próxima atualização dessa fonte.

Com 100 mil arquivos sintéticos em SSD, num MacBook M1, a primeira leitura levou 21,6 s, a busca, de 0,04 a 0,09 s, e um arquivo alterado, 0,06 s. O banco ficou com 112 MiB. Uma pasta que chega inteira é lida sozinha até 512 itens. Depois de um excesso de avisos do sistema, a releitura completa espera pelo menos dois minutos.

Limitação conhecida: se o SYNC abrir com o relógio do computador muito adiantado, a retenção entende que os registros venceram e os apaga antes da hora.

### Git, contextos e pesquisa

O Git roda somente nos projetos autorizados. O primeiro retrato estabelece uma linha de base silenciosa. **Consultar novamente** atualiza a observação salva quando a coleta está ativa. A leitura valida o HEAD antes e depois das consultas, informa estados como Git ausente, repositório sem commits, HEAD separado ou metadados inacessíveis, e registra apenas observações novas no histórico. A contagem de alterações locais cobre arquivos preparados no índice do Git. A leitura de assuntos dos commits exige autorização separada.

O Neural Map obtém ramos sob demanda. A relação fonte–entidade tem evidência no aceite. Projeto–arquivo usa pertencimento à pasta autorizada. Os ramos Git usam referências e commits retornados pelo Git. Sessões, alterações e contextos partem de registros existentes da instalação. Proximidade de tempo só sugere uma associação quando há evidência no mesmo dispositivo. Alternâncias próximas entre aplicativos isolados podem virar um único momento sem atribuição a projeto.

A Pesquisa consulta índice, projetos autorizados e histórico no mesmo painel. O índice pesquisa nomes, extensões e origem, com prioridade para nome exato, prefixos e recência, e usa paginação. A consulta fica em SQL parametrizado. FTS5 foi adiado após medir a consulta no conjunto sintético desta rodada. O filtro de período afeta o histórico. A Timeline trabalha com momentos dos registros coletados. Insights recorta a duração de sessões ao intervalo selecionado. **Continue de onde parou** prioriza projetos, arquivos com atividade e observações Git, com ações já validadas para revelar arquivos e abrir projetos.

### Checkpoints e retomada

| Etapa | Implementação | Verificação |
| --- | --- | --- |
| A · Git e estabilidade | `project_git.rs`, `project_service.rs`, `Memory.tsx` | Git real em repositório temporário e testes de deduplicação. |
| B · Índice e fontes | `schema_v4.sql`, `personal_index/`, `MemoryIndexSources.tsx` | Aceite, pesquisa sem acentos, renomeação, cancelamento, revogação e paginação em Windows com dados sintéticos. |
| C · Relações e recuperação | `history_rows.sql`, `insights.rs`, `contexts.ts`, `neuralMapData.ts`, `MemoryIndexResults.tsx` | Testes de contexto, separação por dispositivo e preservação do registro original. |
| D · Consolidação | `docs/memory.md` e `docs/architecture.md` | TypeScript/Vite, 48 testes Rust e 29 testes JavaScript. Em Windows, 2 mil arquivos sintéticos foram lidos em 2,7–3,4 s e a primeira página em cerca de 30 ms. |

No Chrome, um teste com IPC simulado passou por aceite, progresso, busca, localização por ID, atualização manual, revogação e nova consulta Git.

Próxima ação de validação nativa: no Windows e em um Mac, autorizar uma pasta de teste, observar progresso, renomear um arquivo e revogar a fonte. Conferir inventário, hardware e Git com os dados reais de cada máquina. Ainda faltam cobertura nativa no macOS e medições com árvores muito grandes, suspensão do sistema e aplicativos fora das fontes convencionais. O inventário atual omite GPU e dados indisponíveis. A Timeline inclui sessões que atravessam o início do período e preserva o horário original do registro. Insights contabiliza apenas a duração dentro do período.

## Final Edition

### Git, fontes e dados locais

- **Git.** A busca do Git usa instalações convencionais e PATH com entradas absolutas. A descoberta confirma a propriedade do repositório pelo próprio Git antes da consulta explícita. O projeto pode apontar para a raiz, worktree vinculado ou submódulo convencional dentro do escopo. As leituras têm limites de tempo e bytes, com paginadores, fsmonitor, diff externo, textconv, travas opcionais e protocolos remotos desativados. A verificação de HEAD e branch descarta uma leitura inconsistente quando a referência muda.
- **Árvore de trabalho.** As contagens seguem o `git status --untracked-files=all`, e os testes comparam os dois. As renomeações usam a mesma semelhança do Git. A lista de exclusões global da pessoa vale, e as demais opções globais continuam de fora. O SYNC verifica os arquivos rastreados por tipo, permissão, tamanho e data de modificação, sem ler o conteúdo nem executar filtros. Um arquivo com o mesmo tamanho e outra data fica como **a confirmar**, porque só o conteúdo diria se mudou. Submódulos ativos, arquivos inacessíveis e repositórios acima de cerca de 250 mil arquivos ou de 6 segundos de leitura aparecem como **Leitura parcial**, com o motivo. A divergência usa a referência upstream disponível localmente.
- **Observações.** O painel distingue a última consulta, a última leitura do Git bem-sucedida e a referência atual. Um primeiro retrato estabelece a linha de base. Mudanças posteriores na branch, referência e contagens observadas podem aparecer na Timeline. Mensagens de commit têm consentimento próprio. Revogar preserva o histórico por padrão e oferece exclusão explícita dos registros Git daquele projeto.
- **Índice.** Reconcilia conteúdo autorizado após ficar fechado e tenta novamente pastas indisponíveis. Um observador continua agrupando mudanças incrementais em janelas de 12 segundos. Pausar, cancelar e revogar invalidam a geração de trabalho. A busca ordena por nome, prefixo, termos de metadados e recência. O banco guarda identificadores e revisões para detectar mudanças, com categorias como PDF, documento, imagem, áudio, vídeo, código, planilha, apresentação e arquivo compactado.
- **Inventário.** No Windows, registros de instalação do usuário e do sistema nas visões de 32 e 64 bits incluem versão e fabricante quando informados. Registros App Paths aparecem com origem própria. No Mac, pastas convencionais usam o nome, identificador e versão do bundle. Executáveis portáteis, parte dos pacotes Windows e apps fora das pastas convencionais podem ficar de fora.
- **Hardware.** Windows consulta DXGI, RAM instalada, utilizável e disponível, núcleos físicos e lógicos e volumes fixos. macOS usa Metal para as GPUs e informa memória unificada quando confirmada, além de sistema, CPU, RAM total e o volume da pasta do usuário. A coleta é autorizada e atualizada sob demanda. Identificadores de hardware, número de série e VRAM estimada ficam fora dos contratos.
- **Timeline, Insights e continuidade.** A Timeline diferencia agrupamentos temporais e contextos com evidência de projeto, preservando os registros individuais. Insights mostra fontes com dados parciais, indisponíveis ou antigos e alterações locais detectadas recentemente. O contexto de retomada carrega projeto, origem, horário, evidências e ações permitidas. O Neural Map consulta o ramo selecionado sob demanda.

### Migração, privacidade e preparação para Connect

O esquema v5 preserva histórico, IDs e permissões da v4, acrescenta diagnóstico Git, agenda de reconciliação e campos de busca e revisão. Indexações antigas continuam encontráveis e recebem a classificação nova conforme a respectiva fonte é atualizada. O SQLite usa as permissões locais do aplicativo e armazena os metadados sem criptografia em repouso.

As operações usam IDs, limites e autorização em Rust. A revogação remove as entradas da fonte e invalida resultados e relações derivados. Ações de arquivo revalidam a identidade e o caminho. No Windows, a comparação do caminho usa o destino final do handle. A proteção padrão veda links e junctions e exclui nomes e diretórios sensíveis reconhecíveis. A escolha granular da pasta continua indispensável, pois os nomes dos arquivos não identificam todos os dados sensíveis.

Um eventual Connect pode identificar uma entidade pelo par UUID da instalação e ID da entidade. Revisão, data de observação, evidências e fonte autorizada ajudam a resolver atualizações dentro da origem. A revogação continua local. O futuro contrato remoto precisará registrar explicitamente remoções e revogações, além de autenticação, pareamento e consentimento de compartilhamento. As consultas tipadas de pesquisa e detalhe são a base para o Assistant.

### Checkpoints de aprovação

| Etapa | Pontos implementados | Evidência e continuação |
| --- | --- | --- |
| A · Git | `project_git/`, `project_service.rs`, `MemoryProjects.tsx` | Repositórios temporários com árvore limpa, staged, unstaged, não rastreados, exclusão, renomeação e worktree destacado. Conferir Git da instalação distribuída em cada máquina. |
| B · Índice | `personal_index/`, `schema_v5.sql`, Fontes e privacidade | Testes Windows de reabertura, revogação, busca e paginação. DXGI detectou dois adaptadores e Win32 enumerou três volumes fixos no ambiente de teste. Validar Metal e metadados de bundles no Mac. |
| C · Contexto | `contexts.ts`, `insights.rs`, Neural Map | Agrupamento sem duplicatas e período atravessado com registros preservados. |
| D · Privacidade | `commands.rs`, `collectors/filesystem.rs`, `db.rs` | Caminhos revalidados por ID, transações de revogação e migração de banco isolado. |
| E · Desempenho | Trabalhadores e janela de 20 s preservada | Consultas do mapa sob demanda, atualizações rotineiras suspensas com a janela oculta e busca pela chave nativa na reconciliação. |
| F · Contratos | Entidades, relações e retomada | Origem verificável e revisões locais. A comunicação entre máquinas depende das etapas futuras. |
| G · Candidato | Validação de código e roteiro abaixo | 53 testes Rust, 30 JavaScript, TypeScript, Vite e verificação do diff. |

Em Windows x64, a execução Rust em banco e diretórios temporários mediu 2,15 s para indexar 2.000 arquivos e 11,22 s para 10.000. Consultas pela primeira página levaram 12 e 62 ms. Antes da correção do plano SQL, a indexação de 10.000 demorava cerca de 78,5 s no mesmo ambiente. São amostras do trabalhador Rust, sem representar CPU, memória ou bateria do app instalado.

A interface em Chrome com IPC simulado passou por aceite de pasta, progresso, pesquisa, localização por ID, revogação e Git. Uma cópia de desenvolvimento isolada no WebView2 usou IPC real para abrir a Memória, consultar SQLite v5, autorizar o hardware, pesquisar e detalhar a entidade local, consultar Insights e revogar a fonte. A aprovação do instalador, da atualização, do uso offline e após suspensão, e a execução no macOS Apple Silicon continuam pendentes.

### Checklist da futura 0.2.0

1. Em Windows e Apple Silicon, iniciar pelo checkout e repetir em um instalador de teste. Validar abertura, minimizar e bandeja, restauração, movimento reduzido, suspensão e execução offline.
2. Autorizar pasta pequena, projeto de teste, Git, aplicativos, computador e Biblioteca. Buscar um PDF antigo e renomeá-lo. Conferir CPU, RAM, armazenamento e GPU, buscar um app e um jogo e verificar as origens.
3. Em um projeto de teste, preparar um arquivo, editar outro e observar um novo commit. Conferir Git, relações do projeto, Timeline, comparação de Insights e **Continue de onde parou**.
4. Revogar a pasta, repetir a busca e a ação de revelar, reabrir o app e confirmar a persistência das outras autorizações. Confirmar o comportamento da migração da última versão distribuída.
5. Após aprovação, alinhar `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` e `src-tauri/tauri.conf.json` com a versão e a futura tag. Validar atualização a partir da versão instalada, assinatura do Windows e assinatura/notarização do macOS pelo fluxo do projeto.

## Continuidade e atualizações

- **Insights** abre com **Para continuar**. `pendingProjects` traz até cinco projetos cuja última leitura do Git, feita há até 10 minutos, tem mudanças locais ou commits por enviar. A tela mostra **Leitura parcial** quando o Git não respondeu por inteiro. Nada ali executa comandos: o clique abre o projeto no mapa, a busca com o mesmo período ou **Fontes e privacidade**.
- A busca no histórico usa a mesma normalização do índice, em `personal_index::fold`.
- `keepContextIds` mantém a identidade de um contexto que ganha registros. Assim, ele continua aberto, selecionado e com foco depois de uma atualização.
- `useSteadyScroll` segura a altura do item visível quando entram registros acima dele. Só age onde o navegador não tem `overflow-anchor`, como no WKWebView.
- **Continue de onde parou** guarda a lista nova até o cursor e o foco saírem dela. Uma revogação ou exclusão continua valendo na hora.
- Uma consulta que falha mantém na tela o último resumo e mostra o erro ao lado.

## Validação local

Os registros de outros computadores são sincronizados pelo Connect sem outro índice. A pesquisa unificada aceita as cópias provenientes da LAN ou da rede privada autorizada, com indicação da origem e do horário de sincronização. O arquivo solicitado depende de autorização e confirmação no destino. [Memory pelo SYNC Anywhere](anywhere.md)

A partir da raiz do projeto, execute os comandos abaixo no macOS Apple Silicon e no Windows x64.

| Comando | Resultado esperado |
| --- | --- |
| `cargo check --locked --manifest-path src-tauri/Cargo.toml` | Confere a compilação nativa com o `Cargo.lock` existente e baixa dependências ausentes, se necessário. |
| `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib` | Executa os testes do backend, incluindo lógica simulada e o observador nativo em pasta temporária. |
| `npm run build` e `npm test` | Validam o build e os testes do frontend. |
| `npm run desktop` | Abre o SYNC a partir do código deste checkout. |

1. Em **Memória › Privacidade**, ative o Memory e confirme que os coletores ainda exigem consentimento individual. Ative somente **Aplicativos**. Alterne entre dois aplicativos por alguns segundos e confira os registros e a indicação de uso. Bloqueie a sessão, suspenda e teste mais de 5 minutos sem interação. Confira se o intervalo ocioso ficou fora da duração.
2. Use uma pasta de teste nova dentro da pasta pessoal. Em **Pastas**, ligue o histórico da primeira. Use a pasta Downloads do sistema como segunda. Crie, edite, renomeie, mova e apague um `.txt` dentro da primeira. Na segunda, crie um arquivo final e depois simule um temporário `.crdownload` que ganha o nome final. Confira Timeline, Lista e detalhes. Alguns sistemas reportam somente uma alteração genérica para a renomeação.
3. Com as pastas de teste, minimize o app e repita uma alteração. Feche a janela pelo botão do macOS ou com Alt+F4 no Windows, o que também minimiza, e repita. Pause a coleta, revogue uma pasta e confira se as novas alterações ficam fora do histórico. Saia pelo menu da bandeja e verifique o histórico após reabrir. Repita com a rede desconectada. Use uma instalação de teste para exercitar **Limpar histórico** sem afetar registros que queira conservar.

Linux e a prévia web ficam sem coleta nativa. A matriz inicial cobre macOS Apple Silicon e Windows x64. Consulte o estado em **Privacidade** quando o sistema limitar o acesso a uma sessão ou pasta.

## Correção da Timeline, 30/12/2026

- **Largura.** Desde a 0.7.0, em janelas largas, a Timeline e a Lista ficavam na primeira das três colunas do módulo. Os filhos de `.memory-steady`, que usa `display: contents`, agora ocupam a grade inteira.
- **Roda do mouse.** Sobre a Timeline, a roda não andava para o lado e prendia a página. Agora percorre os registros, conforme o [Motion System](motion-system.md).
- **Validação.** Chrome no macOS, com dados simulados. Momentos e Atividades, com 40 registros, em 760×540, 900×600, 1160×760 e 1440×900. Roda do mouse, **Carregar mais registros** e Lista em 760×540 e 1160×760. Um e três registros em 1160×760. Faltam o WebView2 no Windows, com um mouse comum, e o aplicativo no macOS, com o trackpad.
