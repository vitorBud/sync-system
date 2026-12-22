# Auditoria do SYNC System · preparação da 0.2.0

Checkpoint 0 do [plano mestre](MASTER_PLAN.md), concluído em 20/12/2026. A auditoria foi somente leitura: nenhum arquivo de código, configuração, migração ou versão mudou.

As conclusões usam três marcas:

- **[Código]** lido diretamente no checkout, com arquivo e linha.
- **[Testado]** executado nesta auditoria, no Windows 11.
- **[Inferência]** explicação provável a partir do código, ainda sem reprodução.

## Resumo

- A base está bem construída: transporte autenticado, operações tipadas, consentimento por fonte e dados locais. Todos os testes automatizados passam.
- Nenhum defeito P0 foi confirmado no código. O maior risco imediato é de processo: todo o Anywhere e o Bridge existem apenas na árvore de trabalho, sem commit.
- A busca compartilhada ainda pode falhar em silêncio. A causa mais provável do caso `teste.txt` é a existência de duas autorizações de pasta separadas, das quais só uma alimenta o Connect.
- Nada foi testado nesta auditoria em janela nativa, no macOS, entre máquinas físicas ou entre redes diferentes. Por isso, nenhum item recebeu a classificação "Implementada e validada".

## Estado do checkout

| Item | Valor |
| --- | --- |
| Branch e último commit | `main`, `3d9510c` (17/12/2026), sem commits locais à frente da última leitura de `origin/main` |
| Versão efetiva | 0.1.13 em `package.json`, `Cargo.toml` e `tauri.conf.json`; tag mais recente `v0.1.13` |
| Pendências | 28 arquivos rastreados modificados (1491 inserções, 204 remoções) e 9 entradas não rastreadas |
| Conteúdo pendente | Anywhere, Bridge, esquema v3 do Connect, destino seguro de transferências, documentação e o plano mestre |

## Verificações executadas

| Comando | Resultado |
| --- | --- |
| `npm test` | 39 aprovados, 0 falhas |
| `npm run build` | passou |
| `cargo check --locked` | passou |
| `cargo test --locked --lib` | 74 aprovados, 0 falhas, 0 ignorados |
| `git diff --check` | sem erros; apenas avisos de fim de linha |

Os números coincidem com os do plano. O alcance real desses testes:

| Tipo | Situação |
| --- | --- |
| Unitários e simulados | Cobertos no frontend e no Rust |
| Integração | Pareamento, Memory, transferência e troca de rota entre duas instâncias na mesma máquina Windows, por loopback |
| Nativos (WebView2, WKWebView, bandeja, suspensão) | Não executados |
| Máquinas físicas diferentes | Não executados |
| Redes diferentes | Não executados |

## Matriz de funcionalidades

A prioridade é a do problema aberto mais grave em cada item.

### 5.1 Identidade visual

- **Estado:** Implementada com validação física pendente.
- **Código:** `src/components/layout/` (dock, barra, fundo), `src/components/SyncOrb/SyncOrb.tsx`, `src/components/Dialog.tsx`, sete módulos em `src/components/layout/navigation.ts:3-11`.
- **Testes:** ordem do dock em `memory.test.ts:10`. Sem teste visual.
- **Problemas:** o painel do Connect reúne muitas funções técnicas na mesma tela (ver UX).
- **Dependências:** Motion System.
- **Prioridade:** P2.
- **Conclusão:** revisão visual em Windows e macOS, na janela mínima e maximizada.

### 5.2 Motion System

- **Estado:** Implementada com validação física pendente.
- **Código:** `frameLoop.ts:9-52`, `visibility.ts:1-24`, `preferences.ts:1-21` e `MotionProvider.tsx:38-109` em `src/design-system/motion/`. Uma falha de IPC não pausa as animações; a preferência do sistema por movimento reduzido prevalece.
- **Testes:** sete em `motion.test.ts`.
- **Problemas:** os defeitos antigos no Windows têm correção em código, sem confirmação nativa nesta auditoria.
- **Dependências:** WebView2 e WKWebView.
- **Prioridade:** P2.
- **Conclusão:** quatro modos, minimizar, restaurar e bloquear a tela conferidos nos dois sistemas.

