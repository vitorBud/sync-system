# Progresso até a base da 1.0

Acompanha a execução de [MEGA_PROMPT.md](MEGA_PROMPT.md). Para retomar: leia este arquivo, confira `git status` e `git log` e continue do "Ponto exato".

- **Branch:** `feat/sync-1.0`, criada a partir da `origin/main` na v0.2.3 (`f12dcff`). Enviada ao GitHub em 24/12/2026, a pedido do usuário, até o commit `5df8a49`, e em 25/12/2026, até o `1cbfd56`, o `86cc6f9`, o `a6c5051`, o `25b5d82`, o `aeb28d9`, o `d6d3387`, o `f451641` e, em 26/12/2026, o `712d645`, o `bf64e87`, o `404cb64`, o `94c94e1`, o `63de2f6` e o `df0499b`. As versões 0.7.0, 0.7.1 e 0.8.0, com as tags, foram autorizadas uma a uma. Novos envios, tags e versões precisam de um novo pedido. Sem merge na `main`.
- **Ambiente desta execução:** MacBook com Apple Silicon. O código exclusivo do Windows tem os tipos conferidos por `scripts/check-windows.sh`, sem execução dos testes.

## Etapas

| Etapa | Tema | Estado |
| --- | --- | --- |
| 0 | Preparação | Concluída em 24/12/2026 |
| 1 | Fundação comum | Concluída em 24/12/2026; validação física pendente (V1 a V4) |
| 2 | Anywhere, Bridge e estabilidade | Concluída no código em 24/12/2026; validação física pendente |
| 3 | Assistente | Código pronto em 24/12/2026, fora da interface por decisão do usuário; entrada real no ChatGPT pendente (S1) |
| 4 | Automações | Concluída no código em 25/12/2026; validação física pendente (R1 a R4 e V4) |
| 5 | Área de transferência | Concluída no código em 25/12/2026; validação física pendente (C1 a C5) |
| 6 | Connect pela internet | Concluída no código em 25/12/2026; redes reais e servidor publicado pendentes (N1 a N4) |
| 7 | Acesso remoto próprio | Concluída no código em 25/12/2026; Windows experimental; computadores reais pendentes (E1 a E5) |
| 8 | Armazenamento | Concluída no código em 25/12/2026; validação física pendente (L1 a L5) |
| 9 | Workspace | Concluída no código em 25/12/2026; validação física pendente (W1 a W6) |
| 10 | Jogos | Concluída no código em 26/12/2026; validação física pendente (G1 a G5) |
| 11 | Qualidade | Concluída no código em 26/12/2026; Windows e aplicativo instalado pendentes (Q1 a Q5) |
| 12 | Preparação da 1.0 | Concluída no que não depende do usuário em 26/12/2026; faltam licença, certificados, testes físicos e publicação |

## Ponto exato

As doze etapas estão no código e nos documentos, e o GitHub está no `df0499b`. A 0.8.0 foi publicada em 26/12/2026, a pedido do usuário, pela tag `v0.8.0`, antes dos testes físicos. Os dois arquivos de atualização foram baixados sem login e conferem com os publicados. No mesmo dia, a instalação pelo aplicativo falhou no Windows e no Mac: o `latest.json` apontava para a API do GitHub, que aceita 60 pedidos por hora por rede e respondia 403. O `latest.json` publicado foi trocado, só com os endereços públicos dos mesmos arquivos e as mesmas assinaturas, e o workflow passou a fazer essa troca. O download e as assinaturas foram conferidos com a rede ainda no limite. A instalação nos computadores ainda não foi confirmada. A entrada com senha no acesso remoto está pronta no código, em commit local, para a próxima versão: 385 testes aprovados no Mac, tipos conferidos para Windows e Linux e telas vistas em 1160×760 e 760×540, em português e inglês, com respostas simuladas. Falta o roteiro E5 entre computadores reais. Próximo: atualizar um computador por vez e fazer os roteiros da 0.8.0 em [RELEASE.md](RELEASE.md). Novos envios, tags ou publicações precisam de um novo pedido.

Ao testar neste Mac: limite as compilações (`CARGO_BUILD_JOBS=2`), não rode modelos locais grandes e mantenha a tela ligada durante os testes (`caffeinate -u -i`). Na bateria e sem uso, o Mac suspende no meio e derruba os testes de conexão.

## CI do GitHub

| Data e commit | Windows x64 | macOS ARM64 |
| --- | --- | --- |
| 24/12/2026, `5df8a49` | Reprovado em `cargo test --lib`: 159 aprovados, 11 reprovados e 1 ignorado | Cancelado, sem resultado |
| 25/12/2026, `1cbfd56` | Reprovado: 169 aprovados, 1 reprovado e 1 ignorado | Aprovado |
| 25/12/2026, `86cc6f9` | Reprovado: 199 aprovados, 1 reprovado e 1 ignorado | Cancelado, sem resultado |
| 25/12/2026, `a6c5051` | Aprovado | Aprovado |
| 25/12/2026, `25b5d82` | Reprovado: 228 aprovados, 2 reprovados e 1 ignorado | Aprovado |
| 25/12/2026, `aeb28d9` | Aprovado: 247 aprovados e 1 ignorado | Aprovado |
| 25/12/2026, `d6d3387` | Aprovado: 271 aprovados e 1 ignorado | Aprovado: 279 aprovados e 1 ignorado |
| 25/12/2026, `83925bf` | Reprovado: 269 aprovados, 2 reprovados e 1 ignorado. O mesmo commit passou no Windows pela tag `v0.7.0` | Aprovado |
| 25/12/2026, `f451641` | Aprovado | Aprovado |
| 26/12/2026, `712d645` | Aprovado: 317 aprovados e 1 ignorado | Aprovado: 326 aprovados e 1 ignorado, na segunda tentativa |
| 26/12/2026, `bf64e87` | Aprovado: 352 aprovados e 1 ignorado | Aprovado: 362 aprovados e 1 ignorado |
| 26/12/2026, `404cb64` | Aprovado: 372 aprovados e 2 ignorados | Aprovado: 382 aprovados e 2 ignorados |
| 26/12/2026, `94c94e1` | Aprovado: 372 aprovados e 2 ignorados | Cancelado sem executar nenhum teste |
| 26/12/2026, `63de2f6` | Reprovado: 367 aprovados e 1 reprovado | Aprovado: 378 aprovados |
| 26/12/2026, `df0499b` | Aprovado: 368 aprovados e 1 ignorado | Aprovado: 378 aprovados e 1 ignorado |
| 26/12/2026, tag `v0.8.0` | Aprovado: 368 aprovados e 1 ignorado | Aprovado: 378 aprovados e 1 ignorado |

A falha do `63de2f6` era o teste do prazo do acesso sem aceite. Ele contava 5 segundos desde o começo do teste, e o servidor gastou esse tempo antes de usar o prazo. O `df0499b` conta a partir de quando o prazo é ligado, e a execução seguinte confirmou no Windows.

O trabalho de Linux, que não reprova a verificação, rodou pela primeira vez no `404cb64`: 270 aprovados e 26 reprovados. A causa é uma só: a pasta do Workspace é recusada porque o SYNC não reconhece um disco fixo no Linux. Esses testes passaram a rodar só onde o recurso existe. No envio seguinte, o Linux passou.

No `83925bf`, os dois testes falharam só em uma das duas execuções. A limpeza recusou uma pasta como alterada. A causa mais provável é a data atrasada que a listagem do Windows pode trazer, e a conferência agora consulta cada item diretamente. O pareamento não concluiu em 12 segundos, sem causa confirmada: não se repetiu em 16 rodadas com carga no macOS. O teste agora espera 40 segundos, dentro do prazo real de 75, e mostra o motivo de cada lado.

As 11 primeiras falhas vinham da cópia feita antes de migrar um banco. O `8346dab` as corrigiu, e a execução seguinte confirmou no Windows.

A falha do `1cbfd56` era um teste de envio de pastas com tempo curto para o disco do servidor. O `c8e6f88` a corrigiu, e a execução seguinte confirmou no Windows.

