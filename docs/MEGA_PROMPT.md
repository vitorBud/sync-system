# SYNC System: implementação completa, da 0.2.3 até a base da 1.0

Você vai implementar todas as melhorias e funcionalidades que faltam no SYNC System, uma etapa de cada vez, na ordem abaixo, até terminar todas. É um trabalho longo, que vai atravessar várias sessões. Seja ambicioso no acabamento: cada etapa entrega a função inteira, com backend, interface, estados vazio, de erro e offline, permissões, testes e documentação.

O SYNC é um software open source de uso real que une computadores Windows e macOS: arquivos, projetos, jogos, área de transferência, automações, IA e acesso remoto. O diferencial é a integração entre as partes. Uma função que não conversa com as outras está incompleta.

## 1. Autorizações

| Ação | Autorizado? |
| --- | --- |
| Criar a branch `feat/sync-1.0` e fazer commits locais nela | Sim |
| Adicionar dependências com licença compatível, justificadas em `docs/PROGRESSO.md` | Sim |
| Fazer push da branch, para o CI testar no macOS | Não |
| Merge na `main`, tag, release ou mudança de número de versão | Não |
| Contratar serviço, criar conta ou usar infraestrutura paga | Não |
| Desligar, despertar ou acessar um computador real durante os testes | Não |

Esta tabela vale no lugar da regra do plano mestre que pede aprovação para cada commit. Se eu mudar uma linha para "Sim", siga a tabela.

Nunca use `git reset --hard`, `git clean`, `git stash` ou checkout que descarte trabalho. Se houver alterações não commitadas ao começar, preserve-as e registre-as num commit separado antes das suas.

## 2. Como trabalhar

**Primeira sessão.** Salve este texto em `docs/MEGA_PROMPT.md`, caso ainda não exista. Crie `docs/PROGRESSO.md` com a lista das etapas e o estado de cada uma. Depois leia `AGENTS.md`, `docs/ROADMAP.md`, `docs/AUDIT-0.2.0.md` (inclusive a tabela "Acompanhamento") e `docs/architecture.md`. O `docs/MASTER_PLAN.md` tem a visão completa: consulte a seção da etapa em que estiver, sem reler tudo.

**Sessões seguintes.** Leia `docs/PROGRESSO.md`, confira `git status` e `git log`, e continue de onde parou.

**Em cada etapa:**

1. Leia o código envolvido e confirme o que já existe. O código vale mais que qualquer documento, inclusive este.
2. Escreva em `docs/PROGRESSO.md` um plano curto: arquivos, migrações, contratos e testes.
3. Implemente em partes que compilam. Faça commits pequenos, em Conventional Commits, em português.
4. Rode as verificações da seção 7 e corrija o que falhar.
5. Revise o próprio diff procurando perda de dados, falha de permissão, vazamento de dado sensível e regressão.
6. Atualize a documentação, o `CHANGELOG.md` (em "Não publicado"), o `docs/ROADMAP.md` e o `docs/PROGRESSO.md`.
7. Mostre um resumo curto e siga para a próxima etapa sem esperar por mim.

**Decisões.** Quando houver mais de um caminho razoável, escolha, anote o motivo em "Decisões" no `docs/PROGRESSO.md` e continue. Pare e pergunte somente se o próximo passo apagar dados meus, exigir algo marcado "Não" na seção 1, enfraquecer uma garantia de segurança existente ou depender de uma informação que só eu tenho. Nesse caso, siga com o que não depende da resposta.

**Teste físico pendente não bloqueia.** Você não tem acesso aos outros computadores. Escreva o roteiro em `docs/VALIDACAO.md` e siga em frente. Uma função assim fica como "implementada, validação física pendente", nunca como "validada".

**Bloqueio técnico.** Se uma parte não funcionar depois de três abordagens diferentes, deixe-a desligada, com o projeto compilando, registre o que tentou e avance.

**Contexto.** Mantenha `docs/PROGRESSO.md` atualizado durante a etapa, e não só no fim: feito, falta, arquivos em edição, comando para retomar. Se o contexto estiver acabando, termine a parte atual, faça o commit e registre o ponto exato.

**APIs externas.** Tauri, provedores de IA, APIs de captura, WebView e plataformas de jogos mudam. Consulte a documentação oficial atual antes de usar.

## 3. Estado atual, conferido no código da 0.2.3