### 5.3 Gerenciamento de dispositivos

- **Estado:** Implementada com validação física pendente.
- **Código:** `src-tauri/src/remote_computers.rs:136-150`, `179-234`, `280-294`, `478-514`; `src/core/connectivity.ts:8-34`.
- **Testes:** três em `remote_computers.rs:539-585` e cinco em `connectivity.test.ts`.
- **Problemas:** o vínculo com o Connect depende da chave. Se o outro computador trocar de chave, aparece um segundo cartão "Dispositivo pareado". Um nome legítimo com 6 a 16 dígitos seguidos fica escondido.
- **Dependências:** Connect e RustDesk.
- **Prioridade:** P2.
- **Conclusão:** roteiro de identidade aprovado com o PC desligado, após reinício e após atualização.

### 5.4 Wake-on-LAN

- **Estado:** Implementada com validação física pendente.
- **Código:** `src-tauri/src/integrations/power.rs` (pacote, validação do destino, rota), `network.rs`.
- **Testes:** seis em `power.rs:170-226`; rota e bloqueio em `controlCenter.test.ts`.
- **Problemas:** MAC e broadcast são digitados à mão. O desligamento local só existe no Windows.
- **Dependências:** BIOS, placa de rede e rede local.
- **Prioridade:** P2.
- **Conclusão:** PC Gamer ligado a partir do Avell e do Mac na rede de casa, com a interface separando envio de comunicação confirmada.

### 5.5 RustDesk

- **Estado:** Implementada com validação física pendente.
- **Código:** `remote_computers.rs:304-358` (localização e abertura do cliente), `478-514` (tentativa sem gravar o cadastro).
- **Testes:** tentativa sem Connect em `connectivity.test.ts:31`; resolução com falha em `remote_computers.rs:585`. O comando completo `connect_remote_computer` não é executado em teste.
- **Problemas:** o SYNC entrega o pedido e não conhece o resultado da sessão. A interface respeita esse limite.
- **Dependências:** cliente externo instalado.
- **Prioridade:** P2.
- **Conclusão:** sessão aberta nos três computadores; com o destino desligado, o cadastro continua igual.

### 5.6 Biblioteca de jogos

- **Estado:** Parcialmente implementada.
- **Código:** `src-tauri/src/integrations/games.rs:302` (Steam), `365` (Epic), `460` (Xbox), `577` (pastas), `888` (cadastro manual).
- **Testes:** três em `games.rs:988-1024` e dois de capas em `game_artwork.rs`. O leitor da Epic não tem teste.
- **Problemas:** não há integração com GOG, Ubisoft, EA ou Battle.net. No macOS não há detecção de jogos em execução (`games.rs:810-811`) nem seletor nativo de arquivo ou pasta (`957`, `979`).
- **Dependências:** launchers instalados.
- **Prioridade:** P3.
- **Conclusão:** Steam, Epic e Xbox conferidos no Windows e lista honesta das plataformas suportadas.

### 5.7 Automações

- **Estado:** Parcialmente implementada, com um defeito no agendamento.
- **Código:** `src-tauri/src/core/automation.rs:267-299` (quatro ações), `374-480` (laço), `src/features/automations/Automations.tsx`.
- **Testes:** três, só de validação e serialização. O laço não tem teste.
- **Problemas:**
  - O horário só dispara se o laço acordar dentro do minuto exato (`462-463`), mas o intervalo aceita até 300 s (`82`, `402`). Acima de 60 s, a rotina pode ser pulada.
  - Regras rodam em sequência no próprio laço. Uma espera de até 300 s (`287-289`) segura todas as outras e pode fazer um horário passar.
  - Desligamento automático só ocorre se o usuário desativar a confirmação. O padrão é seguro (`71`, `292-293`).
