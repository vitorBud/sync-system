# Publicar até a 1.0

O que falta para cada versão, em que ordem e o que depende de você. Situação de 28/12/2026.

## Onde estamos

As versões 0.3 a 0.7 do plano saíram juntas. A 0.7.0 trouxe automações, área de transferência, acesso remoto e armazenamento, e a 0.7.1 trouxe a interface nova. O Assistente, tema da 0.3, está no código e fora da interface por decisão sua. **Não publique as versões 0.3 a 0.6 separadas**: quem já está na 0.7.1 não as receberia.

| Ordem | Versão | O que traz | Situação |
| --- | --- | --- | --- |
| — | 0.3 a 0.6 | Assistente, automações, área de transferência e acesso remoto | Dentro da 0.7.0. O Assistente está fora da interface |
| — | 0.7.0 e 0.7.1 | Armazenamento e interface nova | Publicadas em 25/12/2026 |
| 1 | 0.8.0 | Workspace, Biblioteca nova, procura por disco, inglês, tutoriais e melhorias de segurança e desempenho | Publicada em 26/12/2026, antes dos testes abaixo, que continuam pendentes |
| — | 0.8.1 | Entrar com senha, tela de login e avisos do Windows, e a correção do endereço das atualizações | Publicada em 26/12/2026. Conferida num Windows descartável do CI; o roteiro E6 está pendente |
| — | 0.8.2 | Mouse e teclado na tela de login do Windows logo depois de ligar | Publicada em 27/12/2026. O CI entrou pela tela de login de um Windows descartável, sem ninguém na frente; o roteiro E6 ainda precisa de um PC físico. As notas no `latest.json` saíram vazias, como na 0.8.1, e o aplicativo não as mostra. A página da versão está completa |
| — | 0.8.3 | Envios que esperam um computador ainda sem resposta, e o motivo do código vencido | Publicada em 28/12/2026. CI aprovado nos três sistemas, e os dois arquivos de atualização foram baixados sem login e conferem com a chave do projeto. Falta ver em computadores reais. As notas no `latest.json` continuam vazias |
| 2 | 0.8.x | Correções do que os testes físicos mostrarem, e a primeira versão assinada | Depende dos testes e dos certificados |
| 3 | 0.9.0 | Candidata à 1.0: nenhuma função nova, só correções | Depende da 0.8.x |
| 4 | 1.0.0 | A mesma 0.9, depois de uso real sem problema grave | Depende do tempo de uso |

O código da 0.9 do plano (segurança, desempenho, inglês e recuperação) já está pronto e sai na 0.8.0, porque foi feito sobre a mesma base. Separar exigiria desfazer trabalho testado.

## Critérios

Os roteiros estão em [VALIDACAO.md](VALIDACAO.md). Anote cada resultado lá, com data, versão e sistema.

### 0.8.0

Antes de publicar:

- [ ] CI aprovado no Windows e no macOS, no commit que vai receber a tag.
- [ ] Cópia da pasta de dados do SYNC em cada computador.
- [ ] **L2**, a Lixeira, com arquivos criados para o teste, no Mac e num Windows.
- [ ] **W1, W3 e W4**, o Workspace, com um projeto de teste entre um Windows e um Mac.
- [ ] **V6**, a primeira abertura numa conta de teste.

Logo depois de publicar, na atualização de verdade:

- [ ] **Q1**: os pareamentos, os ajustes e o histórico continuam depois de atualizar da 0.7.1.
- [ ] **Q2** e **U1**: a interface, em português e em inglês.
- [ ] O arquivo aberto em **Configurações → Licenças de terceiros**.

### 0.8.x

- [ ] Área de transferência: C1 a C5.
- [ ] Acesso remoto: E1 a E3 e E5. O E4, que mostra a tela de um Windows, decide se essa parte deixa de ser experimental.
- [ ] Armazenamento: L1 e L3 a L5.
- [ ] Workspace: W2, W5 e W6.
- [ ] Jogos: as cinco verificações da Biblioteca, G1 a G5, na segunda metade do arquivo.
- [ ] Automações: R1 a R4, V3 e V4.
- [ ] Rede: os roteiros do PC Gamer, do Avell e do MacBook, e a internet, N1 a N4.
- [ ] Transferências, reinstalação e pastas: T1, T2, I1 e P1.
- [ ] Primeira versão assinada: **Z1** e [ASSINATURA.md](ASSINATURA.md).

Uma função que não passar fica marcada como experimental ou sai da tela até a correção.

### 0.9.0

- [ ] Nenhum problema aberto que perca dados, exponha dados, dê acesso indevido ou impeça o SYNC de abrir.
- [ ] Todos os roteiros acima com resultado anotado.
- [ ] **Q3 a Q5** e **V5**: consumo, leitor de tela e pasta grande, dentro das [metas](performance.md) ou com a meta revista.
- [ ] `node scripts/check-dependencies.mjs` sem falha conhecida.
- [ ] Licença escolhida e `LICENSE` criado.
- [ ] Alguém que não conhece o SYNC instalou e pareou dois computadores só com o README e os tutoriais.

