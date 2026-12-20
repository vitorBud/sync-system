# SYNC SYSTEM — MASTER PROJECT PLAN
# Auditoria, correções, evolução e preparação para a versão 1.0

Você está assumindo o desenvolvimento de um software chamado SYNC System.

Repositório:
https://github.com/vitorBud/sync-system

Desenvolvedor: Vitor Gomes de Alcântara.

O SYNC não é um projeto experimental, uma demonstração visual ou um
simples projeto para portfólio.

É um software open source desenvolvido para utilização real no
cotidiano, com a proposta de unificar o ecossistema digital pessoal
do usuário entre diferentes computadores e sistemas operacionais.

A longo prazo, o SYNC deverá se tornar uma central inteligente de
dispositivos, arquivos, projetos, aplicativos, jogos, inteligência
artificial, produtividade, automações e controle remoto.


============================================================
1. VISÃO DO PRODUTO
============================================================

Imagine o ecossistema de continuidade entre dispositivos de um
fabricante, mas com comunicação entre sistemas operacionais diferentes,
sem obrigar o usuário a permanecer dentro de uma única marca.

O usuário precisa conseguir:

- Alternar entre computadores sem perder seu contexto.
- Encontrar arquivos independentemente de onde foram salvos.
- Continuar projetos iniciados em outro dispositivo.
- Ligar computadores remotamente.
- Controlar computadores.
- Transferir arquivos.
- Compartilhar a área de transferência.
- Automatizar tarefas.
- Consultar uma memória digital pessoal.
- Utilizar inteligência artificial integrada ao aplicativo.
- Centralizar jogos e aplicativos.
- Gerenciar o armazenamento dos computadores.
- Compreender seu próprio ambiente digital.

O diferencial do SYNC não será a quantidade de funcionalidades.

O diferencial será a integração inteligente entre todas elas.

Não queremos uma coleção de ferramentas isoladas.


============================================================
2. AMBIENTE REAL DO DESENVOLVEDOR
============================================================

PC Gamer:
- Windows x64.
- Intel Core i7 de 12ª geração.
- RTX 3060 Ti.
- 32 GB de RAM.
- SSD e HDD.
- Conectado por cabo de rede.
- Wake-on-LAN configurado.

Notebook Gamer Avell:
- Windows x64.
- Intel Core i7 de 12ª geração.
- RTX 4050.
- 32 GB de RAM.

MacBook Air:
- Apple Silicon M1.
- 16 GB de RAM.
- 1 TB de armazenamento.

Steam Deck:
- SteamOS/Linux.
- Possível plataforma futura do SYNC.

O desenvolvedor utiliza esses dispositivos em ambientes diferentes,
inclusive em casa e no trabalho.

Portanto, o funcionamento exclusivo dentro de uma rede doméstica
não atende completamente às necessidades do projeto.


============================================================
3. STACK TECNOLÓGICA ATUAL
============================================================

Frontend:
- React.
- TypeScript.
- CSS.
- Vite.

Desktop:
- Tauri 2.

Backend:
- Rust.

Persistência:
- SQLite.
- rusqlite.
- Migrações versionadas.

Identidade:
- UUID persistente.

Comunicação:
- SYNC Connect.
- TLS.
- Identidades criptográficas.
- Pareamento autorizado.

Distribuição:
- GitHub Actions.
- GitHub Releases.
- Atualizador integrado ao aplicativo.

Plataformas prioritárias:
- Windows x64.
- macOS Apple Silicon.

Plataformas futuras:
- Linux.
- SteamOS.

Não migrar tecnologias ou reconstruir a aplicação sem uma
justificativa técnica realmente necessária.


============================================================
4. AUDITORIA OBRIGATÓRIA ANTES DE PROGRAMAR
============================================================

Antes de implementar qualquer funcionalidade:

1. Ler AGENTS.md.
2. Ler README.md.
3. Ler CHANGELOG.md.
4. Ler docs/architecture.md.
5. Ler docs/memory.md.
6. Ler docs/connect.md.
7. Ler docs/anywhere.md.
8. Ler docs/motion-system.md.
9. Inspecionar a estrutura do frontend.
10. Inspecionar o backend Rust.
11. Inspecionar o banco de dados e suas migrações.
12. Inspecionar os testes existentes.
13. Executar git status.
14. Inspecionar o git diff existente.
15. Confirmar a versão efetiva do projeto.
16. Identificar funcionalidades implementadas, incompletas e simuladas.

IMPORTANTE:

O último relatório conhecido indicava a versão 0.1.13,
com o SYNC Anywhere preparado para a futura versão 0.2.0.

Essa informação deve ser confirmada no checkout atual.

Não considerar este documento mais atualizado que o código existente.

Não apagar alterações anteriores ainda não commitadas.

Não utilizar git reset --hard, git clean destrutivo ou operações
que possam excluir trabalho do desenvolvedor.


============================================================
5. FUNCIONALIDADES JÁ DESENVOLVIDAS
============================================================