A falha do `86cc6f9` é um teste da fila de arquivos novos das automações, que media o tempo com folga pequena demais. O `5588da3` a corrigiu, e a execução seguinte confirmou no Windows.

As duas falhas do `25b5d82` foram esperas esgotadas de 12 segundos, com o servidor muito ocupado:

- A busca entre os dois papéis pedia uma consulta uma única vez. Se outra estava em andamento, o pedido se perdia, e a próxima só viria em 13 segundos. O teste agora repete o pedido.
- A volta para a internet depois de a rota privada cair podia somar mais do que a espera, só com os prazos do próprio Connect. O teste agora espera até 30 segundos. Esta causa é a mais provável, mas não foi reproduzida.

O `aeb28d9`, com as etapas 6 e 7, passou nos dois sistemas. O `d6d3387`, com a etapa 8, também passou nos dois. Lá, o teste da Lixeira do sistema enviou um arquivo e uma pasta, que saíram do lugar. Ele não abre a Lixeira para conferir nem restaura os itens: isso fica para o L2, com arquivos criados para o teste, antes de usar a limpeza com dados reais.

A 0.7.1 foi publicada em 25/12/2026 para os dois sistemas. Na primeira tentativa, o GitHub não conseguiu uma máquina macOS. Só esse job foi refeito, sobre o mesmo commit e o mesmo rascunho. O mesmo aconteceu com o `712d645`.

## Linha de base (24/12/2026, macOS ARM64)

| Verificação | Resultado |
| --- | --- |
| `npm test` | 54 aprovados |
| `npm run build` | passou; bundle principal com 527,24 kB (161 kB em gzip) |
| `cargo check --locked` | passou, com 2 avisos já existentes |
| `cargo test --locked --lib` | 82 aprovados. A referência de 83 é do Windows, que tem testes próprios |
| `scripts/check-windows.sh` | passou (somente tipos) |
| `git diff --check` | sem erros |

## Etapa 1. Fundação comum

| Item | Situação |
| --- | --- |
| Negociação de funções | Implementada. O código real da 0.2.3 foi pareado com o novo em loopback, transferiu um arquivo e continuou on-line. Entre computadores: V1 |
| Divisão de `connect/service.rs` | Feita, sem mudar comportamento |
| Cópia dos bancos e restauração | Implementada e testada em bancos temporários. V2 |
| Núcleo de ações | Implementado. O cancelamento funciona no núcleo; o botão chega com a etapa 4. A origem Assistente só é usada em testes até a etapa 3 |
| Barramento de eventos | Implementado. Rede só é avisada com o Connect ativo; eventos nativos de suspensão e rede entram na etapa 2 |
| Notificações | Implementadas. A entrega pelo sistema não foi observada: V3 |
| Regras desconhecidas | Implementado e testado |

**Verificações (24/12/2026, macOS ARM64):** `npm test` 55 aprovados; `npm run build` passou (bundle principal com 535,19 kB, 163 kB em gzip); `cargo test --locked --lib` 110 aprovados; `scripts/check-windows.sh` passou, somente tipos; `git diff --check` limpo. A compilação de depuração abriu por 9 segundos com identificador e pasta pessoal temporários, criou os bancos novos e não registrou erros. As telas foram conferidas na prévia com dados simulados, em 760 × 540 e 1160 × 760.

**Não executado:** o código exclusivo do Windows, incluindo a nova leitura de processos (`CreateToolhelp32Snapshot`).

## Etapa 2. Anywhere, Bridge e estabilidade

| Item | Situação |
| --- | --- |
| 1. Anywhere simples (D4, D9, D10) | Implementado. Troca, recusa e teste de rota cobertos em loopback; redes reais: M2 |
| 2. Bridge (D3, D11) | Implementado; equipamentos reais: A2, G3 e M3. O bloqueio de suspensão foi testado só no macOS |
| 3. Transferências (D13) | Implementado. Queda, reinício do destino, bloco danificado, origem alterada, cancelamento e revogação cobertos em loopback; máquinas reais: T1 e T2 |
| 4. Identidade (D14, D15) | Implementado. Troca de chave, Memória recriada e chave perdida cobertas com bancos temporários; máquinas reais: I1. A perda da chave no DPAPI não foi executada |
| 5. Índice (D17, D8) | Implementado. Um segundo disco foi conferido no macOS com uma imagem de disco, ignorando só a marca de mídia removível; disco físico e Windows: P1 |
| 6. Autorização única de pasta | Implementado. Migração testada sem ampliar permissão; aplicativo instalado: P1 |
| 7. Vida em segundo plano | Implementado. O registro dos avisos foi confirmado no macOS; a chegada de cada aviso só foi testada com sinais simulados. Real: A1 e M4 |
| 8. Medição (D18) | Implementado. CPU e memória do processo lidos no macOS; leitura no Windows só com tipos conferidos. Bateria e uso prolongado: V5 |
| 9. Memória mais útil | Implementado. A posição da lista foi conferida no Chromium com a ancoragem do navegador desligada, para imitar o WKWebView; no aplicativo instalado: M5 |
| 10. Git | Implementado. As contagens são comparadas com `git status` em repositórios reais temporários, incluindo um com 12 mil arquivos. Submódulos ativos ficam como leitura parcial. O comportamento no Git para Windows só será visto no CI |
| 11. Configuração inicial guiada | Implementada e conferida na prévia em 760 × 540 e 1160 × 760, com o foco indo para o título de cada passo. Primeira abertura real: V6 |

**Prontidão:** D1 e D2 foram corrigidos na 0.2.0, e D3 e D4 nesta etapa. A validação física, V1 da auditoria, depende dos três computadores e segue em aberto. `docs/VALIDACAO.md` cobre LAN (G2), hotspot (M2), suspensão (A1 e M4), Bridge (G3, A2 e M3), atualização (G1 e V1) e revogação (A3).

**Verificações (24/12/2026, macOS ARM64):** `npm test` 68 aprovados; `npm run build` passou, com o aviso de pacote acima de 500 kB; `cargo test --locked --lib` 151 aprovados; `scripts/check-windows.sh` passou, somente tipos; `git diff --check` limpo. A compilação de depuração abriu por 25 segundos com identificador e pasta pessoal temporários, sobre os bancos deixados pela etapa 1. Ela migrou a Memória da versão 5 para a 6 e o Connect da 3 para a 6, guardou uma cópia de cada um antes, e os três bancos passaram no `integrity_check`. As telas foram conferidas na prévia com dados simulados.

**Não executado:** nenhum roteiro físico, nem código exclusivo do Windows.

## Etapa 3. Assistente

| Item | Situação |
| --- | --- |
| Conversa, histórico e busca | Implementados, num banco próprio |
| ChatGPT com o plano da pessoa | Implementado. Entrada, renovação e saída testadas contra um servidor simulado. Conta real: S1 |
| IA de emergência (Ollama) | Retirada em 26/12/2026, a pedido do usuário |
| Consultas e ações com confirmação | Implementadas. As sete perguntas do plano passam com modelo simulado |
| Consentimento, prévia e permissão do dono | Implementados e testados, incluindo a retirada no meio de uma conversa |

**Verificações (24/12/2026, macOS ARM64):** `npm test` 77 aprovados; `npm run build` passou, com o aviso de pacote acima de 500 kB; `cargo test --locked --lib` 172 aprovados e 1 ignorado, que exige um modelo local; `scripts/check-windows.sh` passou, somente tipos; `git diff --check` limpo. A compilação de depuração abriu por 15 segundos com identificador e pasta pessoal temporários. As telas foram conferidas na prévia com dados simulados, em 760 × 540 e em 1160 × 760 com movimento reduzido.

**Não executado:** nenhuma chamada real à OpenAI e nenhum código exclusivo do Windows.

## Etapa 4. Automações