Stack: React 19, TypeScript, Vite, CSS próprio, Tauri 2, Rust, SQLite com `rusqlite`, `rustls` e `ring`. Não migre de tecnologia.

**Já existe. Reaproveite, não recrie:**

- Connect: descoberta na LAN, pareamento por código, TLS 1.3 mútuo com Ed25519, permissões por dispositivo, revogação.
- Memory: coletores com consentimento, Timeline, contextos, insights, Neural Map, Git, Índice pessoal.
- Busca compartilhada e transferência com aprovação e SHA-256. As duas foram validadas de Windows para macOS na LAN.
- Anywhere por rota IPv4 privada e Bridge para Wake-on-LAN, sem validação física.
- Biblioteca com Steam, Epic, Xbox, pastas e cadastro manual, no Windows.
- Automações com cinco gatilhos e quatro ações, cada regra numa linha própria.
- Central "Aguardando você", central de comandos (Ctrl+K e ⌘K), Motion System, camada de privacidade visual, início com o sistema, atualizador e CI em Windows x64 e macOS ARM64.

**Problemas abertos da auditoria:** D3, D4, D8, D9, D10, D11, D13, D14, D15, D17 e D18, a notarização do D16, e a validação física (V1).

**Outros pontos encontrados no código. Confirme cada um antes de corrigir:**

- `core/automation.rs`: `read_saved_config` descarta regras com gatilho ou ação desconhecidos, e `save` regrava o arquivo inteiro. Quem abrir uma versão anterior e salvar perde essas regras. O histórico fica só na memória, com 30 entradas.
- `connect/protocol.rs`: os tipos usam `deny_unknown_fields`, e a versão do protocolo é fixa em 1. Um campo ou operação nova quebra a conversa com um computador desatualizado, e não há negociação de capacidades.
- `connect/service.rs` tem mais de 3.400 linhas e reúne pareamento, sincronização, transferência, Bridge e rotas.
- Não há cópia de segurança dos bancos antes de uma migração, e um banco mais novo não abre numa versão anterior.
- O bundle principal do frontend passa de 500 kB.
- O repositório não tem arquivo `LICENSE`.

## 4. Regras que valem para todas as etapas

**Arquitetura**

- Connect comunica, Memory dá contexto, Assistant interpreta, Automation executa com autorização, Remote interage com dispositivos. Interface, Assistant e Automation chamam os mesmos serviços Rust.
- A regra de negócio e a checagem de permissão ficam no Rust. O frontend apenas solicita.
- Comandos IPC são específicos e tipados. Nada de comando genérico para shell, SQL ou caminho arbitrário.
- Toda migração é versionada, testada a partir da versão anterior e preserva dispositivos, histórico, pareamentos e permissões.
- Divida arquivos grandes por responsabilidade quando a etapa mexer neles. Não refatore o que não tem relação com a etapa.

**Segurança e privacidade**

- Dados locais, consentimento explícito, menor privilégio, revogação e nenhuma telemetria.
- Toda função que compartilha, captura ou envia dados começa desligada e tem permissão por dispositivo.
- Nunca registre em log chaves, tokens, conteúdo de arquivos ou área de transferência. Segredos ficam no DPAPI ou no Keychain, pelo caminho já usado em `connect/keys.rs`, e nunca chegam ao frontend.
- Valide no destino e na origem: caminhos, links simbólicos, tamanho, frequência, prazo e repetição.
- Dados sensíveis na tela usam `src/design-system/privacy` e ficam ocultos por padrão.
- Nenhuma porta é aberta para a internet automaticamente.
- Uma falha interna nunca é tratada como revogação, e "enviado" nunca é mostrado como "confirmado".

**Interface**

- Siga `docs/motion-system.md`, os tokens e os componentes existentes. Preserve a identidade aprovada na 0.2.2: azul-marinho, vidro, azul-gelo e verde-água.
- Alguém que nunca estudou redes ou programação precisa entender. Cada erro diz o que houve e qual é o próximo passo.
- Evite botões, abas, badges e textos que não ajudam uma decisão. Detalhes técnicos ficam recolhidos.
- Teclado, foco visível, leitor de tela, contraste e movimento reduzido funcionam em toda tela nova.
- O dock ganha só um item novo, **Assistente**. Clipboard, acesso remoto e armazenamento entram em **Dispositivos**. Workspace entra em **Memória**. Cada ação útil também aparece na central de comandos. As que têm efeito externo abrem a tela própria com a confirmação.
- A interface nunca trava durante trabalho em segundo plano.