- **Dependências:** horário, jogos e início automático só no Windows; a interface informa isso.
- **Prioridade:** P2.
- **Conclusão:** horário disparado uma única vez com qualquer intervalo permitido; espera sem bloquear outras regras; testes do laço.

### 5.8 SYNC Memory

- **Estado:** Implementada com validação física pendente.
- **Código:** `src-tauri/src/memory/` (cinco esquemas, coletores, contextos, insights), `project_git.rs:192-335` e `project_git/worktree.rs:45-147`.
- **Testes:** grupo mais coberto: consentimento, pausa, retenção, limpeza, migrações, Git, renomeação e movimentação em `memory/tests.rs`; contextos e mapa em `memory.test.ts`.
- **Problemas:** toda a configuração de Git do usuário é ignorada de propósito, o que pode gerar diferença em relação ao `git status` do terminal. Um arquivo só "tocado", sem mudança de conteúdo, pode contar como alterado. Cada comando tem limite de 1,8 s e 512 KiB (`project_git.rs:19`), então repositórios grandes podem ficar incompletos.
- **Dependências:** permissões do sistema e Git instalado.
- **Prioridade:** P2.
- **Conclusão:** coletores validados nos dois sistemas e comparação com `git status` em repositório pequeno e grande.

### 5.9 Personal Index

- **Estado:** Implementada com validação física pendente.
- **Código:** `src-tauri/src/memory/personal_index/` e `collectors/filesystem.rs:54-96`, `166-268`.
- **Testes:** paginação com 10 mil arquivos, reinício com edições aninhadas, revogação e hardware do Windows.
- **Problemas:** só aceita pastas dentro da pasta do usuário e em disco fixo (`filesystem.rs:174-197`). Arquivos em outro disco do PC Gamer não podem ser indexados. Pastas chamadas `build`, `dist`, `target`, `cache` e similares são ignoradas sem aviso específico.
- **Dependências:** autorização por pasta.
- **Prioridade:** P2.
- **Conclusão:** a interface explica por que uma pasta foi recusada; decisão registrada sobre discos secundários.

### 5.10 SYNC Connect

- **Estado:** Implementada com validação física pendente, com um defeito de revogação.
- **Código:** `connect/service.rs`, `transport.rs`, `protocol.rs`, `keys.rs`. TLS 1.3 com autenticação mútua, código comparado nas duas telas, chave protegida pelo sistema operacional.
- **Testes:** pareamento, recusa, endereço inválido, descoberta sem confiança e persistência em `service.rs:2873-3242`.
- **Problemas:** falsa revogação por erro de banco (D1). Restauração desiste após cerca de 3 s (D5). Pares sem vínculo têm o mesmo rótulo genérico.
- **Dependências:** UUID do Memory, multicast e firewall.
- **Prioridade:** P1.
- **Conclusão:** D1 corrigido com teste; pareamento Windows e macOS validado, incluindo retorno da suspensão.

### 5.11 Shared Memory

- **Estado:** Com defeito. Funciona nos testes, mas permite configurações que não entregam nada e não avisam.
- **Código:** `memory/connect_export.rs:100-125`, `connect/shared.rs:54-70`, `397-480`, `src/features/connect/ShareDialog.tsx`.
- **Testes:** `both_platform_roles_find_initial_and_new_nested_files_through_the_shared_index`, `changes_page_deduplicate_and_tombstones_survive_offline_reconnect`, `file_limit_selects_recent_metadata_and_admits_a_new_file`.
- **Problemas:** ver a investigação 6.4.
- **Dependências:** Personal Index e Connect.
- **Prioridade:** P1.
- **Conclusão:** criar, renomear e remover um arquivo no PC aparece no Mac; quando algo falta, a tela diz o quê.

### 5.12 SYNC Transfer

