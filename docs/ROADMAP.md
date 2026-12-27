# Roadmap do SYNC System

O SYNC é uma central pessoal e open source que une computadores de sistemas diferentes: arquivos, projetos, aplicativos, jogos, automações, controle remoto e inteligência artificial. O diferencial é a integração entre essas partes, com dados locais, consentimento explícito e uma interface que qualquer pessoa entende.

Este roadmap segue a visão do [plano mestre](MASTER_PLAN.md) e o estado real medido na [auditoria da 0.2.0](AUDIT-0.2.0.md). Os códigos D1 a D18, R1 e V1 apontam para os problemas descritos na auditoria. Versões avançam por critérios de estabilidade, sem datas fixas.

## Situação atual

| | |
| --- | --- |
| **Publicado** | 0.8.0: Connect, transferências, Bridge, Memória, automações, área de transferência, acesso remoto, armazenamento e a interface nova |
| **Novo na 0.8.1** | Entrar com senha, e a tela de login e os avisos do Windows no acesso remoto |
| **Novo na 0.8.0** | Workspace, Biblioteca com sete lojas, procura do que apagar em cada disco, interface em inglês, tutoriais de todas as funções e melhorias de segurança e desempenho |
| **Depois, até a 1.0** | Correções dos testes em computadores reais, instaladores assinados e uso prolongado sem problema grave |
| **Pausado** | Assistente, que está no código e fora da interface |
| **Sem previsão** | Linux e Steam Deck ([avaliação](linux.md)), celular e Mac com Intel |