## 5. Etapas

### Etapa 0. Preparação

- Rode as verificações e registre os números reais. A referência é 54 testes no frontend e 83 no Rust no Windows.
- Crie `docs/PROGRESSO.md` e `docs/VALIDACAO.md`. O segundo reúne os roteiros físicos, separados por computador: PC Gamer (Windows, cabo), Avell (Windows) e MacBook Air M1.

**Pronto quando:** a base está verde, e os dois documentos existem.

### Etapa 1. Fundação comum

As etapas seguintes dependem desta.

1. **Negociação de capacidades no Connect.** Cada par informa o que suporta. Preserve a conversa com a 0.2.3: descubra as capacidades de um modo que um computador antigo rejeite sem perder pareamento, permissões ou cópias. Uma função indisponível aparece como "Atualize o SYNC neste computador".
2. **Divisão de `connect/service.rs`** em pareamento, sincronização, transferência, Bridge, rotas e sessão, sem mudar comportamento.
3. **Cópia de segurança dos bancos** antes de cada migração, pela API de backup do SQLite, com número limitado de cópias, verificação de integridade e caminho de restauração explicado na tela de erro.
4. **Núcleo de ações.** Um registro único em Rust de consultas e ações, com esquema de entrada, nível de risco (consulta, ação reversível, ação sensível), permissão exigida, confirmação, cancelamento, resultado estruturado e auditoria local. Interface, Automation e Assistant usam esse registro. Comece pelas ações que já existem.
5. **Barramento de eventos interno**, tipado: presença, rede, arquivo indexado, transferência, jogo e aplicativo. As automações usam eventos em vez de consultas repetidas.
6. **Notificações nativas** com preferência por categoria e sem dado sensível no texto.
7. **Dados preservados nas automações.** Regras desconhecidas ficam guardadas e desativadas, nunca apagadas.

**Pronto quando:** existe teste de um par 0.2.3 simulado com um par novo, de migração com restauração e de regra desconhecida que sobrevive ao salvamento.

### Etapa 2. Concluir a 0.2: Anywhere, Bridge e estabilidade

1. **Anywhere simples (D4, D9, D10).** Assistente em poucos passos: detecta endereços privados e de VPN, sugere porta livre, troca as rotas entre pares já conectados na LAN com confirmação nos dois lados e testa a rota com uma resposta clara. Uma VPN nunca é tratada como LAN nem permite pareamento novo. A porta da LAN fica estável entre reinícios, com alternativa se estiver ocupada.
2. **Bridge de ponta a ponta (D3, D11).** Se o despertar foi enviado e o SYNC do destino ainda não respondeu, ofereça abrir o RustDesk, sem afirmar que o PC está pronto. Mostre o motivo da recusa: relógio, interface ambígua, permissão ou limite. Resolva cabo e Wi-Fi na mesma sub-rede com uma escolha salva. Avise que o Bridge para se o computador suspender, e ofereça mantê-lo acordado como opção explícita, só na tomada.
3. **Transferências (D13).** Retomada após queda, com verificação dos blocos já recebidos, revalidação do arquivo na origem e SHA-256 final. Depois disso, aumente o limite de 512 MiB com checagem de espaço. Inclua envio de pastas, fila, arrastar e soltar e nova tentativa.
4. **Identidade (D14, D15).** Se o par trocar de chave, ofereça religar ao cadastro existente após novo pareamento, sem duplicar cartão. Se a identidade do Memory for recriada, mostre o que aconteceu e um caminho de recuperação.
5. **Índice (D17, D8).** Permita pastas em outros discos fixos, com autorização explícita e as mesmas proteções. Explique cada pasta recusada ou ignorada. Exporte só o que mudou.
6. **Uma única autorização de pasta.** Hoje o histórico e o Índice pessoal pedem pastas separadas. Mostre uma lista só, com o que cada pasta permite: histórico, busca neste computador e compartilhamento. Migre as escolhas atuais sem ampliar nenhuma permissão.
7. **Vida em segundo plano.** Eventos nativos de suspensão, retomada, bloqueio e troca de rede nos dois sistemas. Confirme o comportamento de fechar a janela e a bandeja, e alinhe a documentação.
8. **Medição (D18).** Diagnóstico local de CPU, memória, tamanho dos bancos e tempo de sincronização, com exportação que oculta dados sensíveis. Defina limites de crescimento e compactação.
9. **Memória mais útil.** Priorize contextos, continuidade, busca e insights com ação. Atualizações não mudam foco, rolagem ou seleção. Preserve a Timeline e o Neural Map.
10. **Git.** Compare com `git status` em testes: staged, unstaged, não rastreados, renomeações, branch, divergência e repositório grande. Informe quando o resultado for parcial.
11. **Configuração inicial guiada:** nome e tipo do computador, Connect, pareamento, pastas e início com o sistema. Cada passo pode ser pulado.