| Item | Situação |
| --- | --- |
| 1. Gatilhos e 2. condições | Implementados. Testados com um computador simulado; a rede e a tomada foram lidas de verdade só no macOS. Mudança real de rede: R2 |
| 3. Ações | Implementadas pelo núcleo de ações. Suspender e desligar nunca foram executados: R4 |
| 4. Execução | Implementada. Prazo, tentativas, limite, cancelamento, fila e ciclo cobertos por testes |
| 5. Modo de teste, 6. histórico e 7. autorização | Implementados e testados |
| 8. Editor visual e 10. modelos | Implementados e conferidos na prévia |
| 9. Linguagem natural | Pronta no backend, sem tela enquanto o Assistente estiver fora da interface |

**Pronto quando:** as regras antigas são convertidas ou preservadas, um ciclo é interrompido na terceira volta e nenhum passo sensível roda sem autorização. Os três têm teste próprio.

**Verificações (25/12/2026, macOS ARM64):** `npm test` 85 aprovados; `npm run build` passou, com o aviso de pacote acima de 500 kB; `cargo check --locked` passou; `cargo test --locked --lib` 202 aprovados e 1 ignorado; `scripts/check-windows.sh` passou, somente tipos; `git diff --check` limpo. A compilação de depuração abriu por 15 segundos com identificador e pasta pessoal temporários e um arquivo de regras da 0.2.3: a regra de início rodou, o histórico guardou o passo e o arquivo antigo ficou idêntico. As telas foram conferidas na prévia com dados simulados, em 760 × 540 e em 1160 × 760 com movimento reduzido.

**Não executado:** suspender, desligar, despertar e enviar entre computadores reais, os seletores nativos de aplicativo e arquivo, e o código exclusivo do Windows.

## Etapa 5. Área de transferência

| Item | Situação |
| --- | --- |
| 1. Texto, links e imagens | Implementados. Três computadores do Connect em loopback, com áreas de transferência simuladas. Máquinas reais: C1 |
| 2. Manual e automático | Implementados, desligados por padrão. Botão, atalho, bandeja e central de comandos. O atalho e a bandeja não foram acionados no sistema: C1 |
| 3. Conteúdo oculto, aplicativos e segredos | Implementados. No macOS, conferidos numa área de transferência privada; no Windows, só os tipos. Gerenciadores reais: C4 |
| 4. Eco, limites, expiração, pausa e revogação | Implementados e testados. Uso real com três computadores: C2 |
| 5. Histórico | Implementado e testado |
| 6. Restrições do macOS e consumo | Avaliadas em [clipboard.md](clipboard.md). O aviso do sistema não foi observado no aplicativo instalado: C3 |

**Pronto quando:** loop, revogação, conteúdo oculto e imagem no limite têm teste com três pares.

**Verificações (25/12/2026, macOS ARM64):** `npm test` 88 aprovados; `npm run build` passou, com o aviso de pacote acima de 500 kB; `cargo check --locked` passou; `cargo test --locked --lib` 225 aprovados e 1 ignorado; `scripts/check-windows.sh` passou, somente tipos; `git diff --check` limpo. A compilação de depuração abriu duas vezes, por cerca de 35 e 20 segundos, com identificador e pasta pessoal temporários: o Connect ficou na versão 8 do banco, o histórico foi criado vazio, os dois passaram no `integrity_check` e os fios da área de transferência ficaram parados com tudo desligado. As telas foram conferidas na prévia com dados simulados, em 760 × 540 com movimento reduzido e em 1160 × 760. Nenhum teste leu ou alterou o conteúdo da área de transferência do usuário.

**Não executado:** cópia entre computadores reais, atalho, bandeja, aviso de privacidade do macOS e todo o código exclusivo do Windows.

## Etapa 6. Connect pela internet

| Item | Situação |
| --- | --- |
| 1. Comparação | Em [internet.md](internet.md). Escolhido o iroh 1.7, contra rust-libp2p e str0m com TURN |
| 2. Transporte abaixo da identidade | Implementado. O TLS do pareamento corre por dentro. Redes reais: N1 |
| 3. Ordem das rotas | Implementada e testada: local, privada, direta e servidor. Uma rota recusada passa a vez |
| 4. Desligado, só pareados e com aceite | Implementado. Servidores públicos conhecidos são recusados, e o aceite é exigido também no Rust |
| 5. Servidor próprio | Modelo em `relay/`. O `iroh-relay` 1.7.0 abriu com ele neste Mac, com portas e certificado de teste. O `compose.yaml`, o Let's Encrypt e um servidor na internet não foram executados: N1 e N3 |
| 6. Limite e Alexa | Documentados. A integração depende de saber qual serviço é usado |

**Pronto quando:** pareamentos feitos pela rede local usam o novo transporte com um servidor de passagem local de verdade; a revogação e a retirada da permissão cortam a rota na hora; a queda da rota privada passa para a internet, e a volta da rede local a retoma. Cada um tem teste próprio.

**Verificações (25/12/2026, macOS ARM64):** `npm test` 90 aprovados; `npm run build` passou (pacote principal com 638,90 kB, com o aviso acima de 500 kB); `cargo check --locked` passou; `cargo test --locked --lib` 235 aprovados e 1 ignorado, em duas rodadas seguidas; `scripts/check-windows.sh` passou, somente tipos; `git diff --check` limpo. Numa rodada anterior, em que o Mac suspendeu por volta do teste, dois testes da área de transferência falharam. Eles contam tempo, e não falharam de novo com o Mac acordado. A compilação de depuração abriu por 20 segundos com identificador e pasta pessoal temporários: o Connect passou da versão 8 para a 9 do banco, com cópia antes e `integrity_check` limpo, a internet ficou desligada e nenhuma conexão de rede foi aberta. As telas foram conferidas na prévia com dados simulados, em 760 × 540 com movimento reduzido e em 1160 × 760.

**Não executado:** duas redes diferentes, roteadores reais, servidor publicado, consumo de bateria, tamanho do instalador, criação da chave no Keychain e no DPAPI pelo aplicativo e todo o código exclusivo do Windows.

## Etapa 7. Acesso remoto próprio

| Item | Situação |
| --- | --- |
| Protótipo e decisão | Medidos no macOS e registrados em [remote.md](remote.md) |
| 1. Ver | Implementado. macOS medido com uma janela de teste. No Windows, só os tipos: E4 |
| 2. Controlar | Implementado. Os eventos são montados e conferidos em teste, e nunca foram enviados ao sistema: E1 e E3 |
| 3. Qualidade | Implementada: codificador do sistema, resolução, quadros por segundo, adaptação e latência. Rede real: E3 |
| 4. Completo | Implementado: telas, tela cheia, área de transferência, arquivos, volta depois de queda e internet. O som nunca foi ouvido: E3 |
| 5. Não assistido | Implementado, com confirmação, prazo, revogação e registro: E5 |

**Pronto quando:** ver e controlar funcionam entre duas instâncias, com tela e gestos simulados. Recusa, revogação e encerramento local têm teste próprio, e as permissões nativas são explicadas na tela.

**Verificações (25/12/2026, macOS ARM64):** `npm test` 98 aprovados; `npm run build` passou (pacote principal com 664,94 kB, com o aviso acima de 500 kB); `cargo check --locked` passou; `cargo test --locked --lib` 252 aprovados e 1 ignorado; `scripts/check-windows.sh` passou, somente tipos; `git diff --check` limpo. A rodada anterior da suíte abortou no teste do codificador do Mac. Era um defeito: com o computador ocupado, o codificador descarta um quadro, e a sessão terminava por isso. Agora o quadro é refeito. A compilação de depuração abriu por 32 segundos com identificador e pasta pessoal temporários: o Connect passou da versão 9 para a 10 do banco, com cópia antes e `integrity_check` limpo. Nela, um trecho temporário, já retirado, abriu a janela de aviso duas vezes: ela ficou à frente sem tomar o foco, o botão e o fechamento encerraram, e o atalho foi registrado, sem ser pressionado. As telas foram conferidas no Chrome com dados e vídeo simulados, em 760 × 540 com movimento reduzido e em 1160 × 760.

**Não executado:** a tela, o som, o mouse e o teclado reais em uma sessão, os pedidos de permissão do macOS, a decodificação no WebView2, uma sessão entre dois computadores e todo o código exclusivo do Windows.

