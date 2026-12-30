# Changelog

## 0.8.4 · Timeline da Memória na largura toda · 30/12/2026

### Memória

- **Timeline espremida:** em janelas largas, a linha do tempo e a lista ocupavam só uma parte da esquerda, com cartões cortados. Agora usam a largura toda. O defeito vinha desde a 0.7.0.
- **Rodinha do mouse:** sobre a linha do tempo, a rodinha não fazia nada e prendia a página. Agora ela desce a página até o fim e depois anda para os registros seguintes. Para cima, volta.

## 0.8.3 · Envios que esperam e o motivo do código vencido · 28/12/2026

### Dispositivos

- **Envio para um computador que ainda não respondeu:** uma automação que envia arquivo e o botão "Enviar de novo" agora guardam o envio na fila, por até sete dias, até o outro computador responder. Antes, isso só funcionava com quem já tinha respondido desde que o SYNC abriu.
- **Código de pareamento vencido:** o motivo aparece assim que o prazo acaba. Antes, o pedido podia sumir por um instante sem explicação.
- As telas não mudaram.

## 0.8.2 · Mouse e teclado na tela de login do Windows · 27/12/2026

### Acesso remoto

- **Tela de login logo depois de ligar o computador:** se o mouse e o teclado falham ao abrir, o serviço do Windows agora tenta de novo. Antes, a tela aparecia e nada respondia até o fim da sessão.
- Ligar Controlar ou Ouvir depois de ligar "Tela de login e avisos do Windows" agora pede para atualizar o serviço. Sem isso, a tela de login aparecia só para ver.
- Quando o outro computador permite só ver, o SYNC explica o que fazer nele.
- O ponteiro aparece mesmo quando ninguém mexeu no mouse do computador que está sendo visto.
- **Depois de atualizar, no Windows:** em Dispositivos, escolha o computador e use "Atualizar o serviço". O serviço não muda junto com o aplicativo, porque isso exige um administrador.

## 0.8.1 · Acesso remoto com senha e tela de login do Windows · 26/12/2026

### Acesso remoto

- **Entrar com senha:** use um computador seu de longe sem ninguém lá para aceitar. Crie a senha no computador que será visto, em Dispositivos, e digite-a no outro ao pedir a tela. Vale só para aquele computador já pareado.
- A senha substitui a opção "Entrar sem ninguém aceitar", que não pedia nenhuma. Quem usava essa opção precisa ligar de novo e criar uma senha.
- Depois de 5 senhas erradas, o computador para de testar senhas por 15 minutos, e por 1 hora a cada novo erro. Ele mostra quantos erros houve.
- Trocar ou desligar a senha encerra na hora a sessão que entrou com ela.
- **Tela de login e avisos do Windows:** com esta opção, quem entra com senha também vê a tela de bloqueio, a de login depois de ligar o computador e os avisos de Sim ou Não do Windows, e pode responder a eles. Fica em Dispositivos, abaixo de Entrar com senha. Começa desligada e pede a permissão de administrador uma vez.
- Para desbloquear, ainda é preciso a senha ou o PIN do Windows. O SYNC não os guarda.
- Sem essa opção, e no Mac, a tela bloqueada continua fechada: ninguém entra, nem com a senha.
- Os dois computadores precisam desta versão. É a primeira vez que ela é usada em computadores reais.

### Atualização

- A atualização é baixada pelo endereço público do GitHub, sem o limite de pedidos que impedia a instalação da 0.8.0 em algumas redes.

## 0.8.0 · Workspace, jogos e espaço em disco · 26/12/2026

### Workspace