- **Estado:** Parcialmente implementada.
- **Código:** `connect/transfer.rs:24` confirma 512 MiB por arquivo; SHA-256, sem sobrescrita; destino seguro em `transfer/destination.rs`.
- **Testes:** nomes seguros, espaço livre, troca do diretório de destino e envio completo em loopback.
- **Problemas:** **não existe retomada**. Uma queda exige novo envio.
- **Dependências:** Connect e aprovação na origem.
- **Prioridade:** P2.
- **Conclusão:** envio próximo do limite entre máquinas reais, com cancelamento e queda de rede; limite e ausência de retomada visíveis.

### 5.13 SYNC Anywhere

- **Estado:** Parcialmente implementada. O transporte existe; o uso fora de casa depende de uma VPN externa e de configuração manual.
- **Código:** `connect/route.rs:48-82`, `service.rs:647`, `674`, `1670-1685`, `1896`, `2252`, `2300`; `Anywhere.tsx`.
- **Testes:** `paired_memory_and_files_use_the_private_listener_then_prefer_lan_again` (loopback) e três em `route.rs`.
- **Problemas:** ver a investigação 6.1.
- **Dependências:** rota IPv4 privada alcançável.
- **Prioridade:** P1.
- **Conclusão:** Mac em outra rede pesquisa e transfere pela rota privada, volta para a LAN em casa e perde o acesso ao revogar.

### 5.14 SYNC Bridge

- **Estado:** Parcialmente implementada.
- **Código:** `connect/bridge.rs:109-254`, `power.rs:117-125`, `BridgeWake.tsx:52-76`.
- **Testes:** consentimento, duplicidade, limites e reinício em `bridge.rs:276`, com envio simulado; interface em `power.rs:226`.
- **Problemas:** ver a investigação do Bridge.
- **Dependências:** Avell ligado, com o SYNC ativo e na rede de casa.
- **Prioridade:** P1.
- **Conclusão:** PC Gamer ligado pelo Mac fora de casa por meio do Avell; cada etapa confirmada separadamente.

### 5.15 Privacidade visual

- **Estado:** Implementada com validação física pendente.
- **Código:** `src/design-system/privacy/`: `SensitiveValue.tsx`, `PrivateText.tsx`, `textPatterns.ts`, `visibility.ts`. Valores voltam a ficar ocultos ao perder foco, minimizar, trocar de tela e bloquear o Windows. Chaves privadas e credenciais não oferecem revelação.
- **Testes:** três em `textPatterns.test.ts`; erros sem caminhos em `memory.test.ts:60`.
- **Problemas:** a consulta explícita de bloqueio de tela só existe no Windows (`visibility.ts:34-35`). No macOS, a proteção depende da perda de foco. Copiar o próprio ID RustDesk não exige revelação.
- **Dependências:** eventos nativos de janela.
- **Prioridade:** P2.
- **Conclusão:** bloqueio de tela conferido nos dois sistemas.

### 5.16 Atualizador e distribuição

- **Estado:** Implementada com validação física pendente.
- **Código:** `src/features/updates/AppUpdates.tsx:23-82`, `.github/workflows/release.yml`, `src-tauri/tauri.conf.json:34-35`.
- **Testes:** nenhum para o fluxo de atualização. Migrações cobertas em `memory/tests.rs:789`, `821` e `connect/store.rs:239`.
- **Problemas:** pacote assinado pelo atualizador do Tauri, sem assinatura de editor no Windows e sem notarização da Apple. O workflow só roda por tag. O macOS testa em Intel e publica ARM64 sem executá-lo. O atualizador pede para reabrir o app manualmente.
- **Dependências:** GitHub Releases e certificados.
- **Prioridade:** P2.
- **Conclusão:** atualização de 0.1.13 para 0.2.0 nos dois sistemas preservando dispositivos, histórico, pareamentos e permissões.

## Investigações prioritárias