## Etapa 8. Armazenamento

| Item | Situação |
| --- | --- |
| 1. Análise | Implementada, com andamento, pausa e cancelamento. Computador real: L1 |
| 2. Duplicados | Implementados. Links físicos e clones do APFS testados em arquivos de verdade. Arquivos só na nuvem são reconhecidos pelos sinais do sistema, sem teste com iCloud ou OneDrive: L3 |
| 3. Mapa, crescimento e estimativa | Implementados e conferidos na prévia |
| 4. Três grupos com evidência | Implementados e testados |
| 5. Limpeza | Implementada. Os testes usam uma pasta no lugar da Lixeira. A Lixeira do sistema só é usada no CI, onde passou nos dois sistemas. Restaurar: L2 |
| 6. Outros computadores | Implementado, com permissão própria e só totais. Testado entre dois pares em loopback: L4 |
| 7. Assistente | Consulta só de totais, pronta no backend. Não existe ação de limpeza |

**Pronto quando:** um arquivo alterado após a análise, antes ou depois da prévia, não é removido, e caminhos protegidos são recusados mesmo com um registro forjado no banco. Os dois têm teste próprio.

**Verificações (25/12/2026, macOS ARM64):** `npm test` 103 aprovados; `npm run build` passou (pacote principal com 690,87 kB, com o aviso acima de 500 kB); `cargo check --locked` passou; `cargo test --locked --lib` 279 aprovados e 1 ignorado; `scripts/check-windows.sh` passou, somente tipos; `git diff --check` limpo. O teste da Lixeira do sistema aparece como aprovado neste Mac, mas sai sem fazer nada fora do CI. A compilação de depuração abriu por 12 segundos com identificador e pasta pessoal temporários, criou o banco novo e migrou o Connect da versão 10 para a 11. Uma pasta temporária com 100 mil arquivos pequenos e 1 GB de cópias foi analisada em cerca de 1 segundo, com os arquivos recém-criados ainda em memória; um disco real será mais lento. A tela foi conferida no Chrome, com dados simulados, em 760 × 540 com movimento reduzido e em 1160 × 760.

**Corrigido no caminho:** textos só para leitor de tela ficavam presos à janela, e não à área que rola. O foco podia empurrar a tela inteira para cima. Agora a área de conteúdo os contém, em todos os módulos.

**Não executado:** restaurar itens da Lixeira, uma pasta pessoal real, iCloud e OneDrive, um segundo disco, os pedidos de permissão do macOS e a tela num Windows real.

### Liberar espaço por disco (26/12/2026)

Pedido do usuário antes da etapa 11: analisar cada HD e SSD e separar o que é seguro apagar do que só ocupa espaço. Usa a leitura, a prévia, a confirmação e a Lixeira da etapa 8, sem afrouxar nenhuma regra. O que é novo: a lista de discos, os dois níveis, os temporários e registros antigos, os sombreados da Steam e o tamanho do que só o sistema remove.

**Verificações (26/12/2026, macOS ARM64):** `cargo test --locked --lib` 368 aprovados e 1 ignorado; `npm test` 119 aprovados; `npm run build` passou (pacote principal com 770,89 kB); `scripts/check-windows.sh` passou, somente tipos. Os testes novos cobrem a separação dos níveis, sobras recentes, uma pasta que mudou depois da prévia, itens forjados fora do lugar exato, cópias de segurança, disco desconhecido e o esquecimento do resultado. A tela foi conferida no Chrome, com dados simulados de três discos, em 760 × 540 com movimento reduzido e em 1160 × 760.

**Não executado:** a procura numa pasta pessoal real, um segundo disco de verdade, a detecção de SSD ou HD, a leitura da Lixeira do Windows e a abertura das telas do sistema: L5.

## Etapa 9. Workspace

| Item | Situação |
| --- | --- |
| 1. Workspace | Implementado: projeto, pastas, arquivos, aplicativos, páginas e contexto. Os caminhos do projeto são relativos e iguais nos dois sistemas |
| 2. Continuar aqui | Implementado, na tela e na Visão Geral |
| 3. Reabrir a sessão | Implementado, só com o que foi escolhido no próprio computador. A abertura dos programas não foi observada: W2 |
| 4. Git | Implementado. Buscar e enviar testados com repositórios temporários locais, sem servidor real: W6 |
| 5. Sincronização seletiva | Implementada, com sentidos, prévia, pausa, limites e histórico |
| 6. Conflitos e exclusões | Implementados e testados |
| 7. Diferenças entre sistemas | Maiúsculas, acentos, nomes reservados, links, caminhos longos e relógios testados no macOS. No Windows, só os tipos foram conferidos |
| 8. Segredos | `.env`, chaves e credenciais bloqueados, com aviso. Um arquivo suspeito pode ser liberado e bloqueado de novo |

**Pronto quando:** edições simultâneas, queda no meio, queda em cada etapa da troca, renomeação só de maiúsculas e exclusão em massa nos dois sentidos terminam sem perda de dados. Cada caso tem teste próprio, e um deles passa pela conexão real do Connect em loopback, com retomada e revogação.

**Verificações (25/12/2026, macOS ARM64):** `npm test` 114 aprovados; `npm run build` passou (pacote principal com 733,28 kB, com o aviso acima de 500 kB); `cargo test --locked --lib` 326 aprovados e 1 ignorado; os 43 testes do Workspace passaram em 12 repetições seguidas; `scripts/check-windows.sh` passou, somente tipos; `git diff --check` limpo. A compilação de depuração abriu por 14 segundos com identificador e pasta pessoal temporários, criou o banco novo e migrou o Connect da versão 11 para a 12, os dois íntegros.

**Verificado no Chromium, com dados simulados:** a tela vazia, com ofertas, com um projeto e com cinco decisões pendentes, em 1160×760 e 760×540, com movimento normal e reduzido, sem estouro nem erro no console. Diálogos, erro dentro do diálogo, foco, central de comandos e Visão Geral. Nomes anunciados, caminhos, endereços e chaves não aparecem no documento antes de **Mostrar informação**.

**Corrigido no caminho:** a limpeza da área recuperável podia travar o serviço, por segurar o banco durante a lista. Vinte projetos com contexto cheio passavam do tamanho de uma mensagem. Liberar um arquivo suspeito não tinha volta.

**Não executado:** dois computadores reais, qualquer execução no Windows, servidor Git real, abertura do VS Code pela tela, WKWebView e WebView2 instalados e leitor de tela.

## Etapa 10. Jogos

| Item | Situação |
| --- | --- |
| 1. Descoberta local | Implementada: GOG, Ubisoft Connect, EA App e Battle.net no Windows; Steam, aplicativos de jogos e seletor nativo no macOS. Leitores isolados. A Epic ganhou o teste que faltava. Nenhum launcher do Windows foi testado de verdade: G1 |
| 2. Computador de cada jogo | Implementado, com permissão por computador e o mesmo jogo unificado pelo nome |
| 3. Horas e conquistas | Implementadas para a Steam, com chave e consentimento. Testadas com uma Steam simulada, sem conta real: G3. Nas outras não há fonte oficial aberta |
| 4. Tempo medido | Implementado, desligado no começo e separado do informado pela Steam |
| 5. Organização | Implementada: última atividade, resumo, coleções, filtros, ordem, capas ausentes e espaço, medido como no Armazenamento |
| 6. Jogar no PC Gamer | Implementado em quatro fases, cada uma com a própria evidência. Testado com um computador simulado: G5 |
| 7. `docs/games.md` | Escrito, com a avaliação do Spotify |

**Pronto quando:** cada leitor tem teste. A amostra da Steam veio da estrutura real deste Mac, sem dados da pessoa. As outras foram reproduzidas de projetos abertos que leem os mesmos arquivos, listados em [games.md](games.md).