**Pronto quando:** nenhum P1 da auditoria está aberto no código, e `docs/VALIDACAO.md` cobre LAN, hotspot, suspensão, Bridge, atualização e revogação.

### Etapa 3. Assistente (0.3)

Um assistente nativo ligado aos dados do SYNC, e não uma página de chat embutida.

1. **Conversa:** histórico local pesquisável, streaming, Markdown e código com renderização segura (sem HTML bruto nem carregamento remoto), cancelar, tentar de novo, renomear e apagar.
2. **Provedores** atrás de uma interface comum em Rust, nesta ordem:
   - Ollama local, com detecção, escolha do modelo e aviso quando ele não suporta ferramentas.
   - API da Anthropic com chave do usuário. Modelo padrão `claude-opus-5-6`, com lista obtida pela API de modelos. Avalie o SDK oficial para Rust: o crate `anthropic` a partir da 0.1.0, em beta (as 0.0.x são de outro autor). Devolva os blocos de raciocínio sem alteração e mantenha o histórico apenas por acréscimo.
   - API da OpenAI com chave do usuário.
   - Codex instalado, pelo `codex app-server` via stdio, com o login do próprio Codex.
   - Claude Code instalado: leia antes `https://code.claude.com/docs/en/legal-and-compliance`. A Anthropic não permite que apps de terceiros ofereçam login do Claude.ai nem usem credenciais de planos em nome do usuário. Implemente apenas se o uso for claramente permitido. Caso contrário, documente e deixe de fora.
   - Codex e Claude Code são agentes com ferramentas próprias. Só ofereça um deles se for possível impedir shell, escrita e leitura fora das ferramentas do SYNC. Se não for, deixe de fora e registre.
   - Nunca extraia tokens, leia sessões de navegador ou trate uma assinatura de chat como acesso à API.
3. **Ferramentas de consulta,** pelo núcleo de ações: `list_devices`, `get_device_status`, `search_memory`, `get_recent_context`, `get_project_status`, `get_project_time`, `list_uncommitted_projects`, `get_transfer_status`, `search_games`.
4. **Ferramentas de ação,** sempre com cartão de confirmação que mostra alvo e efeito: `request_file`, `request_wake`, `open_remote_access`, `launch_game`, `propose_automation`. O modelo não confirma por si, e o Rust exige uma aprovação única, ligada àquela chamada e com prazo.
5. **Consentimento por provedor externo:** quais categorias podem sair do computador, prévia do que será enviado e aviso sobre a retenção informada pelo provedor. Sem consentimento, só o provedor local funciona. Os dados compartilhados por outro computador só vão a um provedor externo se o dono permitir.
6. **Conteúdo não confiável:** nomes de arquivos, metadados e resultados chegam ao modelo marcados como dados. Teste injeção de instruções por nome de arquivo, projeto e dispositivo.
7. **Respostas com origem:** computador, horário e se é cópia ou dado em tempo real, com atalho para abrir o item.
8. Uso de tokens visível, limite por conversa e erros claros de chave, rede e cota.

**Pronto quando:** estas perguntas funcionam com um provedor simulado nos testes: "Onde está o arquivo que baixei ontem?", "Em qual computador está meu projeto?", "O que eu fazia no PC Gamer antes de sair?", "Quais projetos têm alterações não commitadas?", "Quanto tempo trabalhei neste projeto na semana?", "Peça esse arquivo para o MacBook" e "Ligue meu PC Gamer".

### Etapa 4. Automações (0.4)