- Escolha a pasta de um projeto e com quem dividir. O outro computador mostra em "Continuar aqui" onde você parou, a branch, as alterações pendentes, a sua anotação e o que falta para continuar. A Visão Geral mostra o projeto mais recente.
- "Reabrir sessão" abre a pasta, no VS Code se você quiser, e os aplicativos e páginas escolhidos neste computador. Nenhum computador abre algo no outro.
- Sincronização de pastas em um ou dois sentidos, desligada no começo, com prévia da primeira cópia, pausa, escolha de subpastas, limite de tamanho e histórico.
- Se um arquivo muda nos dois lados, as duas versões ficam guardadas e você escolhe. O que sai ou é trocado fica 30 dias numa área recuperável, dentro da pasta do projeto. Muitas exclusões de uma vez param tudo e pedem confirmação.
- Chaves, senhas, `.env`, a pasta `.git` e ajustes do editor nunca são enviados, e a tela mostra o que ficou de fora. Um arquivo que parece ter uma credencial só sai se você liberar, e dá para bloquear de novo.
- O Git compara branches e commits entre computadores e avisa sobre trabalho não enviado. Buscar e enviar pedem confirmação, com a branch e o servidor à vista.

### Armazenamento

- **Liberar espaço:** o Armazenamento lista cada HD e SSD fixo e procura o que só ocupa espaço. O que é seguro apagar, como caches, temporários e registros antigos, fica separado do que você precisa conferir. Tudo passa pela prévia e vai para a Lixeira.
- A tela mostra quanto há na Lixeira de cada disco, na versão anterior do Windows e no Windows Update, e abre o lugar certo para você limpar.

### Biblioteca de jogos

- Biblioteca refeita: além de Steam, Epic Games e Xbox, encontra jogos da GOG, Ubisoft Connect, EA App e Battle.net no Windows. No Mac, encontra a Steam e os aplicativos marcados como jogos. Se uma plataforma falhar, a tela diz qual e as outras continuam.
- Os jogos do Xbox passam a ser encontrados. A versão anterior lia o arquivo das pastas do Xbox no formato errado.
- Um jogo em várias plataformas ou computadores aparece uma vez, com as cópias nos detalhes. Dá para separar quando não é o mesmo.
- Cada computador pode mostrar os jogos dele aos outros, se você permitir: nome, plataforma e espaço, sem caminhos, horas ou contas.
- **Jogar lá** vê se o outro computador responde, envia um despertar se for preciso, espera a comunicação e oferece o acesso remoto. Cada fase aparece com o que foi confirmado.
- Horas e conquistas da Steam pela interface oficial, com a sua chave, guardada no cofre do sistema. O SYNC só consulta quando você pede, e desconectar apaga tudo.
- Tempo de jogo medido pelo SYNC, desligado no começo e separado das horas da Steam.
- Coleções, filtros por plataforma e computador, ordem por atividade, tempo ou espaço, e um resumo com o espaço em disco.
- Uma biblioteca com milhares de jogos rola com mais fluidez.

### Acesso remoto

- **O RustDesk saiu do SYNC.** Dispositivos, a Visão Geral, "Ligar e acessar" e "Jogar lá" usam o acesso remoto do próprio SYNC, pelo botão **Ver a tela**. Os computadores precisam estar pareados, com a permissão ligada no que será visto.
- Os computadores que você cadastrou pelo ID do RustDesk continuam na lista. Para acessá-los, pareie pelo SYNC Connect. O programa RustDesk instalado não é alterado e continua funcionando por conta própria.
- O SYNC só responde depois do login. Ele não mostra a tela de entrada do Windows ou do Mac.

### Idioma e ajuda

- **English:** a interface inteira em inglês, com avisos, erros e bandeja. O português continua como padrão. A escolha está em Configurações e no primeiro passo da configuração inicial.
- Tutoriais refeitos: 13 assuntos, um para cada função, com atalho para a tela certa e uma página para resolver problemas. Todos aparecem na central de comandos.
- Configurações ganhou **Enviar uma opinião**, que abre a página do projeto no GitHub, e **Licenças de terceiros**, com os avisos dos programas livres usados pelo SYNC.
- Nomes, listas e regiões das telas revisados para leitores de tela.

### Segurança, desempenho e correções