**Verificações (26/12/2026, macOS ARM64):** `npm test` 118 aprovados; `npm run build` passou (pacote principal com 763,36 kB, com o aviso acima de 500 kB); `cargo check --locked` passou, com 3 avisos já existentes; `cargo test --locked --lib` 362 aprovados e 1 ignorado; `scripts/check-windows.sh` passou, somente tipos; `git diff --check` limpo. A compilação de depuração abriu por 14 segundos com identificador e pasta pessoal temporários e criou os oito bancos íntegros, com o dos jogos na versão 1 e o do Connect na 13. A Biblioteca não foi aberta nessa execução.

**Verificado no Chromium, com dados simulados:** as quatro abas, a Biblioteca vazia e cheia, detalhes, erro dentro do diálogo, filtros, conta Steam, todas as fases do percurso e a central de comandos, em 1160×760 e em 760×540 com movimento reduzido, sem estouro nem erro no console. Chaves de computadores, caminhos e SteamID não aparecem no documento antes de **Mostrar informação**.

**Corrigido no caminho:** o leitor do Xbox tratava um arquivo binário como texto e nunca encontrou jogos. O leitor da Steam podia trocar o nome do jogo pelo de um item interno. Ao desconectar a Steam, a chave agora sai primeiro: antes, uma falha do cofre a deixaria guardada sem aparecer na tela.

**Não executado:** launchers reais no Windows, conta Steam real, medição com um jogo aberto, despertar de um computador, dois computadores reais, WKWebView e WebView2 instalados e leitor de tela.

## Etapa 11. Qualidade

| Item | Situação |
| --- | --- |
| 1. Segurança | [Modelo de ameaças](security.md), 251 comandos revistos, menos permissões, CSP mais fechada, 22 mil mensagens malformadas e atualização de quatro bibliotecas com falhas conhecidas |
| 2. Desempenho | [Metas escritas e medidas](performance.md) num MacBook M1. Módulos separados, busca mais rápida, menos releituras e efeitos que descansam. As listas mostram uma parte por vez, e os jogos fora da tela não são desenhados, no lugar de uma biblioteca de virtualização |
| 3. Robustez | Disco cheio, banco danificado, queda na migração, relógio alterado, rede instável, 100 mil arquivos e 90 dias de uso, todos simulados em testes |
| 4. Acessibilidade | 10 telas e 19 janelas conferidas com o axe em 1160 × 760 e 760 × 540, sem achados. Leitor de tela real: Q4 |
| 5. Idiomas | Português como padrão e inglês completo: 2.962 textos da interface e 519 do Rust. Um teste falha se faltar tradução. O Assistente ficou de fora, como na interface |
| 6. Atualizador | Notas, reinício em um clique, motivo da falha e nova tentativa. O fluxo foi testado com respostas simuladas. Aplicativo instalado: Q1 |
| 7. Linux e SteamOS | Os tipos conferem. Nada foi executado. O que falta está em [linux.md](linux.md) |

**Pronto quando:** as metas estão escritas. No macOS, foram medidas numa instalação nova; no Windows, ainda não. Nenhum problema P0, P1 ou de segurança conhecido está aberto.

**Verificações (26/12/2026, macOS ARM64):** `cargo test --locked --lib` 382 aprovados e 2 ignorados, que exigem um modelo local e a medição de 100 mil arquivos; `npm test` 139 aprovados; `npm run build` passou, com 431 kB na primeira tela; `scripts/check-windows.sh` e `scripts/check-linux.sh` passaram, somente tipos; `scripts/check-dependencies.mjs` sem vulnerabilidade conhecida em 728 pacotes do Cargo e 136 do npm; `git diff --check` limpo. Numa rodada anterior, um teste da área de transferência falhou porque o Mac suspendia no meio. Com o Mac acordado, ele passou em cinco rodadas seguidas, sem mudança no teste.

**Verificado no Chromium, com dados simulados:** a interface em inglês, a troca de idioma, a retomada da configuração inicial e o percurso da atualização, com falha, nova tentativa e reinício, em 1160 × 760 e 760 × 540.

**Não executado:** qualquer medição no Windows, o consumo com Connect, Memória e área de transferência ligados, a atualização de um aplicativo instalado, leitores de tela reais e qualquer execução no Linux.

**Limitação conhecida:** se o SYNC abrir com o relógio muito adiantado, a retenção da Memória apaga registros antes da hora.

## Etapa 12. Preparação da 1.0

| Item | Situação |
| --- | --- |
| 1. README e documentação | [README](../README.md) para quem usa, com três capturas e dados de exemplo, e [guia para desenvolvedores](desenvolvimento.md) |
| 2. Políticas e participação | [Privacidade](PRIVACIDADE.md), [contribuição](../CONTRIBUTING.md), [conduta](../CODE_OF_CONDUCT.md), [vulnerabilidades](../SECURITY.md), modelos de issue e de pull request, [roadmap](ROADMAP.md) resumido no começo e **Enviar uma opinião** no aplicativo |
| 3. Licenças | [Comparação e recomendação](LICENCAS.md). O `LICENSE` não foi criado |
| 4. Assinatura | `scripts/signing.mjs` e `release.yml` preparados, desligados sem segredos. Custos em [ASSINATURA.md](ASSINATURA.md) |
| 5. Site e vídeo | `site/`, com publicação só manual e desligada, e [roteiro](VIDEO.md) |
| 6. Tutoriais | 14 assuntos, e 13 depois da saída do RustDesk. Os nomes citados são conferidos por um teste contra a interface, nos dois idiomas |
| 7. Publicação | [RELEASE.md](RELEASE.md), com ordem, critérios e o que depende do usuário |

**Verificações (26/12/2026, macOS ARM64):** `cargo test --locked --lib` 382 aprovados e 2 ignorados; `npm test` 146 aprovados; `npm run build` passou; `scripts/check-windows.sh` e `scripts/check-linux.sh` passaram, somente tipos; `scripts/check-dependencies.mjs` sem vulnerabilidade conhecida; `git diff --check` limpo; nenhum link local quebrado nos documentos. Um pacote de teste do macOS foi montado com a configuração de publicação e levou o arquivo de licenças. Ele não foi aberto.

**Depois da retirada da IA local e do RustDesk (26/12/2026, macOS ARM64):** `cargo test --locked --lib` 378 aprovados e 1 ignorado; `npm test` 145 aprovados; `npm run build`, `scripts/check-windows.sh` e `scripts/check-linux.sh` passaram. Saíram os testes do que foi retirado, e os de cadastro foram refeitos para provar que um cadastro antigo sobrevive e que o ID não chega à tela. No Chromium, com dados simulados, em 1160 × 760 e 760 × 540 com movimento reduzido: Visão Geral, Dispositivos, cadastro sem pareamento, "Ligar e acessar" até o pedido de acesso e tutoriais. O acesso remoto entre computadores reais continua pendente (E1 a E5).

**Verificado no Chromium:** o site em 1280 e 390 pixels de largura, sem pedidos a outros endereços e sem achados do axe; os botões novos de Configurações em 1160 × 760 e 760 × 540, em português e inglês, com respostas simuladas.

**Não executado:** a assinatura e a notarização de verdade, o pacote do Windows com o arquivo de licenças, o workflow de publicação com as mudanças novas, a publicação do site e os botões de Configurações no aplicativo instalado.

**Limite dos avisos de licença:** 35 pacotes não trazem o texto da licença no próprio pacote. O arquivo mostra o nome, a versão, a licença e o endereço de cada um.

## Redesenho da interface

Pedido do usuário em 25/12/2026, com duas imagens de referência: um painel escuro com brilho laranja e esfera em malha, e um mapa em constelação com nós azuis e violeta. Elas serviram de direção, sem copiar telas, textos ou marcas.