### 6.3 Identidade dos dispositivos

**Situação: corrigida no código, com regressão testada na lógica. Validação física pendente.**

- [Código] Tentar conectar lê o cadastro e abre o RustDesk. Esse caminho não grava nome nem UUID (`remote_computers.rs:478-514`).
- [Código] O cartão usa o UUID e o nome salvos localmente. A presença só entra por associação de chave (`connectivity.ts:22-34`), e o nome anunciado pelo outro lado nunca vira título.
- [Testado] Nome, posição e UUID permanecem quando a presença some e após reabrir o cadastro.
- [Código] Lacuna restante: ao trocar a chave do par, o vínculo não é refeito e surge um segundo cartão.

| Exigência do plano | Evidência |
| --- | --- |
| Nome não muda sem autorização | Código e teste |
| UUID estável | Código e teste |
| Posição estável | Teste |
| Falha de conexão não altera o cadastro | Código; teste parcial, sem o comando real |
| Reinicialização preserva vínculos | Teste |
| Atualização não duplica | Migração testada; atualização real pendente |

### 6.4 `teste.txt` não aparece na busca do Mac

**Causa mais provável: o arquivo estava em uma pasta autorizada para o histórico, mas fora do Índice pessoal compartilhado.**

- [Código] Existem duas autorizações de pasta. Os coletores "Arquivos" e "Downloads" alimentam o histórico (`MemoryCollectors.tsx`). As fontes do "Índice pessoal" alimentam o índice (`MemoryIndexSources.tsx`).
- [Código] A pesquisa local mostra as duas coisas na mesma tela (`MemoryExplorer.tsx:358-366`).
- [Código] O Connect exporta somente o índice (`connect_export.rs:108-123`), e só das pastas escolhidas no diálogo de compartilhamento.
- [Inferência] Um arquivo conhecido apenas pelo histórico aparece no PC e nunca chega ao Mac. Isso corresponde exatamente ao sintoma relatado.

Outras causas possíveis, em ordem:

| Nº | Causa | Evidência | Tipo |
| --- | --- | --- | --- |
| 2 | A categoria de arquivos pode ser salva sem nenhuma pasta. Nada é exportado e o estado fica "Sincronizado". | `shared.rs:54-70`, `ShareDialog.tsx:92` | [Código] |
| 3 | Revogar e autorizar de novo a pasta invalida a escolha salva, sem aviso. | `connect_export.rs:114-116`, `ShareDialog.tsx:21-25` | [Código] |
| 4 | Uma das máquinas usava versão anterior à 0.1.10. A correção da busca (`15dfde1`) é de 15/12/2026. | Histórico do Git | [Inferência] |
| 5 | "Apagar cópias recebidas" mantém o ponto de sincronização. Os arquivos só voltam com "Sincronizar novamente". | `shared.rs:390-395` | [Código] |
| 6 | Indexação longa no PC faz a exportação ser adiada e repetida. | `service.rs:1448-1461` | [Código] |
| 7 | Erro de banco interpretado como revogação (D1). | `service.rs:1859-1863` | [Código] |

**O que falta para confirmar:** no PC, ver se a pasta de `teste.txt` está em "Índice pessoal" e marcada nas permissões do Mac. Nas duas máquinas, ver a versão e os campos "Arquivos compartilhados" e "Registros recebidos no índice" no diagnóstico de sincronização.

**Cobertura:** [Testado] criação de arquivos entre duas instâncias Windows em loopback e remoção na camada de dados. Renomeação pelo Connect e qualquer caso com macOS real não têm teste. O tempo normal esperado fica entre 25 e 40 s.

### 6.1 Conectividade fora de casa e Anywhere

**Situação: o transporte está pronto; a configuração e a prova em rede real faltam.**