- **Segurança:** atualização de quatro bibliotecas com falhas conhecidas, menos permissões para a janela e conferência única de quem pode chamar cada comando.
- Um banco de dados danificado não impede mais o módulo de abrir. O arquivo é guardado por 30 dias, com exceção do histórico da área de transferência, e o módulo recomeça vazio, com as permissões desligadas e um aviso.
- A atualização mostra o que muda antes de instalar e reinicia com um clique. Se o download ou a instalação falhar, a tela diz o motivo e permite tentar de novo.
- O SYNC abre mais rápido: cada módulo é carregado quando você entra nele. Uma falha numa tela não derruba mais as outras.
- Com a janela aberta e sem uso por 20 segundos, os efeitos de fundo param e o processador descansa. Eles voltam na primeira interação.
- A busca da Memória ficou mais rápida em pastas grandes, e o índice relê menos o disco quando muitos arquivos mudam.
- Corrigir o relógio do computador não bloqueia mais as automações. A Memória pausada continua apagando o que venceu.

## 0.7.1 · Interface nova · 25/12/2026

- Interface nova em todo o aplicativo: fundo grafite com brilho de brasa, superfícies mais claras no lugar de sombras, cantos menores, a fonte Figtree e ícone novo. O laranja marca o que você pode fazer. O azul e o violeta mostram dados e conexões.
- O dock deu lugar a um menu lateral com nomes, separado em "Entre computadores", "Neste computador" e "SYNC". Em janelas estreitas, ele vira uma coluna de ícones.
- A Visão Geral é um mapa: este computador no centro, os módulos com o estado de cada um à esquerda e os outros computadores à direita. A linha cheia e azul só aparece com comunicação confirmada. Os pontos violeta mostram as funções ligadas entre os dois, também em texto ao selecionar.
- Um painel resume os computadores cadastrados, os que responderam, o que aguarda você e as transferências.
- As telas se ajustam à largura do conteúdo, e não só à da janela.
- No alto contraste do sistema, o item escolhido ganha contorno.
- No Windows, a limpeza consulta a data de cada item de uma pasta diretamente, porque a listagem do sistema pode trazê-la atrasada e causar uma recusa sem motivo.

## 0.7.0 · Automações, área de transferência, acesso remoto e armazenamento · 25/12/2026