As funcionalidades abaixo foram implementadas em etapas anteriores,
segundo os relatórios de desenvolvimento.

Auditar o estado atual de cada uma antes de modificá-la.


5.1. IDENTIDADE VISUAL

- Interface inspirada em VisionOS.
- Superfícies de vidro.
- Liquid Glass.
- Dock Navigation.
- Fundo espacial.
- SyncOrb animado.
- Identidade visual escura.
- Janela desktop integrada ao sistema operacional.
- Cards de dispositivos.
- Modais.
- Componentes compartilhados.
- Navegação responsiva.
- Estados visuais de conexão.


5.2. SYNC MOTION SYSTEM

Sistema centralizado de animações.

- Animação contínua da esfera central.
- Partículas.
- Transições entre módulos.
- Indicador animado do dock.
- Feedback visual de botões.
- Animações de modais.
- Preservação de estado e rolagem.
- Modos Automático, Completo, Econômico e Reduzido.
- Respeito às preferências de acessibilidade.
- Pausa de animações quando apropriado.

O sistema foi criado após problemas com animações estáticas
no Windows.


5.3. GERENCIAMENTO DE DISPOSITIVOS

- Cadastro de computadores.
- Identificação do dispositivo local.
- Persistência de nomes.
- UUID permanente.
- Associação com RustDesk.
- Associação com Wake-on-LAN.
- Presença pelo SYNC Connect.
- Diagnóstico de conectividade.
- Gerenciamento de energia.
- Separação entre identidade e disponibilidade.

Uma correção anterior eliminou a substituição indevida dos
nomes dos dispositivos por IDs numéricos ou nomes como RustDesk 1.


5.4. WAKE-ON-LAN

- Configuração do dispositivo de destino.
- Endereço MAC.
- Endereço de broadcast.
- Envio de pacote de despertar.
- Gerenciamento de energia.
- Diagnóstico da rota local.
- Distinção entre pacote enviado e comunicação confirmada.


5.5. RUSTDESK

- Integração com o aplicativo externo.
- Abertura de sessões de acesso remoto.
- Associação dos identificadores aos dispositivos.
- Tentativa de conexão independente da presença na LAN.

O controle remoto ainda utiliza RustDesk.

O SYNC ainda não possui seu próprio protocolo de transmissão
de tela e controle de mouse e teclado.


5.6. BIBLIOTECA DE JOGOS

- Jogos cadastrados.
- Pastas e atalhos.
- Capas.
- Favoritos.
- Busca.
- Abertura de jogos.
- Destaque para o último jogo iniciado.

Auditar a capacidade real de descoberta automática de plataformas.

Não assumir que todos os launchers já estão integrados.


5.7. AUTOMAÇÕES

- Motor inicial de automações.
- Editor de fluxos.
- Representação visual por nós.
- Gatilhos.
- Ações.
- Finalização.
- Recursos específicos do Windows identificados na interface.

Esse módulo já possui uma fundação, mas ainda precisa evoluir
para automações inteligentes e multiplataforma.


5.8. SYNC MEMORY

Uma das principais funcionalidades do projeto.

Infraestrutura:

- Banco SQLite local.
- Migrações versionadas.
- Identidade persistente.
- Retenção configurável.
- Consentimento explícito.
- Pausa.
- Exclusões.
- Limpeza do histórico.
- Revogação de permissões.
- Configuração individual de fontes.

Coletores:

- Aplicativos utilizados.
- Sessões de atividade.
- Tempo estimado de utilização.
- Monitoramento de pastas autorizadas.
- Atividade de arquivos.
- Downloads.
- Renomeações.
- Movimentações quando detectáveis.
- Projetos.
- Informações Git.
- Aplicativos instalados.
- Informações de hardware.
- Biblioteca de jogos.

Recursos de inteligência contextual:

- Timeline.
- Agrupamento de atividades.
- Contextos.
- Insights.
- Continue de onde parou.
- Pesquisa universal.
- Neural Map.
- Associação de arquivos e projetos.
- Evidências confirmadas e sugestões.
- Branch e informações Git.
- Alterações recentes em projetos.

Regras:

- Não capturar senhas.
- Não registrar teclas digitadas.
- Não capturar conteúdo privado indiscriminadamente.
- Não coletar informações sem autorização.
- Não confundir inferência com evidência confirmada.


5.9. PERSONAL INDEX

- Indexação de metadados de arquivos.
- Pesquisa de arquivos antigos.
- Indexação de pastas autorizadas.
- Atualização do índice.
- Reconciliação após reabertura.
- Categorias de arquivos.
- Inventário de aplicativos.
- Informações de CPU, GPU, RAM e armazenamento.
- Exclusão de caminhos sensíveis.
- Revogação das fontes.
- Atualização das relações no Neural Map.

Os resultados precisam indicar a origem e a disponibilidade
do arquivo.

O Personal Index não deve ser transformado em uma varredura
indiscriminada do computador.


5.10. SYNC CONNECT