### 1.0.0

- [ ] 30 dias de uso da 0.9 nos três computadores, sem problema grave. O prazo é uma sugestão, e o que vale é o uso.
- [ ] Atualização da 0.9 para a 1.0 testada nos dois sistemas.
- [ ] Instaladores assinados, ou a decisão registrada de publicar sem assinatura, com o aviso no README e no site.
- [ ] Site no ar, vídeo gravado com funções validadas e canal privado de vulnerabilidades ligado.

## O que depende de você

| O quê | Onde | Para quando |
| --- | --- | --- |
| Testes nos três computadores | [VALIDACAO.md](VALIDACAO.md) | 0.8.0 em diante |
| Autorizar envio, junção na `main`, número da versão e tag | Aqui, uma vez por ação | Cada versão |
| Ligar o canal privado de vulnerabilidades | GitHub → Settings → Advanced Security → Private vulnerability reporting | Antes de levar o `SECURITY.md` à `main` |
| Escolher a licença | [LICENCAS.md](LICENCAS.md) | 0.9.0. Antes, se quiser a assinatura gratuita |
| Comprar ou pedir os certificados e criar os segredos | [ASSINATURA.md](ASSINATURA.md) | 0.8.x |
| Guardar uma cópia da chave de atualização fora do GitHub | Gerenciador de senhas | O quanto antes |
| Ligar o GitHub Pages e publicar o site | Abaixo | 0.8.0 ou depois |
| Descrição, endereço e assuntos do repositório | GitHub → About | Junto com o site |
| Gravar o vídeo | [VIDEO.md](VIDEO.md) | Depois dos testes |

A `main` ainda está na 0.2.3. O README, os modelos de issue, a política de vulnerabilidades e os links do site só aparecem para o público depois que a `feat/sync-1.0` for juntada a ela.

## Instalador de teste

Serve para fazer os roteiros antes de publicar. Ninguém recebe esse instalador como atualização.

1. Copie a pasta de dados do SYNC em cada computador, com o aplicativo fechado. O instalador de teste **substitui o SYNC instalado e usa os mesmos dados**. Um banco já atualizado pode não abrir na versão anterior, e a cópia é o caminho de volta.
2. No GitHub, abra **Actions → Verificar Sync System → Run workflow** e escolha a branch. Os testes rodam primeiro.
3. No fim da execução, baixe `sync-teste-nsis` para o Windows e `sync-teste-dmg` para o Mac. Eles ficam disponíveis por 14 dias, para quem tem conta no GitHub.
4. O número aparece como `0.8.0-teste`. Quando a 0.8.0 sair, ela aparece como atualização, o que já serve para o Q1.

Não envie outro commit enquanto a execução roda: ela é cancelada.

## Passo a passo de uma versão

1. Confira os critérios acima e o CI do commit.
2. No `CHANGELOG.md`, troque **Não publicado** pela versão, com título e a data da publicação. Esse texto vira as notas mostradas no aplicativo.
3. Mude o número em `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` e `src-tauri/tauri.conf.json`.
4. Confira se o `README.md` e as capturas mostram o que a versão traz.
5. Rode as verificações do [guia para desenvolvedores](desenvolvimento.md), faça o commit e envie.
6. Com o CI aprovado, crie e envie a tag, como `v0.8.0`. O workflow testa, monta os instaladores, confere e publica nos dois sistemas.
7. Baixe os dois instaladores pela página pública e abra cada um. Confira se os endereços do `latest.json` começam com `https://github.com/`, e não com `https://api.github.com/`, que aceita só 60 pedidos por hora por rede. O workflow já troca e confere isso.
8. Atualize um computador por vez, começando pelo que tem menos coisa importante.

Se o GitHub não conseguir uma máquina, refaça só o trabalho que falhou. O rascunho continua o mesmo.

**Se uma versão sair com problema grave:** não apague a tag nem troque os instaladores. Publique uma versão nova com a correção. O SYNC não volta para uma versão anterior sozinho, porque os bancos já podem ter mudado de formato.

## Publicar o site

O conteúdo está em `site/`, sem dependências e sem pedidos a outros endereços. Para ver no computador: `python3 -m http.server 5198 --bind 127.0.0.1 -d site`.

1. Publique antes a 0.8.0: as imagens e os textos do site mostram funções dela.
2. Junte a branch à `main`.
3. Em **Settings → Pages**, escolha **GitHub Actions** como origem.
4. Em **Actions → Publicar o site**, use **Run workflow**. Ele só roda por esse botão e só na `main`.
5. Confira `https://vitorbud.github.io/sync-system/` e coloque o endereço no **About** do repositório.