1. **Gatilhos:** horário com dias da semana, dispositivo disponível ou ausente, rede conhecida, arquivo novo em pasta autorizada, aplicativo ou jogo aberto e fechado, transferência concluída, início do SYNC e manual.
2. **Condições:** horário, dispositivo, rede, energia, aplicativo em uso, com E e OU.
3. **Ações,** pelo núcleo de ações: despertar, abrir aplicativo, jogo ou projeto autorizado, notificar, enviar ou pedir arquivo, resumo do dia, suspender, desligar, esperar e pedir confirmação. As que dependem do sistema informam isso.
4. **Execução:** sequência, prazo por passo, nova tentativa, continuar ou parar no erro, cancelamento, limite por hora, detecção de loop e uma execução por regra.
5. **Modo de teste** que mostra o que aconteceria sem executar nada.
6. **Histórico persistente** com o resultado de cada passo e retenção configurável.
7. **Autorização por ação** em cada regra. Mudar a regra pede nova autorização das ações sensíveis.
8. **Editor visual** que evolui a sequência atual, com gatilho, condições e ações.
9. **Linguagem natural:** o Assistente monta uma proposta visual, eu reviso e ativo. Ele nunca ativa sozinho.
10. **Modelos prontos:** ligar o PC ao chegar em casa, preparar o ambiente ao abrir um jogo, resumo dos projetos no fim do dia, sugerir envio de um download.

**Pronto quando:** regras antigas migram sem perda, um loop é interrompido, e nenhuma ação sensível roda sem autorização.

### Etapa 5. Área de transferência (0.5)

1. Texto, links e imagens entre dispositivos autorizados, pelo Connect.
2. Dois modos: enviar manualmente, por atalho ou botão, e automático. Os dois começam desligados.
3. Respeite os marcadores de conteúdo oculto dos sistemas e gerenciadores de senha: `ExcludeClipboardContentFromMonitorProcessing` e `CanIncludeInClipboardHistory` no Windows, `org.nspasteboard.ConcealedType` e `org.nspasteboard.TransientType` no macOS. Bloqueie também aplicativos escolhidos por mim e padrões de segredo, como chaves privadas e tokens.
4. Prevenção de eco e loop entre três computadores, limites de tamanho, expiração, pausa rápida e revogação.
5. Histórico opcional e local, com fixar, buscar, apagar e expirar.
6. Avalie as restrições atuais do macOS à leitura da área de transferência. Reduza o consumo da verificação.

**Pronto quando:** testes simulados com três pares cobrem loop, revogação, conteúdo oculto e imagem no limite.

### Etapa 6. Connect pela internet

Remove a dependência de VPN. As rotas atuais continuam funcionando.

1. Compare em `docs/internet.md` as opções de travessia de NAT com relay auto-hospedável. Avalie `iroh` (Rust, QUIC, licença MIT ou Apache 2.0, relay próprio disponível) e ao menos uma alternativa. Considere licença, manutenção, tamanho, bateria e o que o relay consegue ver.
2. Implemente a opção escolhida como mais um transporte, abaixo da identidade, da autenticação e das permissões atuais. O relay vê apenas tráfego cifrado e nunca concede acesso.
3. Ordem das rotas: LAN, rota privada, direta pela internet, relay. Mostre a rota em uso com palavras simples.
4. Fica desligado por padrão e só vale para dispositivos já pareados. Não use um serviço público de terceiros sem me mostrar o que ele recebe e obter meu aceite na tela.
5. Entregue um relay próprio opcional com instruções para um servidor pequeno. Não contrate nem publique nada.
6. Explique o limite com clareza: um PC desligado ainda precisa de algo ligado em casa para receber o despertar. Documente como descobrir qual serviço minha Alexa usa para ligar o PC, e só integre por meio oficial.

**Pronto quando:** pareamentos existentes usam o novo transporte num teste com relay local, a revogação vale em todas as rotas, e a queda de uma rota passa para a próxima.

### Etapa 7. Acesso remoto próprio (0.6)

O RustDesk continua como opção. Não copie código dele: a licença AGPL restringe o reuso. Comece por um protótipo pequeno que meça latência e uso de CPU, e registre a decisão técnica em `docs/remote.md`.