| Item | Feito |
| --- | --- |
| Base | Cores, superfícies, cantos e fonte em `tokens.css`, com as regras em [motion-system.md](motion-system.md). Todas as telas usam os mesmos tokens. |
| Navegação | `Sidebar.tsx` no lugar do dock, com grupos. A barra superior mostra onde a pessoa está. |
| Visão Geral | `constellation.ts` calcula o mapa e `DeviceMap.tsx` o desenha. `useHomeFacts.ts` lê os estados pelos comandos que já existiam. Nenhum comando novo no Rust. |
| Esfera | Malha em Canvas 2D no lugar do shader WebGL. |
| Ícone | O mesmo desenho de `SyncMark.tsx`, em `src-tauri/icons`. |
| Privacidade | A tela de Armazenamento deixou de usar a impressão digital do outro computador em identificadores internos da página. Ela não aparecia, mas não precisava estar ali. |

**Verificado no Chromium, com dados simulados:** as 9 telas em 1160×760 e 760×540, com movimento normal e reduzido, sem erro no console; mapa com 0, 2, 5 e 8 computadores; lista; seleção; central de comandos; configuração inicial; limpeza do armazenamento; sessão remota; pedidos pendentes; barra da janela no estilo do Windows; foco visível em cada item do menu e da barra.

**Não executado:** a interface no WKWebView e no WebView2 do aplicativo instalado, alto contraste do Windows, leitor de tela e consumo de bateria. Roteiro U1 em [VALIDACAO.md](VALIDACAO.md).

## Decisões

