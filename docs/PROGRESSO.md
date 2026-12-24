# Progresso até a base da 1.0

Acompanha a execução de [MEGA_PROMPT.md](MEGA_PROMPT.md). Para retomar: leia este arquivo, confira `git status` e `git log` e continue do "Ponto exato".

- **Branch:** `feat/sync-1.0`, criada a partir da `origin/main` na v0.2.3 (`f12dcff`). Sem push, merge, tag ou mudança de versão.
- **Ambiente desta execução:** MacBook com Apple Silicon. O código exclusivo do Windows tem os tipos conferidos por `scripts/check-windows.sh`, sem execução dos testes.

## Etapas

| Etapa | Tema | Estado |
| --- | --- | --- |
| 0 | Preparação | Concluída em 24/12/2026 |
| 1 | Fundação comum | Em andamento |
| 2 | Anywhere, Bridge e estabilidade | Não iniciada |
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

Etapa 1, no início.

## Linha de base (24/12/2026, macOS ARM64)

| Verificação | Resultado |
| --- | --- |
| `npm test` | 54 aprovados |
| `npm run build` | passou; bundle principal com 527,24 kB (161 kB em gzip) |
| `cargo check --locked` | passou, com 2 avisos já existentes |
| `cargo test --locked --lib` | 82 aprovados. A referência de 83 é do Windows, que tem testes próprios |
| `scripts/check-windows.sh` | passou (somente tipos) |
| `git diff --check` | sem erros |

## Decisões

| Etapa | Decisão | Motivo |
| --- | --- | --- |
| 0 | A branch parte da `origin/main`, e não da `main` local | A `main` deste Mac estava na 0.1.5, 26 commits atrás e sem divergência. Ela não foi alterada. |
| 0 | O Windows é conferido com `cargo check` e um compilador C de fachada | `cargo check` não liga o binário. Encontra erros de tipo sem instalar o SDK da Microsoft. |
| 0 | `npm test` passa a usar um padrão de arquivos | A lista manual deixava um teste novo de fora sem aviso. |

## Dependências

| Etapa | Mudança | Motivo |
| --- | --- | --- |
| 0 | Atualização de `vite` e `semver` no `package-lock.json`, por `npm audit fix` | Uma falha crítica e uma moderada, ambas só em desenvolvimento. Dentro das faixas já declaradas. |