1. **Ver:** captura autorizada na LAN. No Windows, Windows Graphics Capture ou Desktop Duplication. No macOS, ScreenCaptureKit. Exibição eficiente no WebView2 e no WKWebView, sem passar quadros por JSON.
2. **Controlar:** mouse, teclado, rolagem, atalhos e layouts diferentes. Trate a permissão de Acessibilidade no macOS e o limite do Windows com janelas elevadas e tela de login.
3. **Qualidade:** codificação por hardware com alternativa por software, adaptação à rede, resolução e taxa ajustáveis, indicador de latência.
4. **Completo:** áudio, vários monitores, tela cheia, área de transferência da etapa 5, arquivos do Connect, reconexão e uso pela internet da etapa 6.
5. **Não assistido:** opção separada, por dispositivo, com confirmação local para ativar, prazo opcional, revogação e registro de sessões.

Em toda sessão: autenticação pelo Connect, permissões separadas para ver, controlar e ouvir, indicador sempre visível no computador controlado e um botão e atalho locais que encerram na hora.

Entregue as fases em ordem. Se uma delas não ficar estável, deixe-a como "Experimental", desligada, e siga para a etapa 8.

**Pronto quando:** ver e controlar funcionam entre duas instâncias, testes cobrem recusa, revogação e encerramento local, e a exigência de permissões nativas está explicada na tela.

### Etapa 8. Armazenamento (0.7)

1. Análise por disco e pasta autorizada: categorias, arquivos grandes, duplicados, downloads e instaladores antigos, caches reconhecidos, projetos esquecidos e jogos. Progresso, pausa e cancelamento.
2. Duplicados por tamanho, amostra e hash completo. Trate links físicos, clones do APFS e arquivos que existem só na nuvem, sem baixá-los.
3. Mapa visual do uso, histórico de crescimento e estimativa de espaço recuperável.
4. Três grupos: candidatos à limpeza, precisam de revisão e não remover. Cada item mostra a evidência.
5. Limpeza com prévia, confirmação, nova verificação do arquivo e envio à Lixeira. Nunca exclusão definitiva nem arquivos do sistema.
6. Visão de todos os computadores pelo Connect, somente leitura, com permissão própria. A limpeza é sempre local.
7. O Assistente explica os resultados e não apaga nada.

**Pronto quando:** testes provam que um arquivo alterado após a análise não é removido e que caminhos protegidos são recusados.

### Etapa 9. Workspace (0.8)

1. **Workspace:** projeto, pastas, arquivos, aplicativos, links e último contexto, com equivalência de caminhos entre Windows e macOS.
2. **Continuar aqui:** ao abrir o SYNC em outro computador, mostre o que eu fazia, a branch, as alterações pendentes e o que falta para continuar.
3. **Reabrir a sessão:** editor, pasta e aplicativos autorizados. Comece pelo VS Code. Nunca execute comandos vindos de outro computador.
4. **Git:** compare branch e commits entre computadores e avise sobre trabalho não enviado. Ações como buscar ou enviar exigem confirmação. O histórico `.git` nunca é sincronizado como arquivo comum.
5. **Sincronização seletiva de pastas,** em um ou dois sentidos, com prévia da primeira execução, histórico, pausa e limites.
6. **Conflitos:** as duas versões ficam guardadas, e eu escolho. Exclusões recebidas vão para uma área recuperável. Exclusão em massa pausa e pede confirmação.
7. Trate maiúsculas, acentos em Unicode, nomes reservados do Windows, links simbólicos, caminhos longos e relógios diferentes.
8. `.env`, chaves SSH, tokens e credenciais ficam bloqueados por padrão, com aviso do que foi ignorado.

**Pronto quando:** testes com edições simultâneas, queda no meio, renomeação só de maiúsculas e exclusão em massa terminam sem perda de dados.

### Etapa 10. Jogos

1. Descoberta local de GOG, Ubisoft Connect, EA App e Battle.net no Windows. No macOS, Steam, aplicativos de jogos e seletor nativo de arquivos. Confirme o formato real de cada launcher e isole cada leitor, para a falha de um não derrubar os outros. Acrescente o teste que falta no leitor da Epic.
2. Em qual computador cada jogo está instalado, pela permissão do Connect. Unifique o mesmo jogo de plataformas diferentes.
3. Horas e conquistas da Steam pela API oficial, com a chave do usuário e consentimento. Nas outras plataformas, só se houver fonte oficial.
4. Tempo medido pelo SYNC, identificado como medição própria e separado do informado pela plataforma.
5. Última atividade, estatísticas, coleções, filtros, ordenação, capas ausentes e espaço em disco, ligado à etapa 8.
6. Ação "Jogar no PC Gamer": despertar, aguardar a comunicação e abrir o acesso remoto, com cada fase confirmada.
7. Registre em `docs/games.md` o que cada plataforma permite, inclusive uma avaliação do Spotify. Não invente horas, conquistas ou disponibilidade.