- [Código] Não há relay, travessia de NAT ou descoberta remota. Sem uma VPN ou rota equivalente, o Mac no trabalho não alcança a casa. Isso explica o relato original.
- [Código] O usuário precisa digitar o IPv4 e a porta em cada lado e para cada par. Não há detecção do endereço da VPN, porta sugerida, botão de copiar ou teste dedicado da rota.
- [Código] O listener da LAN usa porta variável a cada início (`service.rs:368`). Se a rede bloquear multicast, o endereço guardado pode ficar velho.
- [Inferência] No Windows, adaptadores WireGuard costumam aparecer com um tipo que o filtro não exclui (`network.rs:70-73`). Uma VPN com sub-rede ampla poderia ser tratada como rede local, inclusive para novos pareamentos. Precisa de teste com a VPN escolhida. Redes com endereço `/32`, como o Tailscale, não são afetadas.

### SYNC Bridge

**Situação: autorização e limites bem construídos; o fluxo completo tem um ponto fraco provável.**

- [Código] "Ligar e acessar" só abre o RustDesk depois que o SYNC do destino responde, com prazo de 90 s (`BridgeWake.tsx:52-76`).
- [Inferência forte] O SYNC inicia com a sessão do usuário. Um PC que liga e para na tela de login provavelmente não responde, e o acesso não abre, mesmo com o RustDesk disponível como serviço.
- [Código] O início com o Windows vem desligado e fica em Automações (`automation.rs:69`, `Automations.tsx:185-191`). No macOS não existe.
- [Código] Nada impede o Avell de suspender. Suspenso, ele deixa de ser Bridge.
- [Código] Com cabo e Wi-Fi ativos na mesma sub-rede, o Bridge recusa por ambiguidade (`power.rs:117-125`).
- [Código] Relógios com mais de 90 s de diferença causam recusa, e a tela só mostra ausência de resposta (`service.rs:1830`, `bridge.rs:190`).

### 6.7 Estabilidade nativa

**Situação: tratada em parte no código; nada medido.**

- [Código] Fechar a janela minimiza (`lib.rs:136-143`); a lista de testes em `docs/memory.md:239` fala em fechar para a bandeja.
- [Código] O Connect espera cerca de 3 s pela identidade do Memory e depois não tenta de novo (`connect/mod.rs:46-56`). Um início lento com o Windows pode deixá-lo indisponível até reabrir.
- [Código] A chave do Connect depende do UUID do Memory (`keys.rs:54`). Recriar `memory.sqlite3` impede o uso da identidade, sem recuperação na tela.
- [Código] A retomada após suspensão é percebida por salto de relógio. Não há uso de eventos de energia nem tratamento de App Nap.
- [Inferência] A assinatura ad hoc no macOS pode provocar novo pedido do Keychain a cada atualização.
- Falta medir CPU, memória, bateria e crescimento dos bancos em uso prolongado.

## Classificação dos problemas

### P0 · Segurança, perda de dados e regressões críticas

Nenhum defeito confirmado em código.

- **R1 · Trabalho sem commit.** Anywhere, Bridge e a migração v3 existem só neste disco. Um acidente perde tudo. Pede decisão do desenvolvedor, não código.

### P1 · Impede o uso real

- **D1 · Falsa revogação.** Erro transitório de banco na origem responde `Rejected` (`service.rs:1859-1863`). O outro lado entende como revogação e apaga suas permissões e a cópia recebida (`service.rs:2066-2117`). É improvável, porém de impacto alto, e já existe na 0.1.13.
- **D2 · Busca compartilhada falha em silêncio.** Duas autorizações de pasta, arquivos sem pasta escolhida e escolha obsoleta.
- **D3 · "Ligar e acessar" depende do login no destino.**
- **D4 · Anywhere exige configuração técnica manual nos dois lados.**
- **V1 · Validação física ausente** entre Windows e macOS e entre redes.

### P2 · Experiência, desempenho e estabilidade