- Cada computador informa ao outro quais funções suporta. Um computador com a 0.2.3 continua pareado, com as mesmas permissões e cópias, e as funções que faltam mostram "Atualize o SYNC neste computador".
- Antes de mudar o formato de um banco local, o SYNC guarda uma cópia dele. Se um banco não abrir, a tela oferece a restauração. A Memória volta pausada, e o Connect volta com os compartilhamentos e o Bridge desligados. São mantidas até três cópias por banco, por até 30 dias, e revogar uma pasta ou apagar o histórico apaga também as cópias.
- Automações escritas por outra versão ficam guardadas e desativadas, em vez de sumirem ao salvar. A tela mostra quais são e permite excluí-las.
- Interface e automações usam um registro único de ações, com a mesma confirmação. Configurações ganha o "Registro de ações", que mostra o que foi feito e quem pediu, sem guardar destinos, nomes ou conteúdo.
- Notificações do sistema para pedidos, transferências, automações e, se você ligar, computadores. Aparecem só com o SYNC em segundo plano e não mostram nomes de arquivos ou computadores.
- As automações não consultam mais o sistema em intervalo fixo quando não há nada para acompanhar. Uma falha ao ler os programas abertos deixou de ser entendida como "jogo fechado".
- "Usar fora de casa" configura a rota privada em poucos passos: o SYNC encontra o endereço da sua VPN e uma porta livre, troca os dados com o outro computador depois de um aceite em cada lado e testa a rota.
- A porta do Connect na rede local fica igual entre reinícios. Uma VPN não é mais confundida com a rede da casa.
- O Bridge diz por que não enviou o despertar: permissão, relógios diferentes, limite de tentativas ou cabo e Wi-Fi na mesma rede. Nesse último caso, dá para escolher e salvar a placa.
- O computador que serve de Bridge pode ficar acordado enquanto está na tomada, se você ligar a opção.
- Depois de enviar um despertar, você pode abrir o RustDesk sem esperar o SYNC do destino, que só responde após o login.
- Transferências interrompidas continuam de onde pararam, mesmo depois de reiniciar um dos computadores. Os blocos já recebidos são conferidos antes de continuar, e um arquivo alterado na origem nunca é misturado com o que já chegou.
- Envio de pastas, vários arquivos com um só aceite, fila por computador e arrastar e soltar na janela. O limite de quatro arquivos de 512 MiB deu lugar a 20 mil itens por envio e 1 TiB por arquivo, com checagem de espaço no destino.
- Um envio que não deu certo pode ser refeito pelo histórico com "Enviar de novo".
- Receber arquivos em discos exFAT no macOS deixou de depender de um recurso que esse formato não tem.
- Um computador reinstalado e pareado de novo volta para o cadastro que já existia, depois da sua confirmação, em vez de criar outro cartão. As permissões antigas não passam para a chave nova.
- Recriar a Memória não desfaz mais os pareamentos. Se a chave do Connect se perder, o SYNC explica o que houve e só cria outra com a sua confirmação.
- A tela não sobe mais inteira, com a barra superior e o dock, ao focar um item no fim de uma lista com dados ocultos.
- As pastas da Memória ficam numa lista só. Em cada uma, você liga separadamente a busca e o histórico, e vê com quantos computadores ela é compartilhada. As escolhas anteriores foram mantidas, sem permissão nova.
- Pastas em outros discos fixos podem ser autorizadas. A permissão vale só para aquele disco.
- O SYNC diz por que recusou uma pasta e quais subpastas ficaram fora da busca.
- O Connect só prepara a lista compartilhada quando algo dela muda, e não a cada registro da Memória.
- O SYNC percebe suspensão, retomada, bloqueio e troca de rede pelos avisos do sistema, e o Connect volta a procurar os outros computadores na hora. Bloquear a tela esconde os dados revelados.
- No macOS, o SYNC minimizado continua respondendo com o Connect ativo, e clicar no ícone do Dock traz a janela de volta.
- "Uso do computador", em Configurações, mostra processador, memória, tamanho dos bancos e tempo de sincronização. O relatório pode ser exportado e contém só números, sem nomes, caminhos ou endereços.
- Os bancos devolvem ao disco o espaço que deixaram de usar, na abertura ou quando você pedir. A busca aceita até 300 mil itens, somando todas as pastas.
- Os Insights mostram o que dá para continuar: projetos com mudanças locais ou commits por enviar e fontes que pedem revisão. Aplicativos e projetos do resumo abrem os registros e o projeto correspondentes.
- Os contextos ganham "Retomar projeto", e "Continue de onde parou" mostra as mudanças locais de cada projeto.
- A busca no histórico ignora acentos, como já acontecia no índice.
- Uma atualização da Memória não fecha mais o contexto aberto, não move a lista que você está lendo e não troca os itens recentes sob o cursor.
- As contagens do Git agora coincidem com o `git status`: conflitos, renomeações com edição, permissões, links, pastas apagadas e o seu arquivo global de exclusões. Repositórios com milhares de arquivos são lidos por inteiro, e uma leitura parcial diz o motivo.
- Configuração inicial em cinco passos numa instalação nova: tipo e nome do computador, Connect, pareamento, pastas e início com o sistema. Cada passo pode ser pulado, e ela pode ser aberta de novo em Configurações ou pela central de comandos.
- As automações ganham novos gatilhos: dias da semana, computador que responde ou para de responder, entrada ou saída de uma rede, arquivo novo numa pasta e transferência terminada. O gatilho de programa passa a funcionar também no macOS.
- Condições nas automações, com "e" e "ou": horário, computador, rede, tomada e programa aberto.
- Novas ações: avisar, pedir confirmação, abrir aplicativo ou projeto, enviar ou pedir arquivo, despertar pelo Bridge, resumo do dia e suspender. Cada uma tem prazo, novas tentativas e a escolha de parar ou seguir.
- Cada regra pede autorização para as ações sensíveis, e mudar a regra pede de novo. Uma regra que dispara a si mesma é interrompida.
- "Testar sem executar" mostra o que uma automação faria agora. O histórico guarda o resultado de cada passo por 7, 30 ou 90 dias.
- As regras da 0.2.3 continuam valendo, e o arquivo antigo não é alterado. As que desligam o computador pedem autorização, se a confirmação estava ligada.
- Quatro modelos prontos de automação, e regras manuais na central de comandos.
- Área de transferência entre computadores pareados: textos, links e imagens, pelo botão, por um atalho, pela bandeja ou a cada cópia. Tudo começa desligado, e enviar e receber são permissões separadas em cada computador.
- Conteúdo marcado como oculto, gerenciadores de senha, aplicativos que você bloquear e textos que parecem senha, chave ou token não são enviados.
- Histórico opcional da área de transferência, só neste computador, com busca, itens fixados e prazo de 1 hora, 1 dia ou 7 dias. O conteúdo aparece oculto.
- Conexão pela internet, sem VPN, entre computadores já pareados. Começa desligada, usa um servidor de passagem seu e pede aceite numa tela que mostra o que ele recebe. O servidor só vê tráfego cifrado, e servidores públicos são recusados.
- O Connect passa sozinho para a próxima rota quando uma cai ou não é aceita: local, rede privada, direta pela internet e pelo seu servidor. A tela mostra qual está em uso.
- Modelo e instruções para um servidor de passagem próprio, na pasta `relay`.
- Acesso remoto do próprio SYNC entre computadores pareados: ver, controlar e ouvir, com permissões separadas que começam desligadas. Cada pedido espera um aceite no outro computador, que mostra um aviso durante toda a sessão e encerra na hora, pelo botão ou por um atalho. O RustDesk continua disponível.
- Na sessão: escolha da tela, da resolução e dos quadros por segundo, indicador de latência, tela cheia, envio da área de transferência e de arquivos, e volta automática depois de uma queda curta.
- "Entrar sem ninguém aceitar" é uma opção de cada computador, com confirmação e prazo. As sessões ficam registradas no computador que mostrou a tela.
- Mostrar a tela de um Windows ainda é experimental. No Mac, é preciso o macOS 13 e permitir Gravação de Tela e, para o controle, Acessibilidade.
- Nova tela Armazenamento: o que ocupa espaço nas pastas que você autorizar, por tipo, num mapa e ao longo do tempo, com pausa e cancelamento. A análise só começa quando você pede.
- Os itens são separados em candidatos à limpeza, para revisar e não remover, cada um com o motivo. Cópias iguais são confirmadas pelo conteúdo inteiro, sem baixar nada da nuvem.
- A limpeza mostra uma prévia, pede confirmação, confere cada item de novo e manda para a Lixeira. O que mudou depois da análise, a última cópia de um arquivo e lugares protegidos ficam onde estão. Nada é apagado de vez.
- Um computador pareado pode ver os totais de armazenamento de outro, sem nomes, se o dono permitir.
- Dependências de desenvolvimento atualizadas para corrigir duas falhas conhecidas.

