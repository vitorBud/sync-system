# Progresso até a base da 1.0

Acompanha a execução de [MEGA_PROMPT.md](MEGA_PROMPT.md). Para retomar: leia este arquivo, confira `git status` e `git log` e continue do "Ponto exato".

- **Branch:** `feat/sync-1.0`, criada a partir da `origin/main` na v0.2.3 (`f12dcff`). Sem push, merge, tag ou mudança de versão.
- **Ambiente desta execução:** MacBook com Apple Silicon. O código exclusivo do Windows tem os tipos conferidos por `scripts/check-windows.sh`, sem execução dos testes.

## Etapas

| Etapa | Tema | Estado |
| --- | --- | --- |
| 0 | Preparação | Concluída em 24/12/2026 |
| 1 | Fundação comum | Concluída em 24/12/2026; validação física pendente (V1 a V4) |
| 2 | Anywhere, Bridge e estabilidade | Em andamento |
| 3 | Assistente | Não iniciada |
| 4 | Automações | Não iniciada |
| 5 | Área de transferência | Não iniciada |
| 6 | Connect pela internet | Não iniciada |
| 7 | Acesso remoto próprio | Não iniciada |
| 8 | Armazenamento | Não iniciada |
| 9 | Workspace | Não iniciada |
| 10 | Jogos | Não iniciada |
| 11 | Qualidade | Não iniciada |
| 12 | Preparação da 1.0 | Não iniciada |

## Ponto exato

Etapa 2, no início.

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

## Dependências

| Etapa | Mudança | Motivo |
| --- | --- | --- |
| 0 | Atualização de `vite` e `semver` no `package-lock.json`, por `npm audit fix` | Uma falha crítica e uma moderada, ambas só em desenvolvimento. Dentro das faixas já declaradas. |
| 1 | Recurso `backup` do `rusqlite` | Cópia consistente de um banco aberto, pela API do próprio SQLite. |
| 1 | `tauri-plugin-notification` 2.8.1 (Apache-2.0 ou MIT) | Notificações nativas nos dois sistemas, pelo plugin oficial. Usado só no Rust, sem permissão para o frontend. |
| 1 | Recurso `Win32_System_Diagnostics_ToolHelp` do `windows-sys` | Lista processos sem abrir o `tasklist` a cada verificação. |