- **D5** · Restauração do Connect desiste após 3 s.
- **D6** · Uma mudança de permissão apaga a cópia antiga antes de a nova terminar (`shared.rs:421-425`). Uma queda no meio deixa a busca vazia.
- **D7** · Agendamento pode ser pulado com intervalo acima de 60 s ou durante uma espera.
- **D8** · Qualquer gravação no Memory repete a exportação completa.
- **D9** · Possível classificação de VPN como rede local no Windows.
- **D10** · Porta variável do listener da LAN.
- **D11** · Bridge: suspensão do Avell, ambiguidade de interfaces e motivo da recusa pouco claro.
- **D12** · Início automático escondido e ausente no macOS.
- **D13** · Transferência sem retomada.
- **D14** · Segundo cartão quando a chave do par muda.
- **D15** · Sem recuperação quando a identidade do Memory é recriada.
- **D16** · CI só por tag, sem execução em ARM64; distribuição sem notarização.
- **D17** · Índice limitado à pasta do usuário, sem explicar a recusa.
- **D18** · Consumo e crescimento dos bancos sem medição.

### P3 · Melhorias futuras

- Outros launchers, horas jogadas e conquistas.
- Nome com muitos dígitos escondido pela proteção visual.
- Relay próprio ou auto-hospedável, Linux e SteamOS.
- Licença open source: o repositório não tem arquivo `LICENSE`.

## Acompanhamento

Checkpoint 1, em 20/12/2026, na branch `feat/anywhere-0.2.0`. As referências de linha acima são da auditoria e podem ter mudado.

| Problema | Situação | Evidência |
| --- | --- | --- |
| D1 | Corrigido | Teste com falha de banco na origem. O mesmo teste reprova quando o defeito é recolocado. |
| D2 | Corrigido na interface e no diagnóstico | Testes da regra e navegação no Edge com dados simulados |
| D6 | Corrigido em parte | Acrescentar fontes preserva a cópia. Reduções a descartam de propósito. "Sincronizar novamente" a preserva quando a origem não precisa compactar o registro de mudanças. |
| 6.4, caso real | Hipótese das duas pastas descartada neste caso | Leitura dos bancos do PC em 20/12/2026, versão 0.1.13: `teste.txt` indexado e exportado, e o MacBook confirmou o recebimento até a última mudança. Resta investigar a pesquisa e a exibição no Mac. |
| 6.4 | Criar, renomear e remover testados pelo Connect em loopback no Windows | Validação entre Windows e macOS reais pendente |
| 6.4, busca real | Validado em Windows e macOS reais na LAN | Em 20/12/2026, o usuário encontrou `teste.txt` do PC na busca compartilhada do MacBook M1. As versões em uso nos dois computadores não foram conferidas na tela. Renomear, remover e revogar seguem sem teste real. |
| Arquivo pedido pelo Memory | Validado de Windows para macOS na LAN | Em 20/12/2026, o Mac pediu `teste.txt`, o PC autorizou e o Mac aceitou e salvou a cópia com o conteúdo correto. Duas tentativas anteriores expiraram porque o aceite no Mac não foi feito em 75 segundos, e outra enviou 0 bytes porque o arquivo não tinha sido salvo. O sentido de macOS para Windows segue pendente. |
| Aviso após pedir arquivo | Corrigido na interface, sem publicação | A central "Aguardando você" mostra recebimentos, pedidos, pareamentos e envios com prazo em qualquer módulo, e a janela pede atenção quando está em segundo plano. Conferido no Edge com dados simulados em 20/12/2026. A validação no WebView2 e no WKWebView instalados segue pendente, incluindo o pedido de atenção da janela. |
| Rolagem elástica com fundo preto | Corrigido na interface, sem publicação | O documento deixou de rolar e só o conteúdo rola. A validação com trackpad no macOS instalado segue pendente. |
| D5 | Corrigido na 0.2.3 | A restauração tenta de novo com espera crescente, sem limite, e avisa após cerca de 5 s. Teste do intervalo de espera. Início lento real pendente. |
| D7 | Corrigido na 0.2.3 | Horário que cai entre duas verificações dispara, com janela de 10 minutos, e não dispara depois de uma suspensão longa. Cada regra roda numa linha própria. Quatro testes de agendamento. A hora local passou a vir do sistema no macOS. Execução real em macOS pendente. |
| D12 | Corrigido na 0.2.3 | Opção em Configurações, com estado lido do registro no Windows e de um LaunchAgent no macOS. Abertura minimizada com `--login`. Testes do pacote `.app` e do plist. Conferido no Edge com dados simulados. Login real no Windows e no macOS pendente. |
| D16 | Corrigido em parte na 0.2.3 | `ci.yml` roda build e testes a cada push e pull request no Windows x64 e no macOS 15 ARM64. A notarização segue fora do escopo. |
| Identidade visual e campo WebGL | Publicado na 0.2.2 | Paleta, fundo, logo, dock, ligação em Dispositivos e campo de sincronização conferidos no Edge com dados simulados em 20/12/2026, sem erros no console. Desempenho do shader, aparência no WebView2 e no WKWebView instalados, ícones gerados no instalador e na bandeja seguem pendentes. |