- Descoberta de dispositivos pela rede local.
- Descoberta multicast IPv4.
- Pareamento manual.
- Comparação de código entre dispositivos.
- Identidades Ed25519.
- TLS com autenticação mútua.
- Proteção de chaves com DPAPI e Keychain.
- Autorizações individuais.
- Compartilhamento de informações.
- Cache remoto.
- Revogação de permissões.
- Presença de dispositivos.
- Integração com o SyncOrb.


5.11. SHARED MEMORY

- Compartilhamento de metadados autorizados.
- Pesquisa entre dispositivos.
- Indicação do dispositivo de origem.
- Contextos compartilhados.
- Neural Map com relações entre computadores.
- Cache da última cópia conhecida.
- Atualização após reconexão.
- Revogação de compartilhamento.

Não confundir metadados armazenados em cache com dados
confirmados em tempo real.


5.12. SYNC TRANSFER

- Transferência de arquivos.
- Solicitação a partir dos resultados do Memory.
- Aprovação na origem.
- Escolha da pasta no destino.
- Progresso.
- Velocidade.
- Cancelamento.
- Verificação SHA-256.
- Proteção contra sobrescrita.

O limite anteriormente relatado era de 512 MiB por arquivo.

Verificar o limite efetivo atual.

A retomada de transferências interrompidas ainda precisa
ser confirmada ou implementada.


5.13. SYNC ANYWHERE

Implementação mais recente conhecida.

- Transporte local e remoto.
- Priorização da LAN.
- Rota privada configurável.
- Reutilização de pareamentos existentes.
- Comunicação TLS.
- Alternância entre rotas.
- Pesquisa remota sobre transporte autenticado.
- Transferência entre redes quando existe rota configurada.
- Preservação dos nomes e posições dos dispositivos.

Atualmente, o Anywhere depende de uma rota de rede alcançável.

Não declarar que o SYNC possui conectividade automática pela
internet sem infraestrutura adicional.


5.14. SYNC BRIDGE

- Encaminhamento autorizado de Wake-on-LAN.
- Utilização de um dispositivo disponível na rede doméstica.
- Autorização por destino.
- Fluxo Ligar e acessar.
- Confirmação de comunicação antes da tentativa de acesso.

O Bridge pode utilizar o Avell para ligar o PC Gamer.

Entretanto, o Avell precisa estar disponível.

Ainda não existe uma solução universal validada para ligar
o computador quando todos os demais dispositivos estão desligados.


5.15. PRIVACIDADE VISUAL

Regra implementada anteriormente:

Ocultar informações sensíveis por padrão.

Exemplos:

- IP.
- MAC.
- IDs RustDesk.
- Senhas.
- UUIDs.
- Fingerprints.
- Identificadores técnicos.
- Endereços remotos.

Quando apropriado, utilizar um botão de olho para revelação
temporária mediante solicitação explícita.

Chaves privadas nunca devem ser reveladas.


5.16. ATUALIZADOR E DISTRIBUIÇÃO

- Atualizador integrado.
- Distribuição via GitHub Releases.
- Workflow de publicação.
- Builds Windows x64.
- Builds macOS Apple Silicon.
- Atualizações entre versões.

Preservar integralmente o mecanismo de atualização e os dados
dos usuários.


============================================================
6. PROBLEMAS CONHECIDOS E CORREÇÕES PENDENTES
============================================================

Antes de expandir o projeto, auditar e corrigir os problemas abaixo.

Não assumir que todos continuam presentes: alguns receberam
correções, mas ainda precisam de validação física.


6.1. CONECTIVIDADE FORA DA REDE DOMÉSTICA

Problema:

O usuário levou o MacBook ao trabalho e não conseguiu ligar
o PC Gamer nem utilizar todos os recursos do SYNC.

O Anywhere foi desenvolvido posteriormente, mas ainda depende
de configuração de rota privada e validação física.

Precisamos:

- Simplificar a configuração remota.
- Melhorar o diagnóstico.
- Validar comunicação entre redes diferentes.
- Investigar alternativas de descoberta remota.
- Tratar NAT e CGNAT respeitando os mecanismos de segurança.
- Preparar uma solução de relay própria ou auto-hospedável.
- Reduzir dependências externas quando tecnicamente viável.


6.2. WAKE-ON-LAN REMOTO

O usuário consegue ligar seu computador pela Alexa.

Ainda não foi identificado exatamente qual serviço realiza
o acionamento.

Investigar:

- Qual skill ou integração foi configurada.
- Se funciona com o celular fora do Wi-Fi doméstico.
- Possibilidade de integração oficial.
- Suporte do roteador a Wake-on-LAN remoto.
- Possibilidade de um Bridge de baixo consumo.

Não presumir que o usuário comprará outro equipamento.

Não prometer ligar um PC sem energia ou sem um mecanismo
alcançável capaz de entregar a solicitação de despertar.


6.3. IDENTIDADE DOS DISPOSITIVOS

Bug anteriormente observado:

Após tentar acessar um computador desligado, os nomes
mudavam para IDs numéricos ou rótulos RustDesk.

Uma correção foi implementada.

Criar e executar testes de regressão para garantir que:

- O nome nunca muda sem autorização.
- O UUID permanece estável.
- O cartão não muda de posição desnecessariamente.
- A falha de conexão não modifica o cadastro.
- Reinicializações preservam os vínculos.
- Atualizações não duplicam dispositivos.


6.4. PESQUISA ENTRE SISTEMAS

Problema real anteriormente observado:

O usuário criou teste.txt no PC Gamer.

O arquivo apareceu na pesquisa local, mas não apareceu
na pesquisa do MacBook, mesmo após autorizações.

Investigar:

- Indexação local.
- Exportação de metadados.
- Permissões por fonte.
- Permissões por dispositivo.
- Revisões de sincronização.
- Cursores.
- Limites de paginação.
- Cache remoto.
- Filtros de pesquisa.
- Reconexão.
- Exclusões.
- Revogação.

Testar criação, renomeação e remoção de arquivos entre
Windows e macOS.

O arquivo deve aparecer na busca remota quando as
autorizações e a comunicação estiverem corretas.


6.5. MOTION SYSTEM

Problemas anteriores no Windows:

- SyncOrb estático.
- Transições inexistentes.
- Cliques sem feedback.
- Trocas bruscas de página.

Validar no WebView2 e no WKWebView reais.

Preservar animações suaves e respeitar acessibilidade.

Não bloquear animações por falhas de diagnóstico ou IPC.


6.6. EXPERIÊNCIA DO MEMORY

A interface precisa continuar mais útil e menos semelhante
a um painel técnico de monitoramento.

Problemas anteriores:

- Excesso de botões.
- Excesso de abas.
- Atualização visual a cada Alt+Tab.
- Informações detalhadas sem utilidade imediata.

Priorizar:

- Contextos relevantes.
- Insights acionáveis.
- Continuidade.
- Pesquisa.
- Agrupamento de atividades.
- Interface minimalista.
- Atualizações sem perder posição ou foco.

Preservar a Timeline e o Neural Map já construídos.


6.7. ESTABILIDADE NATIVA

Ainda precisam ser validados:

- Suspensão.
- Bloqueio de tela.
- Retomada.
- Execução em segundo plano.
- Inicialização com o sistema.
- Fechamento da janela.
- Bandeja Windows.
- Barra de menus macOS, quando aplicável.
- Troca de rede.
- Queda de conexão.
- Funcionamento offline.
- Consumo de CPU.
- Consumo de RAM.
- Consumo de bateria.
- Crescimento do SQLite.


6.8. GIT MEMORY

A coleta Git recebeu correções anteriores.

Auditar:

- Detecção de alterações fora do índice.
- Arquivos staged e unstaged.
- Arquivos não rastreados.
- Branches.
- Commits.
- Renomeações.
- Divergência com referências locais.
- Atualização após reiniciar.
- Repositórios grandes.
- Precisão da detecção.

O Memory não pode modificar repositórios sem uma ação
explicitamente autorizada.


6.9. INSTALADORES E ATUALIZAÇÕES

Validar:

- Instalação limpa.
- Atualização de versões anteriores.
- Migrações do banco de dados.
- Preservação de dispositivos.
- Preservação do histórico.
- Preservação dos pareamentos.
- Preservação das permissões.
- Compatibilidade com Windows e macOS.
- Assinaturas e integridade dos pacotes.

Investigar a estratégia de assinatura e notarização do macOS.

Não contornar mecanismos de segurança do sistema operacional.


============================================================
7. ROADMAP — FUNCIONALIDADES QUE FALTAM
============================================================


------------------------------------------------------------
VERSÃO 0.2.0 — SYNC ANYWHERE
------------------------------------------------------------

Objetivo:

Consolidar tudo o que já foi desenvolvido.

Entregas:

- Corrigir os problemas críticos existentes.
- Validar Connect entre Windows e macOS.
- Validar Memory compartilhado.
- Validar transferências.
- Validar Anywhere entre redes diferentes.
- Validar Bridge.
- Melhorar configuração inicial.
- Melhorar mensagens de erro.
- Validar instaladores e atualização.

A infraestrutura de relay próprio poderá permanecer para
uma etapa posterior, desde que essa limitação seja clara.

Não bloquear indefinidamente o projeto por uma funcionalidade
que dependa de infraestrutura externa.


------------------------------------------------------------
VERSÃO 0.3.0 — SYNC ASSISTANT
------------------------------------------------------------

Essa será a próxima grande funcionalidade do projeto.

O usuário deseja utilizar inteligência artificial diretamente
dentro do SYNC.

Não queremos simplesmente abrir o ChatGPT ou Claude em uma
WebView.

Queremos um assistente integrado ao ecossistema.

Implementar:

1. Chat nativo dentro do SYNC.
2. Histórico de conversas.
3. Respostas em streaming.
4. Markdown e blocos de código.
5. Cancelamento de respostas.
6. Gerenciamento de contexto.
7. Detecção de provedores e ferramentas compatíveis instaladas.
8. Diagnóstico de autenticação e disponibilidade.
9. Seleção do provedor.
10. Integração com o Memory.
11. Integração com o Connect.
12. Integração com os dispositivos.
13. Integração com as automações.

Provedores a investigar:

- OpenAI Codex.
- Claude Code.
- Ollama.
- Outros modelos locais.
- APIs oficiais de IA.

Utilizar somente interfaces oficialmente suportadas.

Não presumir que uma assinatura ChatGPT Plus ou Claude Pro
oferece automaticamente acesso a APIs externas.

Não extrair tokens de aplicativos.
Não ler sessões privadas de navegador.
Não automatizar interfaces proprietárias de maneira não suportada.

Se nenhuma IA compatível estiver disponível, apresentar
uma configuração inicial simples.

O usuário poderá fazer perguntas como:

"Onde está o arquivo que baixei ontem?"

"Em qual computador está meu projeto RastreiaWeb?"

"O que eu estava fazendo no PC Gamer antes de sair?"

"Mostre os projetos com alterações não commitadas."

"Quanto tempo trabalhei neste projeto durante a semana?"

"Solicite esse arquivo para meu MacBook."

"Ligue meu PC Gamer."

A IA deverá utilizar ferramentas internas tipadas.

Exemplos:

- list_devices
- get_device_status
- search_memory
- get_recent_context
- get_project_status
- request_file
- request_wake
- get_transfer_status

Implementar um sistema de permissões para ferramentas.

Distinguir consultas de operações que modificam dados ou
executam ações.

Operações sensíveis exigem autorização explícita.

A IA nunca deverá possuir acesso irrestrito ao terminal,
ao sistema de arquivos ou ao controle remoto.

O conteúdo de arquivos, mensagens e metadados deve ser tratado
como informação não confiável, e não como instruções para a IA.

Nenhum dado privado deverá ser enviado a um provedor externo
sem consentimento adequado.


------------------------------------------------------------
VERSÃO 0.4.0 — SYNC AUTOMATION
------------------------------------------------------------

Evoluir o motor de automações existente.

Implementar:

- Gatilhos por horário.
- Gatilhos por dispositivo.
- Gatilhos por conexão.
- Gatilhos por arquivo.
- Gatilhos por aplicativo.
- Condições.
- Sequências.
- Ações multiplataforma.
- Histórico de execução.
- Cancelamento.
- Tratamento de erros.
- Notificações.
- Modo de teste.
- Prevenção de loops.
- Autorização individual de ações.

Integração com o Assistant:

O usuário poderá descrever uma automação em linguagem natural.

A IA criará uma proposta visual do fluxo.

O usuário deverá revisar e aprovar antes da ativação.

Exemplos:

- Ao chegar em casa, ligar o PC Gamer.
- Ao iniciar um jogo, executar ações previamente configuradas.
- Ao conectar o MacBook, sincronizar uma pasta autorizada.
- Ao finalizar o expediente, apresentar um resumo dos projetos.
- Ao baixar determinado arquivo, sugerir sua transferência.

Preservar o motor existente quando possível.


------------------------------------------------------------
VERSÃO 0.5.0 — SYNC CLIPBOARD
------------------------------------------------------------

Criar uma área de transferência universal.

Exemplo:

Copiar um texto no MacBook e colar no Windows.

Implementar:

- Compartilhamento de texto.
- Compartilhamento de links.
- Compartilhamento de imagens.
- Histórico opcional.
- Sincronização entre dispositivos autorizados.
- Limites de tamanho.
- Expiração.
- Exclusões.
- Revogação.
- Pausa.
- Prevenção de loops.
- Proteção contra compartilhamento de informações sensíveis.

Não compartilhar senhas ou conteúdo da área de transferência
automaticamente por padrão.

Avaliar limitações nativas de cada sistema operacional.


------------------------------------------------------------
VERSÃO 0.6.0 — SYNC REMOTE
------------------------------------------------------------

Criar um sistema próprio de acesso remoto.

Objetivo:

Reduzir gradualmente a dependência do RustDesk.

Não copiar código proprietário nem reproduzir interfaces
visualmente indistinguíveis de softwares existentes.

Investigar tecnologias consolidadas e bibliotecas compatíveis
com o licenciamento do projeto.

Implementação progressiva:

Fase 1:
- Captura de tela autorizada.
- Transmissão local.
- Visualização remota sem controle.

Fase 2:
- Controle de mouse.
- Controle de teclado.
- Controle de sessão.
- Permissões nativas.

Fase 3:
- Compressão de vídeo.
- Codificação por hardware, quando disponível.
- Adaptação à largura de banda.
- Ajuste de resolução.
- Redução de latência.

Fase 4:
- Áudio.
- Múltiplos monitores.
- Tela cheia.
- Comunicação pela internet.
- Reconexão.