**Pronto quando:** cada leitor tem teste com amostras reais anonimizadas ou reproduzidas do formato documentado.

### Etapa 11. Qualidade (0.9)

1. **Segurança:** modelo de ameaças em `docs/security.md`, revisão de todos os comandos IPC, permissões do Tauri e CSP, testes de entrada malformada no protocolo, auditoria de dependências e licenças.
2. **Desempenho:** divisão do bundle por módulo, consultas com índices, listas longas virtualizadas, indexação incremental, metas de CPU, memória e bateria em repouso. Meça antes e depois.
3. **Robustez:** disco cheio, banco corrompido, queda no meio da migração, relógio alterado, rede instável, 100 mil arquivos indexados e uso por vários dias simulado.
4. **Acessibilidade** em todas as telas.
5. **Internacionalização:** textos extraídos, português como padrão e inglês completo.
6. **Atualizador:** notas da versão, reinício em um clique, falha recuperável e testes do fluxo.
7. **Linux e SteamOS:** compile, separe o que depende do sistema e registre o que funciona em `docs/linux.md`. Sem prometer suporte e sem prejudicar Windows e macOS.

**Pronto quando:** as metas estão escritas e medidas, e nenhum problema P0, P1 ou de segurança conhecido está aberto.

### Etapa 12. Preparação da 1.0

1. README para usuários comuns, com capturas de tela, e documentação para desenvolvedores.
2. Política de privacidade, guia de contribuição, código de conduta, política de vulnerabilidades, modelos de issue e pull request, roadmap público e canal de feedback.
3. Comparação de licenças com recomendação, compatível com as dependências usadas. Eu escolho antes de o `LICENSE` ser criado.
4. Workflow preparado para assinatura no Windows e notarização da Apple, ativo só quando os segredos existirem. Liste o que preciso comprar e o custo oficial.
5. Site estático em `site/`, pronto para o GitHub Pages, sem publicar. Roteiro do vídeo de demonstração.
6. Ajuda e tutoriais dentro do aplicativo atualizados para todas as funções.
7. `docs/RELEASE.md`, com a ordem recomendada para publicar as versões 0.3 a 1.0, os critérios de cada uma e o que depende de validação física.

**Pronto quando:** falta apenas o que depende de mim: testes físicos, licença, certificados e publicação.

## 6. Fora de escopo

Terminal remoto, execução arbitrária de comandos, registro de teclas, captura contínua de tela, desvio de proteções do sistema, cópia de interfaces de outros produtos, reescrita em outra tecnologia e nuvem própria obrigatória.

## 7. Verificações

Confira os scripts em `package.json` e rode ao fim de cada etapa:

```
npm test
npm run build
cargo check --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib
git diff --check
```

- O script `npm test` lista os arquivos um a um. Inclua os novos ou passe a usar um padrão que encontre todos.
- Durante a implementação, rode só os testes afetados. Rode a suíte completa no fim da etapa.
- Todo defeito corrigido ganha um teste que falha sem a correção. Teste comportamento e casos de risco, sem inflar a contagem.
- Quando houver interface, abra o aplicativo ou a prévia e confira na janela mínima (760 × 540) e na padrão, com movimento normal e reduzido.
- Nos testes, use pastas e bancos temporários. Nunca toque nos dados reais do SYNC instalado.
- Código exclusivo do macOS não é compilado no Windows. Sem push, marque-o como "não compilado no macOS" no `docs/PROGRESSO.md`.
- Não desative, ignore ou enfraqueça um teste para ele passar.

## 8. Resumo ao fim de cada etapa

Em português e curto:

1. O que o usuário consegue fazer agora.
2. O que foi testado, com os números, e em qual ambiente.
3. O que ficou pendente, desligado ou sem compilar no macOS.
4. O que eu preciso testar ou decidir.
5. Próxima etapa.

Separe sempre o que foi testado do que é suposição. Se algo falhou, diga.

Comece agora pela etapa 0 e siga em ordem.