Não há datas prometidas. A ordem, os critérios e o que falta estão em [RELEASE.md](RELEASE.md). Para sugerir algo, [abra uma ideia no GitHub](https://github.com/vitorBud/sync-system/issues/new/choose).

O restante desta página é o plano detalhado de cada tema, com o estado técnico.

## Visão geral

| Tema do plano | Estado |
| --- | --- |
| 0.2.0 · Anywhere e consolidação | Publicado; validação física em andamento |
| 0.3.0 · Assistant | No código, fora da interface |
| 0.4.0 · Automation | Publicado na 0.7.0, em validação |
| 0.5.0 · Clipboard | Publicado na 0.7.0, em validação |
| 0.6.0 · Remote | Publicado na 0.7.0, em validação; mostrar a tela de um Windows é experimental |
| 0.7.0 · Storage | Publicado, em validação; a procura por disco saiu na 0.8.0 |
| 0.8.0 · Workspace | Publicado na 0.8.0; validação física pendente |
| Gaming | Publicado na 0.8.0; validação física pendente |
| 0.9.0 · Optimization | Publicado na 0.8.0; medições no Windows e em uso real pendentes |
| 1.0.0 · Primeira versão estável | Documentos, site e assinatura preparados; depende dos critérios de [RELEASE.md](RELEASE.md) |

## 0.2.0 · SYNC Anywhere

Objetivo: consolidar o que já existe e provar que funciona entre o PC Gamer, o Avell e o MacBook.

### Checkpoint 1 · Busca compartilhada confiável

Resolve D1, D2 e parte de D6. **Implementado e testado no Windows; validação física pendente.**

- A tela mostra quando nenhum arquivo pode ser compartilhado e qual passo falta.
- Uma pasta reautorizada pede nova escolha em vez de sumir em silêncio.
- Um erro interno nunca é tratado como revogação.
- Acrescentar uma pasta mantém a cópia anterior pesquisável. Retirar uma pasta descarta a cópia na próxima conexão.
- Validação de criação, renomeação e remoção entre Windows e macOS.

### Checkpoint 2 · Inicialização e vida em segundo plano

Resolve D5, D12 e D15 e mede D18. **D5 e D12 implementados na 0.2.3, D15 e a medição de D18 na `feat/sync-1.0`; validação física pendente.**

- O Connect volta a tentar até a identidade estar pronta. *(0.2.3)*
- Início com o sistema em Configurações, com solução para o macOS. *(0.2.3)*
- Suspensão, bloqueio, retomada e troca de rede validados.
- Medição de CPU, memória, bateria e crescimento dos bancos. *(leitura pronta na `feat/sync-1.0`; metas dependem do uso real)*

### Checkpoint 3 · Anywhere simples e validado

Resolve D4, D9 e D10. A conexão pela internet sem VPN faz parte da 0.7.0 ([detalhes](internet.md)).

- Sugestão do endereço privado e da porta, com cópia protegida.
- Teste de rota com uma resposta clara.
- Rede privada nunca confundida com a LAN.
- Validação com hotspot nos dois sentidos.

### Checkpoint 4 · Bridge de ponta a ponta

Resolve D3 e D11.

- Aviso, depois do envio, de que o SYNC do destino só responde após o login, sem afirmar que o PC está pronto. Até a 0.7.1, este ponto oferecia abrir o RustDesk.
- Motivo da recusa visível: relógio, interface ambígua ou permissão.
- Aviso sobre suspensão do computador usado como Bridge.
- Identificação da integração da Alexa, se o usuário quiser aproveitá-la.

### Checkpoint 5 · Preparação da versão

- D7 corrigido, por ser um defeito pequeno e isolado. *(0.2.3)*
- Testes automáticos em cada alteração e execução real em Apple Silicon (D16). *(0.2.3, testes; a abertura do app instalado em Apple Silicon segue manual)*
- Instalação limpa e atualização de 0.1.13 para 0.2.0.
- Documentação alinhada e versão alterada somente com aprovação.

### Pronto quando

- [ ] Não existe P0 ou P1 aberto.
- [ ] Um arquivo novo no PC aparece no Mac, e o inverso, em até 40 segundos na LAN.
- [ ] O Mac fora de casa pesquisa, transfere e volta para a LAN sem alterar nomes ou posições.
- [ ] O PC Gamer foi ligado pelo Avell a pedido do Mac fora de casa.
- [ ] A atualização preservou dispositivos, histórico, pareamentos e permissões nos dois sistemas.
- [ ] As limitações estão claras: depende de rede privada externa, sem relay próprio.

Relay próprio ou auto-hospedável e projetos em outros discos podem ficar para depois, desde que informados. Pastas em outros discos fixos (D17), a retomada de transferências (D13) e a recuperação do vínculo após troca de chave (D14) estão implementadas na `feat/sync-1.0`, com validação física pendente.

## 0.3.0 · SYNC Assistant

Um assistente dentro do SYNC, ligado aos dados e dispositivos do usuário. Ele não será uma página do ChatGPT ou do Claude embutida.

**Estado:** implementado na `feat/sync-1.0`, mas fora da interface por enquanto. Validação real pendente (S1 e S2). Funcionamento em [assistant.md](assistant.md).

**Primeira entrega proposta, somente leitura:**

- Chat nativo com histórico, streaming, Markdown e cancelamento.
- ChatGPT, pelo login oficial para outros aplicativos e com o plano da pessoa. A IA local de emergência foi retirada em 26/12/2026.
- Ferramentas tipadas de consulta: `list_devices`, `get_device_status`, `search_memory`, `get_recent_context`, `get_project_status` e `get_transfer_status`.
- Tela que mostra quais dados serão enviados, com consentimento por provedor.

**Segunda entrega:** `request_file` e `request_wake`, com confirmação explícita por ação.

Regras permanentes: sem terminal, sem acesso livre a arquivos, sem extração de tokens ou sessões. Conteúdo de arquivos e metadados é informação não confiável, nunca instrução. Uma assinatura de chat só é usada pelo caminho oficial que o provedor oferece a outros aplicativos.

**Pronto quando:** perguntas como "onde está o arquivo que baixei ontem?" são respondidas com a origem indicada, e nenhum dado sai do computador sem consentimento.

## 0.4.0 · SYNC Automation

Evolui o motor da 0.2.3, que tinha cinco gatilhos e quatro ações.

**Estado:** implementado na `feat/sync-1.0`, com validação real pendente (R1 a R4). Funcionamento em [automations.md](automations.md). A proposta pelo Assistant está pronta no backend e volta à tela junto com ele.

- Gatilhos por dispositivo, conexão, arquivo e aplicativo; condições e sequências.
- Execução independente por regra, cancelamento, modo de teste e prevenção de loops.
- Histórico, notificações e autorização individual de ações.
- Funcionamento no macOS.
- O Assistant propõe o fluxo; o usuário revisa e ativa.

**Pronto quando:** uma regra lenta ou com erro não afeta as outras, e nenhuma ação sensível roda sem autorização.

## 0.5.0 · SYNC Clipboard

**Estado:** implementado na `feat/sync-1.0`, com validação real pendente (C1 a C5). Funcionamento em [clipboard.md](clipboard.md).

- Texto, links e imagens entre dispositivos autorizados.
- Limites, expiração, pausa, revogação e prevenção de loops.
- Histórico opcional e proteção contra conteúdo sensível.

**Pronto quando:** copiar no MacBook e colar no Windows funciona, com o recurso desligado por padrão e sem compartilhar senhas automaticamente.

## 0.6.0 · SYNC Remote

Acesso remoto próprio, em fases. O RustDesk saiu do SYNC em 26/12/2026, por decisão do usuário. As cinco fases estão na `feat/sync-1.0` ([detalhes](remote.md)); falta a validação entre computadores reais, e o Windows segue experimental.

1. Captura autorizada e visualização na rede local.
2. Mouse, teclado e controle da sessão.
3. Compressão, codificação por hardware e adaptação à rede.
4. Áudio, vários monitores, internet e reconexão.
5. Acesso não assistido autorizado, revogação e registro.

Pesquisa prévia: APIs do Windows, ScreenCaptureKit, WebRTC, QUIC, travessia de NAT, relay auto-hospedável e licenças.

**Pronto quando:** toda sessão é autenticada, visível no computador controlado e pode ser encerrada nele.

## 0.7.0 · SYNC Storage

- Uso por disco e categoria, arquivos grandes, duplicados, downloads antigos, projetos esquecidos e histórico de crescimento.
- Recomendações separadas em candidatos à limpeza, itens para revisar e itens que não devem ser removidos.
- Prévia, confirmação, Lixeira e nova verificação antes de cada operação.
- Procura por HD e SSD, com o que é seguro apagar separado do que precisa de conferência. Publicada na 0.8.0.

**Estado:** implementado na `feat/sync-1.0`, com validação real pendente (L1 a L5). Funcionamento em [storage.md](storage.md).

**Pronto quando:** nenhum arquivo é removido sem evidência e confirmação. O Assistant explica resultados e não apaga arquivos.

## 0.8.0 · SYNC Workspace

- Projetos e contextos compartilhados, reabertura de sessões e integração com editores e Git.
- Sincronização seletiva de pastas, com conflitos e histórico.
- Diferenças de caminho entre Windows e macOS tratadas.

**Estado:** implementado na `feat/sync-1.0`, com validação real pendente (W1 a W6). Funcionamento em [workspace.md](workspace.md).

**Pronto quando:** um projeto iniciado no PC pode ser retomado no MacBook sem sobrescrever alterações e sem compartilhar credenciais.

## Expansão · SYNC Gaming

Acompanha as outras versões, sempre por meios oficiais.

- **Existe hoje:** Steam, Epic, Xbox, GOG, Ubisoft Connect, EA App e Battle.net no Windows; Steam e aplicativos de jogos no macOS; pastas e cadastro manual; capas, favoritos, coleções, computador de origem, horas e conquistas da Steam, tempo medido pelo SYNC e o percurso até o acesso remoto. Funcionamento em [games.md](games.md).
- **Falta:** conferir cada launcher num PC real (G1 a G5) e Steam Deck, que depende de uma versão para Linux.
- **Spotify:** avaliado e fora por enquanto, pelos limites de acesso da plataforma.

O SYNC não estima conquistas, horas ou disponibilidade que a plataforma não informar.

## 0.9.0 · SYNC Optimization

- Auditoria de segurança, testes de carga, integração e atualização.
- Consumo de memória, bateria e crescimento dos bancos dentro de metas definidas a partir das medições da 0.2.0.
- Acessibilidade, internacionalização e recuperação de falhas.
- Revisão de dependências e licenças.
- Avaliação de Linux e SteamOS.

- **Existe hoje, em `feat/sync-1.0`:** [modelo de ameaças](security.md), [metas de desempenho](performance.md) medidas num MacBook M1, recuperação de banco danificado, interface em [inglês](i18n.md), atualização com notas e reinício, e a [avaliação de Linux](linux.md), sem versão para ele.
- **Falta:** medir no Windows e numa instalação em uso, testar com leitores de tela e atualizar um aplicativo instalado (Q1 a Q5).

## 1.0.0 · SYNC System

- Instalação simples e configuração inicial guiada.
- Pacotes assinados e estratégia de notarização no macOS.
- Política de privacidade, modelo de segurança e licença open source.
- Documentação para usuários e desenvolvedores, guia de contribuição e modelos de issues e pull requests.
- Site, vídeo, capturas de tela e canal de feedback.

**Estado:** a configuração guiada, a documentação, as políticas, o site e a preparação da assinatura estão prontos na `feat/sync-1.0`. Faltam a licença, os certificados, a gravação do vídeo e a publicação, que dependem de decisão do autor.

**Pronto quando:** os critérios de estabilidade foram cumpridos em uso real prolongado, e não apenas quando a lista de funções estiver completa.

## Depois da 1.0 · Cópias entre os seus computadores

**Estado:** ideia escolhida pelo autor em 26/12/2026. Nada foi implementado.

Responde a uma pergunta: **"O que eu perco se este computador morrer hoje?"** O SYNC mostra o que existe em um computador só e, se a pessoa quiser, guarda uma cópia em outro computador dela.

1. **Ver o risco.** A pessoa escolhe as pastas importantes. O SYNC compara o conteúdo com os outros computadores e separa: com cópia conferida, com cópia antiga e só aqui. Nada é copiado nesta fase.
2. **Guardar.** A pessoa escolhe o que copiar, para onde e quanto espaço usar. A cópia vai cifrada, guarda versões anteriores e continua depois de uma queda.
3. **Recuperar.** Restaurar um arquivo, uma pasta ou tudo num computador novo, sempre ao lado do que já existe, sem substituir. O SYNC lembra de testar a recuperação de tempos em tempos.

Cuidados que precisam estar resolvidos antes do código:

- A chave não pode existir só no computador que morreu. A pessoa recebe um código de recuperação, mostrado uma vez e oculto por padrão. Sem ele e sem o computador original, a cópia não abre, e a tela precisa dizer isso antes.
- Apagar ou estragar um arquivo na origem não pode estragar a cópia. As versões anteriores ficam por um prazo escolhido.
- "Com cópia" só aparece depois que o destino confirmar o conteúdo, com a data da última conferência.
- Uma cópia na mesma casa não protege de roubo ou incêndio, e a tela avisa.
- Começa desligado, com permissão por computador nos dois lados, limite de espaço e revogação.
- Um serviço de nuvem pode já ter uma cópia. O SYNC não consegue confirmar isso e não afirma que o arquivo está perdido ou seguro.

**Pronto quando:** um computador de teste é apagado e os arquivos voltam em outro, iguais aos originais.

## Regras para todas as versões

- Dados locais, menor privilégio, consentimento individual e revogação.
- Nenhuma porta aberta para a internet automaticamente.
- Connect é a comunicação, Memory é o contexto, Assistant interpreta e Automation executa com autorização. Todos usam os mesmos contratos internos.
- Interface simples, com movimento refinado e acessível.
- Uma função só é considerada validada após teste no ambiente real correspondente.
- Commit, tag e publicação dependem de aprovação.