## 0.2.3 · Central de comandos e vida em segundo plano · 21/12/2026

- Central de comandos com Ctrl+K no Windows e ⌘K no macOS, ou pelo botão "Comandos" na barra superior. Busca módulos, computadores cadastrados, tutoriais e ações, ignorando acentos. Abre um computador direto em Dispositivos, revisa pendências, busca jogos e oculta dados sensíveis.
- Iniciar com o sistema agora fica em Configurações e funciona também no macOS, por um LaunchAgent do usuário. O estado vem do próprio sistema. Aberto no login, o Sync System começa minimizado. Salvar uma automação não altera mais essa opção.
- Horários agendados não são mais pulados quando a verificação cai fora do minuto exato ou durante uma automação demorada. Um horário perdido ainda dispara por até 10 minutos, mas não horas depois de uma suspensão. Os agendamentos passam a funcionar no macOS.
- Cada automação roda de forma independente: uma regra lenta não atrasa as outras, e a mesma regra não roda duas vezes ao mesmo tempo.
- O Connect não desiste mais de reabrir quando a identidade do Memory demora no início. Ele tenta de novo com espera crescente até conseguir.
- Testes automáticos em cada alteração, no Windows e em um Mac Apple Silicon real do GitHub.

## 0.2.2 · Nova interface · 21/12/2026