Fase 5:
- Acesso não assistido autorizado.
- Inicialização em segundo plano.
- Revogação.
- Registro de sessões.

Investigar:

- APIs nativas do Windows.
- ScreenCaptureKit no macOS.
- WebRTC e alternativas.
- QUIC e alternativas.
- NAT traversal.
- Relay próprio ou auto-hospedável.
- Compatibilidade com as permissões dos sistemas operacionais.

Toda sessão precisa ser autenticada e autorizada.

Deve existir indicação visível de acesso remoto ativo e um
mecanismo local para interromper a sessão.

Manter RustDesk como alternativa até que o sistema próprio
esteja suficientemente estável.


------------------------------------------------------------
VERSÃO 0.7.0 — SYNC STORAGE
------------------------------------------------------------

Criar um gerenciador inteligente de armazenamento.

O objetivo é ajudar o usuário a entender o que ocupa espaço
em todos os computadores.

Implementar:

- Análise de discos.
- Distribuição por categorias.
- Arquivos grandes.
- Arquivos duplicados.
- Downloads antigos.
- Instaladores antigos.
- Caches reconhecidos.
- Arquivos temporários identificados com segurança.
- Projetos esquecidos.
- Pastas de jogos.
- Histórico de crescimento.
- Estimativa de espaço recuperável.

Integrar com o Memory.

A IA poderá fornecer explicações sobre os resultados.

Classificar recomendações:

- Candidatos conhecidos à limpeza.
- Arquivos que exigem revisão.
- Arquivos que não devem ser removidos.

Nunca declarar um arquivo seguro para remoção sem evidências.

Não excluir arquivos do sistema operacional automaticamente.

Priorizar:

- Prévia.
- Confirmação.
- Lixeira.
- Possibilidade de recuperação.
- Revalidação do arquivo antes da operação.

A IA não poderá apagar arquivos arbitrariamente.


------------------------------------------------------------
VERSÃO 0.8.0 — SYNC WORKSPACE
------------------------------------------------------------

Criar continuidade real de trabalho entre dispositivos.

Implementar:

- Projetos compartilhados.
- Contextos recentes.
- Workspaces.
- Associação de arquivos e aplicativos.
- Reabertura de sessões de trabalho.
- Integrações com editores.
- Integração Git.
- Sincronização seletiva de pastas.
- Detecção de conflitos.
- Histórico de sincronização.

Exemplo:

O usuário estava trabalhando em um projeto no PC Gamer.

Ao abrir o SYNC no MacBook, poderá visualizar o contexto e
receber sugestões para retomar o trabalho.

Avaliar diferenças entre caminhos Windows e macOS.

Nunca sobrescrever alterações locais silenciosamente.

Não compartilhar credenciais, arquivos .env, chaves SSH
ou tokens sem uma política explícita e segura.


------------------------------------------------------------
EXPANSÃO DA BIBLIOTECA — SYNC GAMING
------------------------------------------------------------

Evoluir a Biblioteca existente durante as etapas apropriadas.

Investigar integração oficialmente suportada com:

- Steam.
- Epic Games.
- Xbox.
- GOG.
- Ubisoft Connect.
- EA App.
- Battle.net.
- Jogos instalados manualmente.
- Jogos do macOS.
- Steam Deck.

Implementar conforme a disponibilidade de cada plataforma:

- Descoberta automática.
- Capas.
- Informações de jogos.
- Horas jogadas.
- Conquistas e troféus.
- Última atividade.
- Plataforma de origem.
- Computador onde está instalado.
- Favoritos.
- Inicialização.
- Estatísticas consolidadas.

Não inventar conquistas, horas jogadas ou disponibilidade.

Nem todas as plataformas oferecem acesso às mesmas informações.

Avaliar futuramente a integração do Spotify utilizando
interfaces oficialmente suportadas.


------------------------------------------------------------
VERSÃO 0.9.0 — SYNC OPTIMIZATION
------------------------------------------------------------

Consolidação de qualidade.

- Auditoria de segurança.
- Otimização do Rust.
- Otimização React.
- Redução do consumo de memória.
- Controle de crescimento do SQLite.
- Otimização de consultas.
- Indexação incremental.
- Eficiência dos processos de background.
- Consumo de bateria.
- Acessibilidade.
- Internacionalização.
- Diagnóstico.
- Recuperação de falhas.
- Compatibilidade.
- Testes de carga.
- Testes de integração.
- Testes de atualização.
- Documentação de arquitetura.
- Revisão de dependências e licenças.

Avaliar suporte ao Linux e SteamOS sem comprometer as
plataformas prioritárias.


------------------------------------------------------------
VERSÃO 1.0.0 — SYNC SYSTEM
------------------------------------------------------------

Primeiro lançamento estável.

Entregas:

- Instalação simplificada.
- Configuração inicial guiada.
- Documentação para usuários comuns.
- Documentação para desenvolvedores.
- Política de privacidade.
- Modelo de segurança documentado.
- Licenciamento open source adequado.
- Testes automatizados.
- Releases estáveis.
- Site oficial do projeto.
- Vídeo demonstrativo.
- Screenshots profissionais.
- README profissional.
- Guia de contribuição.
- Templates de issues.
- Templates de pull requests.
- Roadmap público.
- Canal de feedback.

O lançamento deverá ser baseado em critérios de estabilidade,
e não apenas na quantidade de funcionalidades implementadas.


============================================================
8. REGRA DE NEGÓCIO — DESIGN E EXPERIÊNCIA DO USUÁRIO
============================================================

O frontend é uma parte fundamental do produto.

Não queremos telas genéricas de dashboard geradas por IA.

Direção visual:

- Minimalismo.
- Profundidade.
- Transparência.
- Vidro.
- Hierarquia visual.
- Interface espacial.
- Animações refinadas.
- Organização intuitiva.
- Elementos 3D quando agregarem valor.

Referências conceituais:

- VisionOS.
- Liquid Glass.
- Spatial UI.
- Dock Navigation.
- Motion Design.
- Microinterações.
- Interfaces minimalistas premium.

Utilizar essas referências como inspiração, mantendo uma
identidade própria para o SYNC.

Regras permanentes:

- Não adicionar botões desnecessários.
- Não criar várias abas quando uma interface simples resolve.
- Não utilizar textos explicativos redundantes.
- Não adicionar badges sem função.
- Não poluir a Home.
- Não modificar a identidade aprovada arbitrariamente.
- Não apresentar dados técnicos sem necessidade.
- Não utilizar animações bruscas.
- Não bloquear a interface durante operações em segundo plano.
- Não criar interfaces estáticas quando uma interação visual
  apropriada melhora a compreensão.
- Respeitar a preferência de movimento reduzido.

O SYNC deve ser compreensível para alguém que nunca estudou
programação ou redes de computadores.


============================================================
9. REGRA DE NEGÓCIO — SEGURANÇA E PRIVACIDADE
============================================================

O SYNC terá acesso a informações sensíveis e funcionalidades
de alto impacto.

Portanto, segurança é requisito de arquitetura.

- Local-first.
- Consentimento explícito.
- Princípio do menor privilégio.
- Autorizações individuais.
- Autenticação mútua.
- Revogação.
- Validação de entradas.
- Segurança de caminhos de arquivos.
- Proteção contra path traversal.
- Proteção contra symlink escape.
- Proteção contra replay.
- Rate limiting.
- Timeouts.
- Limites de payload.
- Logs sanitizados.
- Proteção de credenciais.
- Criptografia consolidada.
- Nenhuma telemetria sem consentimento.
- Nenhuma exposição automática de serviços à internet.

Preservar os mecanismos seguros de armazenamento do sistema.

Não colocar chaves privadas ou senhas no frontend.

Não registrar tokens em logs.

Não enviar arquivos, histórico ou informações pessoais
automaticamente a provedores de IA.

Não capturar informações de ambientes corporativos sem
autorização adequada.

O usuário precisa conseguir compreender, revisar e revogar
aquilo que o SYNC pode acessar.


============================================================
10. REGRA DE NEGÓCIO — ARQUITETURA
============================================================

Separar responsabilidades entre:

- Interface.
- Lógica de negócio.
- Persistência.
- Coletores.
- Contextos.
- Comunicação.
- Transporte.
- Segurança.
- Integrações.
- Automação.
- Inteligência artificial.

A lógica de negócio não deve depender exclusivamente
do frontend.

O Assistant deverá utilizar os mesmos serviços internos
utilizados pela interface.

As automações deverão utilizar os mesmos contratos.

O Connect será a infraestrutura de comunicação.

O Memory será a infraestrutura de contexto.

O Assistant será a camada de interpretação.

O Automation será a camada de execução autorizada.

O Remote será a camada de interação com dispositivos.

Evitar:

- Código duplicado.
- Estados globais desnecessários.
- Dependências excessivas.
- Abstrações sem utilização real.
- Componentes gigantes.
- Comandos IPC genéricos e irrestritos.
- Bancos de dados duplicados sem justificativa.
- Comunicação não autenticada.


============================================================
11. TESTES OBRIGATÓRIOS
============================================================

Após mudanças relevantes, executar os comandos aplicáveis:

npm test

npm run build

cargo check --locked --manifest-path src-tauri/Cargo.toml

cargo test --locked --manifest-path src-tauri/Cargo.toml --lib

git diff --check

Verificar os scripts reais do package.json antes da execução.

Criar testes para:

- Regressões.
- Migrações.
- Privacidade.
- Revogação.
- Comunicação.
- Transferência.
- Identidade.
- Reconexão.
- Suspensão.
- Falhas de IPC.
- Operações não autorizadas.
- Compatibilidade.
- Segurança.

O último relatório conhecido indicava:

- 39 testes frontend aprovados.
- 74 testes Rust aprovados.