Na suíte do Connect, 20 testes passaram. Os totais após as mudanças são 41 testes no frontend e 76 no Rust.

## Segurança

Pontos fortes confirmados no código: autenticação mútua, operações fechadas sem execução genérica, limites de tamanho, prazos e frequência, escopo por dispositivo, recusa de links e de caminhos redirecionados, e credenciais fora da interface.

Riscos restantes:

- D1, D9 e D15, descritos acima.
- Os dois bancos SQLite não têm criptografia em repouso. A documentação informa isso, e a proteção depende da conta e do disco.
- No Windows, a ausência de assinatura de editor gera avisos. No macOS, a falta de notarização leva o usuário a contornar proteções do sistema.

## Arquitetura

- `connect/service.rs` tem 3317 linhas e reúne pareamento, sincronização, transferência, Bridge e rotas. A divisão deve ocorrer junto das próximas correções, por responsabilidade.
- Existem dois conceitos parecidos, pastas monitoradas e fontes do índice, sem ligação visível para o usuário. É a origem de D2.
- O motor de automações executa tudo em uma única linha de execução e não usa os contratos do Connect. Precisa mudar antes da 0.4.0.
- A interface já usa serviços Rust tipados. O Assistant pode reutilizá-los.

## UX e interface

- O painel do Connect mostra na mesma tela rota privada, Bridge, pareamento por endereço, permissões, diagnóstico e transferências.
- Para compartilhar um arquivo, o usuário precisa entender três telas: coletores, índice e permissões.
- Em "Conectar", "Ligar" e "Ligar e acessar", o motivo de uma falha nem sempre indica o próximo passo.
- Início com o Windows fica em Automações, onde poucos vão procurar.

## Divergências encontradas

| Documento | Código |
| --- | --- |
| Plano: 0.1.13, 39 e 74 testes | Confirmado |
| Plano: retomada de transferências a confirmar | Não existe |
| Plano: limite de 512 MiB a confirmar | Confirmado |
| `docs/memory.md:239`: fechar para a bandeja | Fechar minimiza |
| `docs/memory.md:178`: inventário omite GPU | GPU implementada, como dizem as linhas 189 e 219 |
| Plano: editor de automações por nós | Sequência visual linear, com cinco gatilhos e quatro ações |

## Limites desta auditoria

- Foram lidos os módulos necessários para cada item, não todas as linhas do projeto.
- Os itens 6.5, 6.6, 6.8 e 6.9 tiveram revisão de código, sem experimento dedicado.
- `docs/anywhere.md` registra um teste anterior em WebView2 com instalação isolada. Ele não foi repetido aqui e não cobre uso prolongado, Mac ou redes reais.
- A integração da Alexa (6.2) depende de o usuário informar qual skill está em uso.