- Central "Aguardando você" acima do dock, visível em qualquer módulo: arquivo chegando, pedido de arquivo, pareamento e envio aguardando o outro computador, com prazo restante e ações diretas. O ícone de Dispositivos ganha um indicador, e a janela pede atenção na barra de tarefas ou no Dock quando está em segundo plano.
- O painel do Connect mostra as pendências no topo, os nomes cadastrados dos computadores pareados, o estado com indicador de cor e as opções avançadas ao final.
- Mensagens de pedido e envio de arquivo explicam que o outro computador precisa aceitar o recebimento.
- A janela não "quica" mais ao puxar a rolagem no trackpad, o que revelava um fundo preto. Só a área de conteúdo rola, com as bordas esmaecidas sob a barra superior e o dock, e a largura não salta entre módulos.
- Nova identidade visual: fundo azul-marinho com aurora fria que deriva devagar, granulação fina e linhas de fluxo. A paleta passa de violeta a azul-gelo e verde-água em todos os módulos, incluindo o cérebro da Memória. Novo logo com dois anéis de luz que se cruzam, também no ícone do aplicativo e da bandeja.
- Dispositivos redesenhado em lista e detalhe: os computadores ficam à esquerda com indicador de estado, e o escolhido aparece à direita em cartões. O destaque desenha a ligação entre este computador e o escolhido, com pulsos de luz quando há comunicação e traço apagado quando não há. As ações principais viram botões redondos (Acessar, Enviar, Despertar, Editar), a Memória compartilhada mostra números grandes e as opções técnicas ficam recolhidas. Cadastro e edição abrem em diálogo.
- A Visão Geral ganha uma esfera de sincronização em WebGL, fiel ao GIF de referência. É uma casca de vidro desfocada, com filetes verticais de luz que giram devagar. Os polos se alternam em brilho e a esfera respira a cada 6 s. Os computadores se ligam à esfera por cabos de luz, que levam pulsos só quando há comunicação confirmada. No modo Reduzido fica um quadro parado.
- O dock ganha vidro mais profundo, indicador luminoso com uma linha de luz sob o item ativo e um clarão curto ao chegar ao módulo. Os blocos de cada módulo entram em sequência curta, e Configurações usa a mesma largura dos outros módulos.
- Separador corrigido no resumo da Visão Geral, setas próprias nas seções recolhíveis e opções do compartilhamento organizadas em grade.

## 0.2.1 · SYNC Anywhere · 20/12/2026

Primeira versão distribuída da série 0.2. A 0.2.0 não foi publicada, porque um teste falhou no macOS.

- Rotas privadas configuráveis por pareamento, com preferência pela LAN e presença autenticada.
- Pesquisa compartilhada, metadados atualizados e transferências usando a rota autenticada disponível. Cópias conhecidas continuam consultáveis offline.
- SYNC Bridge com destinos locais autorizados, histórico de pedidos e verificação posterior da comunicação. A opção de acesso encaminha ao RustDesk quando o destino responde.
- Busca compartilhada avisa quando falta escolher uma pasta, quando uma fonte mudou e quando a Memória está desativada. Salvar arquivos ou projetos exige uma fonte.
- Uma falha interna na origem deixou de ser interpretada como revogação, o que apagava permissões e cópias no outro computador. As duas máquinas precisam desta versão.
- Acrescentar fontes ao compartilhamento mantém a cópia já recebida disponível para pesquisa.
- Diagnóstico de rota nas telas existentes e migração do Connect que preserva dispositivos, permissões e checkpoints.
- Contratos de dispositivos, Memory, despertar e transferências preparados para a futura integração do SYNC Assistant.

O Anywhere e o Bridge ainda precisam de validação em redes diferentes e em equipamentos reais. O banco do Connect passa para um formato que a 0.1.13 não abre. Os testes pendentes estão na [verificação para publicar](docs/anywhere.md#checklist-da-v020).