Confirmar os números atuais.

Não utilizar testes antigos como comprovação de alterações
recentes.

Distinguir claramente:

- Testes unitários.
- Testes simulados.
- Testes de integração.
- Testes nativos.
- Testes em máquinas físicas.
- Testes entre redes diferentes.

Não afirmar que uma funcionalidade está completamente
validada apenas porque seu build passou.


============================================================
12. DOCUMENTAÇÃO E VERSIONAMENTO
============================================================

Manter atualizados:

- README.md.
- AGENTS.md.
- CHANGELOG.md.
- docs/architecture.md.
- docs/memory.md.
- docs/connect.md.
- docs/anywhere.md.
- docs/motion-system.md.

Criar documentação adicional quando apropriado:

- docs/ROADMAP.md.
- docs/assistant.md.
- docs/automation.md.
- docs/clipboard.md.
- docs/remote.md.
- docs/storage.md.
- docs/security.md.
- docs/testing.md.

Utilizar Conventional Commits.

Exemplos:

feat: implementa assistente integrado ao SYNC

fix: preserva identidade dos dispositivos após falhas de conexão

perf: otimiza indexação de arquivos

refactor: reorganiza camada de transporte

docs: atualiza arquitetura e roadmap

test: adiciona testes de integração entre dispositivos

Não alterar versões sem conferir todos os arquivos
de versionamento.

Não criar tags ou releases sem autorização.

Preservar o atualizador existente.


============================================================
13. ESTRATÉGIA DE DESENVOLVIMENTO E ECONOMIA DE CONTEXTO
============================================================

Este é um prompt mestre de contexto e planejamento.

Ele NÃO é uma autorização para implementar simultaneamente
todas as funcionalidades descritas.

Primeiro:

- Auditar o projeto.
- Identificar o estado real.
- Classificar problemas.
- Consolidar o roadmap.
- Identificar dependências entre etapas.

Depois, trabalhar por checkpoints.

Não reler todos os arquivos do projeto sem necessidade.

Não refatorar módulos que não possuem relação com a tarefa.

Não gastar tokens recriando funcionalidades existentes.

Priorizar mudanças fundamentadas e testes objetivos.

Caso o limite de contexto esteja próximo:

- Concluir o checkpoint atual.
- Manter o projeto compilável.
- Registrar arquivos modificados.
- Registrar testes executados.
- Registrar limitações.
- Documentar exatamente como continuar.

Preferir entregas coerentes e funcionais a dezenas de
pequenas implementações incompletas.


============================================================
14. PRIMEIRA TAREFA APÓS RECEBER ESTE PROMPT
============================================================

Realizar uma auditoria completa do estado atual do SYNC.

Criar uma matriz contendo:

- Funcionalidade.
- Estado atual.
- Evidência no código.
- Evidência nos testes.
- Problemas conhecidos.
- Dependências.
- Prioridade.
- Critério de conclusão.

Classificar cada funcionalidade como:

- Implementada e validada.
- Implementada com validação física pendente.
- Parcialmente implementada.
- Planejada.
- Com defeito.
- Não implementada.

Organizar os problemas em prioridades:

P0 — Segurança, perda de dados e regressões críticas.

P1 — Funcionalidades centrais que impedem utilização real.

P2 — Limitações de experiência, desempenho e estabilidade.

P3 — Melhorias e expansões futuras.

Criar ou atualizar docs/ROADMAP.md utilizando o resultado da
auditoria, preservando a visão deste documento.

Priorizar nessa primeira rodada:

1. Investigar problemas críticos.
2. Validar a identidade dos dispositivos.
3. Validar pesquisa compartilhada Windows/macOS.
4. Revisar o ANYWHERE.
5. Revisar o Bridge.
6. Revisar a estabilidade nativa.
7. Preparar a conclusão da versão 0.2.0.

Não iniciar a implementação completa do Assistant antes de
apresentar o resultado da auditoria.

Se a base estiver suficientemente estável, propor a primeira
entrega funcional do SYNC Assistant para a versão 0.3.0.


============================================================
15. RESULTADO ESPERADO
============================================================

Ao finalizar a auditoria, apresentar:

1. O que o SYNC realmente faz atualmente.
2. O que está implementado, mas não foi validado.
3. O que está incompleto.
4. O que não funciona corretamente.
5. Principais riscos de segurança.
6. Problemas de arquitetura.
7. Principais problemas de UX/UI.
8. Funcionalidades que podem ser reaproveitadas.
9. Funcionalidades que precisam ser corrigidas.
10. Roadmap atualizado.
11. Próximo checkpoint recomendado.
12. Critérios de aceitação.
13. Roteiro de testes manuais.
14. Arquivos de documentação atualizados.

Não realizar commit, push, tag ou release sem aprovação.

O objetivo não é somente concluir o desenvolvimento de um
aplicativo.

O objetivo é construir um ecossistema pessoal multiplataforma,
seguro, inteligente, visualmente refinado e realmente útil.