| Etapa | Decisão | Motivo |
| --- | --- | --- |
| 0 | A branch parte da `origin/main`, e não da `main` local | A `main` deste Mac estava na 0.1.5, 26 commits atrás e sem divergência. Ela não foi alterada. |
| 0 | O Windows é conferido com `cargo check` e um compilador C de fachada | `cargo check` não liga o binário. Encontra erros de tipo sem instalar o SDK da Microsoft. |
| 0 | `npm test` passa a usar um padrão de arquivos | A lista manual deixava um teste novo de fora sem aviso. |
| 1 | A negociação usa o ALPN do TLS, e não um campo novo no protocolo | A 0.2.3 recusa campos desconhecidos. O ALPN deixa cada lado escolher antes da primeira mensagem. |
| 1 | Restaurar um banco reduz permissões | Uma cópia antiga poderia trazer de volta um compartilhamento já revogado. |
| 1 | A revogação acontece antes da limpeza das cópias | Uma falha ao apagar um arquivo não pode impedir uma revogação. |
| 1 | Sem o registro local, uma ação sensível só roda por confirmação na tela | Nada sensível acontece sozinho sem deixar rastro. |
| 1 | As regras do formato novo, na etapa 4, ficam em outro arquivo | A 0.2.3 apaga, ao salvar, regras que não entende. |
| 2 | Trocar rotas só pela rede local, com um gesto em cada lado | O par já está autenticado ali. Uma oferta pela rede privada permitiria mudar a rota a distância. |
| 2 | O endereço local de um par só é discado na mesma rede | Fora dela, uma VPN poderia levar a conexão a outra máquina com o mesmo endereço. |
| 2 | Motivos novos do Bridge só vão para quem negociou `sync-connect/2` | A 0.2.3 recusaria a resposta inteira. Ela recebe o motivo antigo mais próximo. |
| 2 | "Relógio diferente" só é informado a quem tem permissão | Sem isso, qualquer par saberia que o destino existe. |
| 2 | Um aceite por envio, guardado no destino, e não por arquivo | Permite pastas e retomada sem perguntar de novo. O aceite fixa título, quantidade e tamanho. |
| 2 | A retomada confere bloco a bloco relendo os dois discos | Só o tamanho do parcial não prova que ele está íntegro depois de uma queda de energia. |
| 2 | Caminhos soltos na janela ficam no Rust | A tela não pode pedir o envio de um caminho qualquer. |
| 2 | Envios pausados expiram em 7 dias sem progresso | Evita arquivos incompletos esquecidos e um aceite sem prazo. |
| 2 | O Connect guarda o próprio identificador de instalação | Recriar a Memória não pode desfazer pareamentos. |
| 2 | Religar um cadastro sempre pede confirmação e não herda permissões | A mesma instalação anunciada com outra chave é um indício, não uma prova. |
| 2 | Histórico e busca seguem em tabelas separadas, unidos só na lista | O compartilhamento aponta para a autorização de busca. Fundir as tabelas mudaria permissões já dadas. |
| 2 | A autorização de outro disco guarda a identidade do disco | Uma letra ou um ponto de montagem pode passar a ser outro disco. |
| 2 | Triggers do SQLite marcam o que mudou para o Connect | Cobrem todo caminho de gravação, sem depender de lembrar de avisar em cada um. |
| 2 | Fechar a janela continua minimizando | É o comportamento desde a 0.2, e o ícone fica visível. A documentação dizia bandeja. |
| 2 | O diagnóstico só tem números e nomes fixos do SYNC | Nada precisa ser ocultado na exportação, porque nada sensível entra nela. |
| 2 | Compactar sozinho só na abertura, com 16 MiB e um quarto do banco sem uso | Compactar regrava o banco inteiro. Durante o uso, travaria a Memória. |
| 2 | Limite de 300 mil itens na busca, somando as pastas | Várias pastas de 50 mil itens não tinham um teto comum. |
| 2 | "Continue de onde parou" espera o cursor e o foco saírem para trocar a lista | Trocar um item sob o cursor levaria a abrir outra coisa. |
| 2 | Um arquivo Git com o mesmo tamanho e outra data fica "a confirmar" | Afirmar que mudou seria falso depois de um `touch`, e a leitura do conteúdo não foi autorizada. |
| 2 | A configuração inicial só abre sozinha numa instalação sem nada configurado | Quem atualiza já fez essas escolhas. Ela continua em Configurações e nos comandos. |
| 3 | O ChatGPT é a IA principal e o Ollama só responde em emergência | Pedido do usuário em 24/12/2026. Muda a ordem de provedores do plano. |
| 3 | O plano do ChatGPT é usado pelo login oficial para outros aplicativos | A OpenAI emite um token próprio para o SYNC. Nada é extraído de outro aplicativo, como o plano exige. |
| 3 | Sem Claude, nem por chave de API | Pedido do usuário. A Anthropic [não permite](https://code.claude.com/docs/en/legal-and-compliance) usar a assinatura em aplicativos de terceiros. O provedor por chave está no commit `80056ba`. |
| 3 | O Assistente fica fora da interface por enquanto | Pedido do usuário em 24/12/2026. Nada dele aparece ou roda, e o código continua no repositório. |
| 3 | Sem Codex e sem Claude Code | São agentes com ferramentas próprias, e não foi possível provar que ficariam limitados às do SYNC. |
| 3 | A troca para a IA de emergência é sempre um clique | Ela pesa no computador e responde pior. |
| 3 | As dicas de conta não vão no endereço de entrada | O endereço passa pela linha de comando que abre o navegador, visível a outros programas. |
| 4 | As regras antigas passam para o arquivo novo só na primeira mudança | Voltar à 0.2.3 sem ter mudado nada continua possível. |
| 4 | Falta de autorização impede a regra inteira | Rodar metade de uma sequência pode ser pior do que não rodar. |
| 4 | Uma ação que passou do prazo não é repetida | Ela pode ter sido feita, e repetir enviaria ou despertaria duas vezes. |
| 4 | A execução pelo botão ignora gatilho e condições, e confirma as ações sensíveis | É um pedido direto. A autorização da regra vale para quando ninguém está olhando. |
| 4 | A rede é reconhecida pelo roteador, e não pelo nome do Wi-Fi | O nome exige permissão de localização nos dois sistemas. |
| 4 | O aviso de uma pergunta não leva o texto dela | Ele pode aparecer na tela bloqueada. |
| 5 | O que chega nunca é reenviado sozinho | Evita o loop entre três computadores sem depender de relógio ou de contagem de saltos. |
| 5 | Os segredos ficam retidos também no envio manual | Quem usa o atalho nem sempre lembra o que copiou. O motivo aparece na tela. |
| 5 | O que foi copiado antes de ligar, na pausa ou com a tela bloqueada não sai depois | A pessoa não esperava que aquilo fosse enviado. |
| 5 | Com "Perguntar" no macOS, o automático não lê | Cada cópia abriria um aviso do sistema. |
| 5 | O histórico não tem criptografia própria, e a tela diz isso | A chave ficaria na mesma conta do sistema. O prazo curto e a exclusão protegem mais. |
| 5 | As imagens perdem os metadados e o perfil de cor | Autor e local não podem ir junto sem a pessoa perceber. |
| 6 | Transporte pelo iroh, só com o servidor da própria pessoa | Os servidores públicos do projeto não são recomendados para dados sensíveis. Sem servidor configurado, nada sai. |
| 6 | O TLS do pareamento corre por dentro do transporte | A identidade e as permissões não dependem do iroh nem do servidor. |
| 6 | Chave separada para o transporte | O servidor nunca vê a identidade do Connect. |
| 6 | Quem não está na lista é ignorado sem resposta | Responder já entregaria os endereços deste computador. |
| 6 | O identificador só é trocado pela rede local ou privada | Quem chega pela internet não pode mudar a própria rota. |
| 6 | Retirar a permissão não avisa o outro lado pela internet | O avisado seria alguém que acabou de perder o acesso. Ele fica sabendo pela rede local ou privada. |
| 6 | Sem abertura de porta no roteador, publicação em DNS nem DNS público de reserva | Nada fica exposto e nenhum terceiro recebe dados sem a pessoa saber. |
| 7 | Codificador do sistema e WebCodecs, sobre a conexão do Connect | Atraso de cerca de 11 ms até desenhar, sem codificador próprio nem segunda identidade. Comparação em [remote.md](remote.md). |
| 7 | Sem aviso, atalho ou registro, a sessão não começa | Quem está no computador precisa sempre ver, encerrar e saber depois. |
| 7 | Permissões de acesso remoto não aumentam durante uma sessão com controle | O clique poderia ser de quem está controlando. |
| 7 | Ver a tela do Windows fica marcado como experimental | Nenhum teste usou um PC com tela. A permissão começa desligada. |
| 7 | Letras seguem como texto, e atalhos, pela posição | Acentos e layouts diferentes funcionam. "Teclas de jogo" envia tudo pela posição. |
| 8 | A limpeza fica fora do catálogo de ações | Assim nem o Assistente nem uma automação conseguem pedi-la, por construção. |
| 8 | Pastas próprias, separadas das da Memória | Autorizar a busca não é autorizar a limpeza. |
| 8 | A limpeza decide pelo caminho, do zero | O que a análise guardou pode estar velho ou ter sido alterado. |
| 8 | Uma pasta em que qualquer arquivo mudou fica inteira | Não há como saber se a mudança importa. |
| 8 | Sem Lixeira, sem limpeza | O Windows apagaria de vez o que não cabe nela. O SYNC interrompe antes disso. |
| 8 | Só análises pedidas pela pessoa | Ler o disco em segundo plano gastaria bateria e surpreenderia. |
| 8 | No disco do sistema, só a pasta pessoal | O resto pertence ao sistema e aos programas. |
| 8 | Outros computadores veem totais, sem nomes de discos ou pastas | É o suficiente para saber onde falta espaço. |
| 8 | A procura por disco guarda o resultado só na memória | O clique autoriza aquela leitura, e não um acesso permanente ao disco. |
| 8 | "Seguro" exige um lugar exato conhecido, e não um nome parecido | Uma pasta chamada `temp` pode ser da pessoa. |
| 8 | O SYNC mostra a Lixeira, mas continua sem esvaziá-la | É a última chance de recuperar algo. Mudar isso enfraqueceria uma garantia e depende de um pedido. |
| 9 | Cada computador só escreve na própria pasta e busca do outro | Sem mensagem para gravar ou excluir, um par comprometido não altera nada aqui sem as conferências daqui. |
| 9 | Contagem de versões por computador, e não data | Relógios diferentes fariam uma versão velha vencer. |
| 9 | O arquivo antigo é movido, nunca substituído | Uma falha em qualquer ponto deixa as duas versões no disco. |
| 9 | A área recuperável fica na pasta do projeto | Mover no mesmo disco é imediato e não depende de espaço. O Git a ignora. |
| 9 | Exclusão em massa para nos dois lados | Um disco desconectado ou um comando errado não pode esvaziar o outro computador. |
| 9 | Branches diferentes param a troca | Trocar de branch muda muitos arquivos de uma vez e misturaria dois trabalhos. |
| 9 | Ajustes do editor ficam de fora | Podem mandar o editor executar comandos vindos de outro computador. |
| 9 | O Git recusa projetos com comandos próprios ou verificação antes do envio | Rodar esses programas pelo SYNC seria executar algo que a pessoa não viu. |
| 9 | Dividir começa em "Só mostrar onde parei" | É a opção que não copia nada. |
| 9 | O Workspace fica fora das automações e do Assistente | Nenhuma cópia ou decisão acontece por um pedido que não veio da tela. |
| 10 | A lista cifrada do EA App não é aberta | Seria contornar uma proteção. Os programas instalados e o arquivo do instalador bastam para a maioria dos jogos. |
| 10 | Horas da Steam e tempo medido nunca são somados | Podem contar a mesma partida, e a soma seria inventada. |
| 10 | A Steam só é consultada com um clique | Os termos dela pedem isso, e nada sai do computador sem a pessoa saber. |
| 10 | O mesmo jogo é reconhecido pelo nome, com a opção de separar | Não existe um número comum às plataformas. A pessoa corrige quando o nome engana. |
| 10 | O outro computador só recebe a lista, sem um pedido para abrir jogos | Abrir programas de longe já tem um caminho com consentimento: o acesso remoto. |
| 10 | O percurso não abre o acesso remoto sozinho | O pedido tem as próprias escolhas, e o outro lado precisa aceitar. |
| 11 | Um banco danificado recomeça vazio, com o arquivo guardado por 30 dias | Um módulo parado para sempre é pior, e a pessoa ainda pode tentar recuperar o arquivo. Memória e Connect pedem confirmação. |
| 11 | Os textos continuam em português no código, e a compilação os troca | O código fica legível, e um teste acusa o que faltar traduzir. |
| 11 | As notas da versão aparecem como texto simples | Vêm da internet, e um link ali poderia enganar. |
| 11 | Trocar o idioma recarrega a janela | Evita uma tela com os dois idiomas. O que está em andamento no Rust continua. |
| 11 | No Linux, o Connect não liga sem um cofre do sistema | Gravar a chave privada em arquivo comum seria menos seguro que nos outros sistemas. |
| 11 | O CI do Linux não reprova a verificação | É uma avaliação, e não um sistema com suporte. |
| 12 | Segredos de assinatura pela metade param a publicação | Publicar sem assinatura por engano seria pior do que não publicar. |
| 12 | O Windows assina pela SSL.com ou pela Microsoft | A SSL.com vende para pessoa física e assina no GitHub. A Microsoft hoje não atende o Brasil, e foi mantida para o caso de mudar. |
| 12 | A opinião vai para as issues do GitHub | Não cria conta nova, servidor nem coleta dentro do aplicativo. |
| 12 | Os contatos não mostram e-mail | O repositório é público. Falhas e conduta usam o canal privado do GitHub, que o usuário precisa ligar. |
| 12 | O site não usa script, cookie nem arquivo de fora | Combina com a política de privacidade e dispensa aviso de cookies. |
| 12 | O instalador de teste se chama `0.8.0-teste` | Vem antes da 0.8.0, então a versão pública aparece como atualização para quem testou. |
| 12 | A próxima versão sugerida é a 0.8.0, com o que era da 0.9 | Foi tudo feito sobre a mesma base. Separar exigiria desfazer trabalho testado. |
| 12 | A IA local saiu do código, e o ChatGPT continua fora da interface | Pedido do usuário em 26/12/2026. A autorização por categoria passa a valer sempre, sem exceção para um modelo daqui. |
| 12 | O RustDesk saiu do SYNC | Pedido do usuário em 26/12/2026, porque existe o acesso remoto próprio. Perde-se o acesso à tela de login. Mostrar a tela de um Windows ainda precisa do teste em um computador real (E1 a E5). |
| 12 | O ID antigo do RustDesk fica no arquivo, sem uso | A atualização não apaga o que a pessoa cadastrou, e o cadastro continua até ser pareado ou removido. |
| Remoto | Entrar sem aceite passou a exigir senha, digitada a cada acesso | Pedido do usuário em 26/12/2026. O pareamento prova o computador, e a senha prova a pessoa: um notebook furtado não abre os outros. Por isso ela também não é guardada em quem entra. |
| Remoto | O Windows ganhou um serviço opcional para a tela de login e os avisos do sistema | Pedido do usuário em 26/12/2026. Muda, só para quem ligar, a regra de que ninguém entra com a tela bloqueada e a exclusão de "desvio de proteções do sistema" do plano. |
| Remoto | Mouse e teclado na tela de login logo depois de ligar | Relato de 27/12/2026: num PC físico, a tela de login apareceu sem aceitar gestos. A causa nele ainda não foi confirmada. Foram corrigidos dois caminhos que dão esse sintoma: a permissão antiga guardada no serviço, que agora pede atualização ao ligar Controlar, e uma falha ao abrir o mouse e o teclado, que agora é tentada de novo e anotada. Em 27/12/2026, o CI entrou pela tela de login de um Windows Server 2025, sem ninguém na frente e só pela rede, com o mouse e a senha enviados de longe. |
| Remoto | A sessão com senha termina no serviço, e não no SYNC da pessoa | Se o serviço confiasse no SYNC, qualquer programa da conta poderia usá-lo para responder "Sim" a um aviso do Windows. |
| Remoto | O serviço vai para Arquivos de Programas e só muda com um administrador | O SYNC é instalado na pasta da pessoa. Um serviço do sistema que rodasse dali seria trocado por qualquer programa. |
| UI | Laranja para a ação da pessoa, azul e violeta para dados e conexão | Uma cor por significado deixa claro onde clicar. |
| UI | Azul e violeta nunca separam estados sozinhos | São próximos para quem não distingue bem as cores. Forma, traço e texto também mudam. |
| UI | O mapa só mostra o que o SYNC confirmou | Um mapa bonito com ligações inventadas enganaria. |
| UI | A esfera saiu do WebGL | Fios em Canvas 2D custam cerca de 0,3 ms por quadro e funcionam sem aceleração. |

## Dependências

| Etapa | Mudança | Motivo |
| --- | --- | --- |
| 0 | Atualização de `vite` e `semver` no `package-lock.json`, por `npm audit fix` | Uma falha crítica e uma moderada, ambas só em desenvolvimento. Dentro das faixas já declaradas. |
| 8 | Recursos `Win32_System_IO` e `Win32_System_Ioctl` do `windows-sys` | Perguntar ao Windows se o disco é SSD ou HD, sem administrador. |
| 1 | Recurso `backup` do `rusqlite` | Cópia consistente de um banco aberto, pela API do próprio SQLite. |
| 1 | `tauri-plugin-notification` 2.8.1 (Apache-2.0 ou MIT) | Notificações nativas nos dois sistemas, pelo plugin oficial. Usado só no Rust, sem permissão para o frontend. |
| 1 | Recurso `Win32_System_Diagnostics_ToolHelp` do `windows-sys` | Lista processos sem abrir o `tasklist` a cada verificação. |
| 2 | Recurso `Win32_System_Power` do `windows-sys` | Pedir ao Windows para não suspender e ler se há tomada. No macOS é usado o `caffeinate` do sistema. |
| 2 | `objc2-foundation` 0.3 (MIT) direto, já presente por `objc2-app-kit` | Pedir ao macOS que não desacelere o SYNC com o Connect ativo. |
| 2 | Recurso `Win32_System_ProcessStatus` do `windows-sys` | Ler a memória do próprio processo no Windows. |
| 3 | Recurso `time` do `tokio`, que já vinha com o Tauri | Cancelar e limitar a espera de uma resposta. O `reqwest`, o `ring` e o `base64` também já faziam parte do projeto. |
| 4 | Recurso `Win32_Security` do `windows-sys` | Pedir ao Windows o privilégio necessário para suspender. |
| 5 | `tauri-plugin-global-shortcut` 2.4.1 (Apache-2.0 ou MIT), que traz o `global-hotkey` | Atalho em qualquer aplicativo, pelo plugin oficial. Registra uma combinação e não lê as teclas. Usado só no Rust. |
| 5 | `png` 0.18 (MIT ou Apache-2.0), que já vinha com o Tauri | Conferir e regravar imagens sem metadados. |
| 5 | Mais recursos de `objc2-app-kit`, `objc2-foundation` e `windows-sys` | Ler e escrever a área de transferência pelas APIs de cada sistema. |
| — | `argon2` 0.6 (MIT ou Apache-2.0), sem os recursos padrão, e o recurso `serde` do `zeroize` | Guardar a senha do acesso remoto como um resumo caro de testar e limpar da memória o que foi digitado. O `ring`, que já existia, só tem PBKDF2, mais barato de atacar com placa de vídeo. |
| 6 | `iroh` 1.7 (MIT ou Apache-2.0), só com `tls-ring` | Atravessar roteadores e usar um servidor de passagem próprio. Sem os recursos padrão, que incluem abertura de porta e métricas. O `Cargo.lock` ganha 171 pacotes, contando os dos testes, sem licença incompatível. `url`, `form_urlencoded`, `rustls-webpki` e `webpki-roots` mudaram de versão junto. |
| 6 | Recursos `macros`, `rt-multi-thread` e `sync` do `tokio` | O transporte tem um runtime próprio, com um fio, que só existe enquanto a rota está ligada. |
| 6 | `iroh-relay` 1.7, só nos testes | Um servidor de passagem de verdade no endereço local. Não vai no aplicativo. |
| 7 | `objc2-screen-capture-kit`, `objc2-video-toolbox`, `objc2-core-media`, `objc2-core-video`, `objc2-core-graphics`, `objc2-core-foundation`, `objc2-core-audio-types`, `block2` e `dispatch2` (MIT, Zlib ou Apache-2.0), só no macOS | Captura, codificação e gestos pelas APIs da Apple. As duas primeiras bibliotecas do sistema são ligadas de forma opcional, para o SYNC abrir em versões antigas. |
| 7 | `windows` 0.62 (MIT ou Apache-2.0), só no Windows | Captura, Media Foundation e som usam COM, que o `windows-sys` não cobre com segurança. |
| 8 | Recursos `NSError`, `NSFileManager` e `NSURL` do `objc2-foundation` | Mandar à Lixeira e reconhecer itens do iCloud pelas APIs da Apple. |
| 8 | Recursos `Win32_System_Com` e `Win32_UI_Shell` do `windows`, e `windows-core` 0.62 (MIT ou Apache-2.0) direto, que já vinha com ele | Usar a Lixeira do Windows com um vigia que recusa a exclusão definitiva. |
| 9 | `icu_normalizer` 2 (Unicode-3.0) direto, que já vinha com o Tauri | Comparar nomes com acentos, que o macOS e o Windows podem gravar de formas diferentes. |
| — | Recursos `Win32_System_Services`, `Win32_System_Pipes`, `Win32_System_StationsAndDesktops`, `Win32_Security_Authorization`, `Win32_UI_HiDpi` e outros do `windows-sys` | O serviço da tela de login: registro no Windows, canal entre processos e a área protegida. Nenhum pacote novo. |
| UI | `@fontsource-variable/figtree` 6.0.0 (OFL-1.1) | Fonte da interface, embutida no aplicativo. Nada é baixado de fora ao abrir. |
| 11 | `rusqlite` 0.44, com o recurso `fallible_uint`, `quick-xml` 0.43, `serde_json` e `cookie` atualizados | Versões anteriores tinham falhas conhecidas. O recurso mantém a gravação de números sem sinal com conferência de limite. |
| 11 | `tauri-plugin-dialog`, `tauri-plugin-global-shortcut` e `libc` valem também para Linux | Já faziam parte do projeto. Nada muda no Windows e no macOS. |
