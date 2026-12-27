# Validação em computadores reais

Roteiros que dependem de equipamento físico. Uma função só passa a "validada" depois de testada aqui, no ambiente correspondente. Anote data, versão e resultado na tabela ao final.

Antes de começar, use a mesma versão nos três computadores e copie a pasta de dados do SYNC, com o aplicativo fechado: `%LOCALAPPDATA%\com.sync.desktop` no Windows e `~/Library/Application Support/com.sync.desktop` no macOS. Use pastas e arquivos de teste, sem dados pessoais. Para testar uma versão que ainda não saiu, use o [instalador de teste](RELEASE.md#instalador-de-teste).

## PC Gamer (Windows, cabo)

### G1. Atualização da 0.2.3
1. Anote dispositivos, pareamentos, pastas autorizadas, permissões e automações.
2. Atualize e abra o SYNC.
3. **Esperado:** tudo o que foi anotado continua igual, e o histórico anterior aparece na Memória.

### G2. LAN nos dois sentidos
1. Autorize uma pasta de teste e compartilhe-a com o MacBook.
2. Crie, renomeie e apague um arquivo nela.
3. **Esperado:** cada mudança aparece na busca do MacBook em até 40 segundos.
4. Peça um arquivo do MacBook. Compare o SHA-256 com `Get-FileHash -Algorithm SHA256`.

### G3. Destino do Bridge
1. Desligue o PC com Wake-on-LAN ativo na BIOS e na placa de rede.
2. Execute A2 no Avell e M3 no MacBook.
3. **Esperado:** o PC liga. O SYNC só mostra comunicação depois que o aplicativo responde.

### G4. Início com o sistema
1. Ative a opção em Configurações e reinicie.
2. **Esperado:** o SYNC abre minimizado após o login, e o Connect volta sozinho.

## Avell (Windows)

### A1. Suspensão e retomada
1. Com o Connect ativo, suspenda por cinco minutos e retome.
2. **Esperado:** a presença volta em até 15 segundos sem reabrir o aplicativo, e nenhum pareamento é perdido.
3. Troque do cabo para o Wi-Fi. **Esperado:** a presença volta sozinha.
4. Revele um endereço e bloqueie com Windows+L. **Esperado:** ao voltar, o dado está oculto.

### A2. Bridge
1. Ative o Bridge, cadastre o PC Gamer e autorize somente o MacBook.
2. Peça o despertar pelo MacBook. Depois, retire a autorização e peça de novo.
3. **Esperado:** o primeiro pedido é enviado, e o segundo é recusado com o motivo.
4. Repita com cabo e Wi-Fi ligados na mesma rede. **Esperado:** o pedido é recusado com esse motivo. Escolha a placa em SYNC Bridge e repita: o pacote é enviado.
5. Adiante o relógio do MacBook em cinco minutos e peça de novo. **Esperado:** a recusa cita os relógios. Volte o relógio ao automático.
6. Ligue "Manter acordado na tomada" e deixe o Avell parado além do tempo de suspensão. **Esperado:** ele continua acordado na tomada e suspende normalmente na bateria.

### A3. Revogação
1. Pareie com o MacBook, compartilhe uma pasta e confirme a busca.
2. Revogue a pasta e, depois, o pareamento.
3. **Esperado:** os resultados somem no MacBook na próxima conexão, e novos pedidos são recusados.

## MacBook Air M1

### M1. Permissões nativas
1. Instale por cima da versão anterior e abra.
2. **Esperado:** o Keychain é consultado no máximo uma vez, e o pareamento continua válido.
3. Confira a rolagem no trackpad, o modo de movimento reduzido e o bloqueio de tela, que deve ocultar dados sensíveis.

### M2. Hotspot
1. Em casa, com a VPN ligada nos dois, use "Usar fora de casa" no cartão do PC Gamer e aceite o pedido nele. **Esperado:** o teste diz que a rota está pronta. Se não responder, confira o firewall do Windows para a rede da VPN.
2. Conecte o MacBook ao hotspot do celular.
3. Pesquise, peça um arquivo e confira a rota mostrada.
4. Volte ao Wi-Fi de casa.
5. **Esperado:** a rota volta para a rede local, sem mudar nomes nem posições dos cartões.

### M3. Despertar de fora de casa
1. No hotspot, peça ao Avell para ligar o PC Gamer.
2. **Esperado:** recebimento, envio e comunicação aparecem como fases separadas.

### M4. Suspensão
1. Feche a tampa por cinco minutos durante uma sincronização e reabra.
2. **Esperado:** a sincronização continua, sem cópia duplicada.
3. Minimize o SYNC por 30 minutos sem usar o Mac, com a tela ligada, e pesquise a partir do PC Gamer. **Esperado:** o Mac continua on-line.
4. Revele um endereço em Dispositivos e bloqueie a tela com ⌃⌘Q. **Esperado:** ao voltar, o dado está oculto.
5. Feche a janela pelo botão vermelho e clique no ícone do Dock. **Esperado:** a janela minimiza e volta.

### M5. Atualizações sem perder o lugar (MacBook)
1. Na Memória, use "Ver contextos", role até o meio da lista e abra um contexto.
2. Salve alguns arquivos numa pasta com histórico e espere 30 segundos.
3. **Esperado:** o contexto continua aberto e na mesma altura, e os registros novos aparecem acima dele.

## Entre versões

### V1. 0.2.3 com a versão nova
1. Mantenha a 0.2.3 no Avell e atualize os outros dois.
2. **Esperado:** pareamento, permissões e cópias continuam. A busca, o envio e o Bridge funcionam. As funções novas mostram "Atualize o SYNC neste computador".
3. Atualize o Avell. As funções novas ficam disponíveis sem parear de novo.

### V2. Cópia de segurança e restauração
1. Use uma cópia da pasta de dados numa conta de teste do sistema, nunca os dados do dia a dia.
2. Abra a versão nova uma vez. Feche, apague o conteúdo de `connect/connect.sqlite3` e abra de novo.
3. **Esperado:** Dispositivos oferece "Restaurar cópia de segurança" quando existe uma cópia. Depois da restauração, os pareamentos voltam, com compartilhamentos e Bridge desligados.

### V3. Notificações nativas (Windows e macOS, aplicativo instalado)
1. Minimize o SYNC. Envie um arquivo a partir de outro computador.
2. **Esperado:** aparece um aviso sem nome de arquivo ou computador. Com o SYNC em primeiro plano, não aparece.
3. Desligue "Transferências" em Configurações e repita. **Esperado:** nenhum aviso ao terminar.

### V4. Automação por programa (Windows e macOS)
1. Crie uma regra para quando um programa abrir e outra para quando fechar, cada uma com um aviso.
2. Abra e feche o programa. **Esperado:** cada regra roda uma vez e aparece no histórico das Automações.

### V5. Consumo em uso prolongado (os três computadores)
1. Depois de atualizar, abra Configurações, "Uso do computador", e exporte o relatório.
2. Use o SYNC minimizado por um dia, com o Connect ativo, e exporte de novo. Num notebook, anote a carga da bateria no início e no fim.
3. **Esperado:** o relatório não tem nomes, caminhos nem endereços. O processador minimizado fica perto de zero, e a memória e os bancos não crescem sem parar.

### V6. Primeira abertura (conta de teste no Windows e no macOS)
1. Instale o SYNC numa conta do sistema que nunca o usou e abra. **Esperado:** a configuração inicial aparece uma vez.
2. Ative o Connect, pareie com outro computador e autorize uma pasta de teste sem sair dela. **Esperado:** o código aparece ali, e o firewall do Windows pede permissão no máximo uma vez.
3. Feche, abra de novo. **Esperado:** a configuração não volta sozinha e está em Configurações.
4. Numa instalação atualizada da 0.2.3, já em uso, ela não aparece.

### T1. Retomada de uma transferência (PC Gamer e MacBook)
1. Envie um arquivo de pelo menos 5 GiB e aceite no destino.
2. No meio, desligue o Wi-Fi do Mac por um minuto. **Esperado:** os dois lados mostram "Pausada" e, ao voltar a rede, o envio continua do ponto em que estava.
3. Repita encerrando o SYNC de quem recebe pelo menu e abrindo de novo. **Esperado:** continua sem pedir outro aceite.
4. Compare o SHA-256 dos dois arquivos (`shasum -a 256` no Mac, `Get-FileHash` no Windows). **Esperado:** iguais.

### T2. Pastas e arrastar e soltar (Windows e macOS)
1. Solte uma pasta com subpastas e um arquivo na janela do SYNC, nos dois sentidos. **Esperado:** o SYNC pergunta o computador, o destino aceita uma vez e a pasta chega completa.
2. Envie a mesma pasta outra vez. **Esperado:** ela vira uma pasta nova com número, sem alterar a primeira.
3. Receba num pendrive exFAT no Mac. **Esperado:** o arquivo aparece com o nome certo.
4. Durante um envio pausado, cancele de um lado. **Esperado:** o arquivo `.sync-partial-…` some da pasta de destino do outro na próxima conexão.

### I1. Computador reinstalado (Avell e MacBook)
1. No Avell, com os dois pareados e o cadastro vinculado, abra o SYNC com outra conta do Windows e pareie de novo com o Mac.
2. No Mac, abra Dispositivos. **Esperado:** o pareamento novo oferece "Vincular a um cadastro", ou o próprio cartão do Avell pede a confirmação.
3. Desligue o SYNC da conta antiga e vincule ao cadastro do Avell. **Esperado:** um só cartão, com o mesmo nome e despertar, e nenhuma pasta compartilhada até você escolher de novo.

### P1. Pastas autorizadas (PC Gamer com segundo disco e MacBook)
1. Antes de atualizar, anote quais pastas estão no histórico e no Índice pessoal. Atualize e abra Memória, Fontes e privacidade. **Esperado:** cada pasta aparece uma vez, com as mesmas permissões de antes.
2. Adicione uma pasta de outro disco sem marcar a opção. **Esperado:** recusa explicada. Marque e escolha de novo. **Esperado:** pasta com o selo "Outro disco" e busca funcionando.
3. Compartilhe essa pasta e desligue a busca dela. **Esperado:** os resultados saem do outro computador na próxima conexão.
4. Tente um pendrive. **Esperado:** recusa explicada.

### R1. Regras antigas (computador com a 0.2.3 e automações)
1. Anote as regras. Copie `automations.json` da pasta de configuração e atualize.
2. **Esperado:** todas aparecem com o mesmo gatilho e as mesmas ações. As que desligam o PC pedem autorização, se "Confirmar desligamento" estava ligado.
3. Mude uma regra. **Esperado:** `automations.json` continua igual à cópia.

### R2. Chegar em casa (MacBook e PC Gamer)
1. Em casa, use o modelo "Ligar o PC ao chegar em casa", guarde a rede com um nome e ative.
2. Saia da rede e volte, com o PC suspenso. **Esperado:** o histórico mostra o despertar como "Solicitada", e o PC liga.
3. Repita com a VPN ligada. **Esperado:** a regra não roda, ou roda só depois que a VPN deixar de ser a rota principal.

### R3. Sugerir um download (MacBook e PC Gamer)
1. Use o modelo de envio de download, escolha a pasta e autorize. Baixe um arquivo.
2. **Esperado:** a pergunta mostra o nome do arquivo em qualquer tela. "Não" encerra sem enviar. "Sim" envia, e o outro computador ainda pede o aceite.
3. Troque o computador de destino. **Esperado:** a regra fica desativada e pede nova autorização.

### R4. Suspender e desligar (só com o trabalho salvo)
1. Crie uma regra manual com "Pedir confirmação" e "Suspender este computador". Execute e responda "Não". **Esperado:** nada acontece.
2. Execute e confirme. **Esperado:** o computador suspende. No Windows, repita com "Desligar este computador".

### C1. Copiar e colar (MacBook e um Windows)
1. Ligue o compartilhamento nos dois, marque Enviar e Receber e copie no Mac um texto com acentos. Use "Enviar agora" e cole no Windows. **Esperado:** texto idêntico, e a tela do Mac diz que o Windows recebeu.
2. Repita no sentido contrário, com um link e com uma captura de tela. **Esperado:** os três chegam.
3. Repita com o SYNC minimizado, pelo atalho e pela bandeja. **Esperado:** o resultado chega como notificação, sem o conteúdo.
4. Desligue o compartilhamento e use o atalho. **Esperado:** nada acontece, e outro programa pode usar a combinação.

### C2. Três computadores no automático
1. Ligue "Enviar cada cópia sozinho" nos três, com Enviar e Receber marcados entre todos. Copie um texto em um deles. **Esperado:** ele chega aos outros dois uma vez, e a atividade para de crescer.
2. Pause um deles, copie nele e retome. **Esperado:** o que foi copiado na pausa não sai.
3. Desmarque Receber em um e copie em outro. **Esperado:** só o terceiro recebe.

### C3. Leitura no macOS (MacBook, aplicativo instalado)
1. Ligue o envio automático e copie algo. Anote se o macOS mostra um aviso e o texto dele.
2. Em Ajustes do Sistema, Privacidade e Segurança, procure a opção de colar de outros aplicativos e teste cada escolha. **Esperado:** com "Perguntar" ou "Negar", a tela explica que o automático espera, e nenhum aviso aparece a cada cópia.

### C4. Conteúdo que não pode sair (macOS e Windows)
1. Com o automático ligado, copie uma senha de teste no gerenciador que você usa. **Esperado:** ela não sai, e a atividade diz o motivo, sem mostrar a senha.
2. Bloqueie um aplicativo e copie nele. **Esperado:** não sai.
3. Ligue o histórico e repita os dois passos. **Esperado:** nada disso é guardado.

### C5. Imagens entre programas (Windows)
1. Receba uma imagem do Mac e cole no Paint, no navegador e num editor de texto. **Esperado:** ela aparece nos que aceitam imagem.
2. Copie uma imagem de cada um e envie ao Mac. **Esperado:** cores e transparência corretas.
3. Abra o histórico do Windows (Win+V) depois de receber um item. **Esperado:** o item não segue para a sua conta da Microsoft em outro computador.

### N1. Internet sem VPN (MacBook e PC Gamer, com um servidor seu)
1. Prepare o servidor e ligue nos dois como em [internet.md](internet.md#ligar), em casa. Confirme que o cartão continua em "Conexão local".
2. Leve o Mac para o hotspot do celular, sem VPN. **Esperado:** em até um minuto, o cartão mostra "Direta pela internet" ou "Pelo seu servidor".
3. Envie um arquivo de cada lado. **Esperado:** chegam iguais, com o aceite de sempre.
4. Volte para casa. **Esperado:** "Conexão local" de novo, sem mexer em nada.

### N2. Quedas e revogação (os mesmos)
1. No hotspot, pare o servidor. **Esperado:** se a rota era direta, a conversa aberta continua. Uma ligação nova espera o servidor voltar.
2. Ligue o servidor. No PC, desligue "Pela internet" para o Mac. **Esperado:** o Mac perde a comunicação na hora e o pareamento continua.
3. Ligue de novo, confirme a volta e remova o pareamento no PC. **Esperado:** o Mac não conecta por nenhuma rota.

### N3. Servidor fechado para os outros
1. Tire o identificador do Mac da lista e reinicie o servidor. **Esperado:** o Mac diz que o servidor não aceitou este computador.
2. Devolva a linha e reinicie. **Esperado:** volta sozinho em alguns minutos.

### N4. Bateria (MacBook)
1. Use o Mac por uma tarde na bateria com a internet desligada e outra com ela ligada. Compare "Uso do computador" e o consumo no Monitor de Atividade.

### E1. Permissões e pedido (MacBook e um Windows)
1. No Mac, em Dispositivos, ligue "Ver esta tela" para o Windows. **Esperado:** a tela explica a Gravação de Tela e abre o pedido do macOS só depois do clique.
2. No Windows, use "Ver a tela" e peça o controle. **Esperado:** o Mac mostra o pedido com o nome que você deu ao Windows. "Recusar" chega ao Windows como recusa.
3. Repita com "Só mostrar" e depois com o controle permitido. **Esperado:** na primeira vez, mouse e teclado não agem no Mac.
4. Retire a Acessibilidade e peça de novo. **Esperado:** a imagem aparece e a tela explica por que o controle não funciona.

### E2. Encerrar na hora (os mesmos)
1. Com o controle ativo, use o botão do aviso, depois o atalho e depois feche o aviso, uma sessão para cada. **Esperado:** a imagem para na hora, e o Windows diz que foi encerrada no outro computador.
2. Abra um aplicativo em tela cheia no Mac. **Esperado:** anote se o aviso continua visível. O atalho encerra mesmo assim.
3. Segure Shift no Windows e bloqueie a tela do Mac. **Esperado:** a sessão termina e o Shift não fica preso.
4. Retire "Controlar" e depois "Ver esta tela" com a sessão aberta. **Esperado:** primeiro só o controle para, depois a imagem.

### E3. Imagem, teclado e som (os mesmos)
1. Digite um texto com acentos, use copiar e colar, a rolagem e um clique duplo. **Esperado:** iguais ao teclado local. Repita com o teclado de cada sistema.
2. Troque de tela, de resolução e de quadros por segundo, e use a tela cheia. **Esperado:** a imagem volta em cerca de um segundo.
3. Permita "Ouvir" e toque uma música. **Esperado:** som sem cortes. Anote o atraso em relação à imagem.
4. Deixe um vídeo por 10 minutos. Anote a latência da barra e o "Uso do computador" nos dois.

### E4. Mostrar a tela de um Windows (PC Gamer e Avell, experimental)
1. Repita E1 a E3 com o Windows sendo visto. Anote a placa de vídeo de cada um.
2. Abra um programa como administrador. **Esperado:** a imagem continua, e o mouse e o teclado não agem nele.
3. Com duas telas de escalas diferentes, confira se o ponteiro acerta o lugar em cada uma.

### E5. Senha, queda e internet (os três)
1. Ligue "Entrar com senha" por 1 hora e entre do outro computador com a senha. **Esperado:** a sessão abre sem pergunta, com o aviso. Depois do prazo, a senha não vale mais, e uma sessão aberta com ela termina.
   - Erre a senha 5 vezes. **Esperado:** a quinta avisa a pausa de 15 minutos, a senha certa também não entra, e o computador visto mostra os erros.
   - Crie a senha com acento no Mac e digite-a no Windows. **Esperado:** entra.
   - Troque a senha com uma sessão só de imagem aberta. **Esperado:** a sessão termina.
   - Bloqueie a tela e tente entrar. **Esperado:** o outro computador diz que a tela está bloqueada.
2. Durante uma sessão, desligue o Wi-Fi por 15 segundos. **Esperado:** "Tentando voltar" e a imagem retorna. Com um minuto, a sessão termina.
3. Repita pelo hotspot, com o seu servidor de passagem. **Esperado:** a barra mostra a rota em uso.
4. Confira "Sessões neste computador". **Esperado:** cada sessão com horário, duração e fim corretos.

### E6. Tela de login e avisos do Windows (PC Gamer e Avell, vistos do Mac)
Conferido em 26/12/2026 num Windows Server 2025 descartável do CI, com imagem: instalar, bloquear, desbloquear e responder a um aviso de administrador. O passo 4 e os computadores físicos continuam pendentes.
1. Com "Entrar com senha" ligada, ligue "Tela de login e avisos do Windows" e responda "Não" ao Windows. **Esperado:** a tela diz que nada mudou. Repita com "Sim". **Esperado:** a opção fica ligada.
2. Bloqueie o Windows (`Win + L`) e entre do Mac com a senha. **Esperado:** a tela de bloqueio aparece com a faixa do SYNC no alto. Digite o PIN ou a senha do Windows. **Esperado:** desbloqueia e a sessão continua.
3. Na sessão, abra um programa como administrador. **Esperado:** o aviso aparece, e "Sim" e "Não" funcionam.
4. Reinicie o Windows e, sem ninguém entrar, conecte do Mac. **Esperado:** a tela de login aparece e a barra diz "Controlando". Mova o mouse, clique e digite a senha do Windows. **Esperado:** a sessão continua e, quando o SYNC abre, volta sozinha. Repita com Desligar e ligar. Se a barra disser "Só vendo", confira Controlar e "Atualizar o serviço" no Windows. Se disser "Controlando" e nada se mover, o motivo fica em `data\guard.log`, na pasta do serviço, só com o lugar e o código do erro.
5. Clique na faixa no próprio Windows. **Esperado:** a sessão termina.
6. Desligue a opção, bloqueie e tente entrar. **Esperado:** o Mac diz que a tela está bloqueada.
7. Com duas telas e com HDR, se houver, repita o passo 2. Anote a placa de vídeo.
8. Desinstale o SYNC. **Esperado:** o serviço "SYNC - tela de login e avisos do Windows" some de Serviços.

### S1. Entrar com o ChatGPT (macOS e Windows)
1. Abra Assistente, "Conectar o ChatGPT" e "Continuar com ChatGPT". **Esperado:** o navegador abre no site da OpenAI e, depois do aceite, o SYNC mostra a conta conectada, com o e-mail oculto, e a lista de modelos.
2. Autorize só "Arquivos" e pergunte "Onde está o arquivo que baixei ontem?". **Esperado:** resposta com fonte e horário.
3. Pergunte sobre um projeto. **Esperado:** o Assistente diz que falta autorização.
4. Feche e abra o SYNC. **Esperado:** continua conectado. Volte depois de uma hora e pergunte de novo. **Esperado:** funciona sem nova entrada.
5. Remova o SYNC nos ajustes do ChatGPT e pergunte. **Esperado:** o SYNC pede para entrar de novo.

### S2. Permissão do dono (dois computadores)
1. No Assistente do Mac, pergunte por um arquivo do PC Gamer. **Esperado:** ele diz que há itens que o dono não autorizou.
2. No PC Gamer, ligue "Pode enviar as cópias recebidas daqui a uma IA externa" para o Mac e repita. **Esperado:** o arquivo aparece.
3. Desligue e repita na mesma conversa, com os dois conectados. **Esperado:** a conversa não continua.

### L1. Análise do computador (os três)
1. Em Armazenamento, autorize a pasta pessoal e analise. **Esperado:** no Mac, o sistema pode perguntar sobre Mesa, Documentos e Downloads, e sobre nada mais. Anote qualquer outro pedido.
2. Pause, espere um minuto e continue. Depois cancele e analise de novo. **Esperado:** nada avança na pausa, e cancelar mantém o resultado anterior.
3. Compare o total de duas pastas grandes com o Finder ou o Explorador. Anote a duração, o processador e a memória em "Uso do computador".

### L2. Lixeira (Mac e um Windows)
Use só arquivos criados para o teste. Copie um arquivo de 300 MB para Downloads e para outra pasta.
1. Analise, escolha a cópia de Downloads e confirme. **Esperado:** ela aparece na Lixeira do sistema e volta para o lugar com "Restaurar" ou "Devolver".
2. Escolha as duas cópias de outro par. **Esperado:** recusado, porque nenhuma ficaria.
3. Escolha um arquivo, altere-o e só depois confirme. **Esperado:** ele fica onde está, com o motivo.
4. No Windows, repita o item 1 num segundo disco com a Lixeira desligada nas propriedades dele. **Esperado:** o SYNC diz que o sistema não aceitou, e o arquivo continua lá.

### L3. Nuvem (Mac com iCloud, Windows com OneDrive)
1. Deixe um arquivo grande só na nuvem e analise a pasta. **Esperado:** ele continua sem baixar e entra na contagem da nuvem.
2. Confira um arquivo sincronizado que já está no disco. **Esperado:** fica em "Para revisar", com o aviso sobre os outros aparelhos.

### L4. Totais entre computadores (dois quaisquer)
1. Peça os totais sem permissão, depois com ela, e depois de retirá-la. **Esperado:** recusa explicada, totais sem nenhum nome e recusa de novo.

### L5. Liberar espaço por disco (Windows com dois discos, e macOS)
1. Abra Armazenamento. **Esperado:** cada HD e SSD fixo aparece uma vez, com o tipo certo no Windows. Pendrive, rede e imagem aberta não aparecem.
2. Procure em todos. **Esperado:** o resultado de cada disco aparece quando ele termina, e nada muda nos arquivos.
3. Confira cada item de "Seguro apagar" em **Mostrar**. **Esperado:** só caches, temporários e registros. Anote qualquer outra coisa e não limpe.
4. Feche os programas, escolha um cache e mande para a Lixeira. **Esperado:** o programa abre normalmente depois, e o tamanho da Lixeira cresce na tela.
5. Use **Abrir a Lixeira** e, no Windows, **Abrir a limpeza do Windows**. **Esperado:** abre a tela certa do sistema, sem apagar nada.

### W1. Continuar no MacBook (PC Gamer e MacBook)
Use uma pasta criada para o teste até o W4 passar.
1. No PC, adicione um projeto, anote o que falta e divida "Só mostrar onde parei". **Esperado:** no Mac, **Continuar aqui** mostra branch, pendências e anotação, e nenhum arquivo chega.
2. No PC, mude para "Nos dois sentidos". No Mac, escolha uma pasta vazia, confira a prévia e comece. **Esperado:** antes de confirmar, a pasta continua vazia. Depois, os arquivos são iguais e `.env` e `.git` não vieram.
3. Edite nos dois sentidos, com acentos no nome do arquivo. **Esperado:** chega em até um minuto.

### W2. Reabrir a sessão (Windows e macOS)
1. Inclua um aplicativo e uma página e use **Reabrir sessão**. **Esperado:** o VS Code abre a pasta certa, com o aplicativo e a página. Nada abre no outro computador.
2. Desinstale ou mova o aplicativo e repita. **Esperado:** a tela diz qual não encontrou.

### W3. Conflito e queda (os mesmos)
1. Desligue o Wi-Fi do Mac, edite o mesmo arquivo nos dois e religue. **Esperado:** as duas versões guardadas. Escolha uma e recupere a outra.
2. Copie um arquivo de 1 GiB, com o limite aumentado, e desligue o Wi-Fi no meio. **Esperado:** continua de onde parou.
3. Repita e force o encerramento do SYNC no computador que recebe. **Esperado:** ao abrir, nenhum arquivo pela metade no projeto.

### W4. Exclusão em massa (os mesmos)
1. Apague a maior parte dos arquivos num lado. **Esperado:** a troca para, nada some no outro. "Trazer de volta" recupera tudo.
2. Repita e confirme "Eu excluí mesmo". **Esperado:** o outro lado também pergunta. Ao aceitar, os arquivos vão para a área recuperável.
3. Renomeie `Foto.png` para `foto.png` no Windows. **Esperado:** muda no Mac sem conflito nem cópia.

### W5. Arquivo aberto (Windows)
1. Deixe um documento aberto no Word e altere-o no Mac. **Esperado:** o Windows não troca o arquivo em uso, diz que ele ficou para depois e o troca quando você fechar.

### W6. Git (dois computadores e um repositório de teste)
1. Faça um commit sem enviar. **Esperado:** aviso nos dois computadores.
2. Use **Enviar** e, no outro, **Buscar do servidor**. **Esperado:** a confirmação mostra a branch e o servidor, com o login que você já usa.
3. Troque a branch em um deles. **Esperado:** a troca de arquivos espera.
4. Compare a primeira cópia entre dois clones com `core.autocrlf` diferente. Anote quantos conflitos aparecem.

### G1. Plataformas (Windows)
1. Com cada launcher que você usa instalado, abra a Biblioteca. **Esperado:** os jogos instalados aparecem uma vez, sem conteúdos extras nem programas que não são jogos. Anote qual plataforma faltou e o que ela mostra de diferente.
2. Use **Jogar** em um jogo de cada plataforma. **Esperado:** abre o jogo ou o launcher na página dele.
3. No Mac, confira a Steam e os aplicativos de jogos. **Esperado:** nada que não seja jogo.

### G2. Mesmo jogo em dois lugares (dois computadores)
1. No PC, permita que o MacBook veja os jogos. No Mac, use **Pedir a lista**. **Esperado:** antes da permissão, a tela diz que o PC não permite. Depois, um jogo que está nos dois aparece uma vez, com as duas cópias.
2. Separe um jogo e junte de novo. Retire a permissão e peça a lista outra vez. **Esperado:** a cópia da lista some do Mac.

### G3. Conta Steam (qualquer um)
1. Conecte com a sua chave e compare as horas e as conquistas de três jogos com a Steam. **Esperado:** iguais. Um jogo sem conquistas diz que não tem.
2. Tente com uma chave errada e com **Detalhes dos jogos** oculto. **Esperado:** cada caso explicado, sem guardar a chave errada.
3. Desconecte. **Esperado:** horas e conquistas somem. Depois, invalide a chave de teste na página da Steam.

### G4. Tempo medido (Windows e macOS)
1. Ligue a medição, jogue 10 minutos cronometrados e feche o jogo. **Esperado:** cerca de 10 minutos, com até 1 minuto de diferença. Com o jogo aberto, o cartão diz "Aberto agora".
2. Repita suspendendo o computador por 5 minutos no meio. **Esperado:** a suspensão não conta.

### G5. Jogar no PC Gamer (MacBook e PC Gamer)
1. Com o PC ligado e o SYNC aberto, use **Jogar lá**. **Esperado:** responde sem despertar e oferece o acesso remoto.
2. Com o PC suspenso e depois desligado, repita. **Esperado:** "Despertar: Enviado", espera e confirmação só depois de o SYNC do PC responder. Anote o tempo.
3. Deixe o PC na tela de senha. **Esperado:** sem confirmação, sem dizer que ele está desligado.
4. Abra um jogo pelo acesso remoto e anote se dá para jogar.

### U1. Interface nova (os três)
1. Abra cada item do menu lateral com a janela grande e depois no tamanho mínimo. **Esperado:** nada cortado, e no tamanho mínimo o menu vira uma coluna de ícones com o nome ao passar o mouse.
2. Na Visão Geral, compare o mapa com a realidade: um computador ligado com o SYNC aberto, um desligado e um sem Connect. **Esperado:** linha azul e cheia só no primeiro. Selecione cada um e confira as funções listadas.
3. Arraste a janela pela barra superior e pelo espaço vazio do menu. Minimize, maximize e feche. No Mac, confira que os três botões não cobrem o logotipo.
4. Percorra o menu com Tab e Enter. **Esperado:** contorno laranja sempre visível.
5. No Windows, ligue um tema de contraste. **Esperado:** o item escolhido aparece com contorno e os textos continuam legíveis.
6. Deixe a Visão Geral aberta por 5 minutos e anote processador e memória em "Uso do computador".

### Q1. Atualizar um aplicativo instalado (Mac e um Windows)
1. Com uma versão anterior instalada, abra Configurações quando houver uma versão nova. **Esperado:** as mudanças aparecem antes do botão de instalar.
2. Desligue a rede no meio do download. **Esperado:** a tela diz o que houve e oferece "Tentar de novo". Ligue a rede e repita.
3. Use "Reiniciar agora". **Esperado:** o SYNC fecha e abre sozinho na versão nova, com os ajustes e pareamentos no lugar.

### Q2. Inglês (Mac e um Windows)
1. Troque para English em Configurações. **Esperado:** telas, erros, bandeja, avisos do sistema e janelas de escolha em inglês. Só os nomes que você escreveu continuam iguais.
2. Peça uma sessão remota. **Esperado:** o aviso flutuante também em inglês.
3. Volte para o português.

### Q3. Consumo numa instalação em uso (os três)
1. Com Connect, Memória e área de transferência ligados, deixe a Visão Geral aberta e visível por 5 minutos sem tocar em nada. Anote o processador e a memória do SYNC no Monitor de Atividade ou no Gerenciador de Tarefas, somando os processos do WebView.
2. Minimize por mais 5 minutos e anote de novo.
3. **Esperado:** perto das metas de [performance.md](performance.md). Mexa o mouse: os efeitos voltam na hora.

### Q4. Leitor de tela (VoiceOver no Mac, Narrador no Windows)
1. Percorra o menu, a Visão Geral, um diálogo e uma lista. **Esperado:** cada item tem nome, e o foco volta ao botão quando o diálogo fecha.

### Q5. Pasta grande no Windows (um HD ou SSD)
1. Autorize na Memória uma pasta com dezenas de milhares de arquivos e anote o tempo da primeira leitura.
2. Busque um nome e altere um arquivo. **Esperado:** a busca responde na hora e a mudança aparece em segundos.

### Z1. Primeira versão assinada (Mac e um Windows)

Depende dos certificados descritos em [ASSINATURA.md](ASSINATURA.md).

1. Publique uma versão pequena com os segredos criados. **Esperado:** o workflow confere a assinatura e, no Mac, a notarização.
2. Baixe pelo navegador num computador que nunca teve o SYNC e abra. **Esperado:** o Mac não pede "Abrir Mesmo Assim". No Windows, as propriedades do instalador mostram quem assinou. O SmartScreen ainda pode avisar.
3. Atualize um Mac com a versão anterior. **Esperado:** os pareamentos continuam. Anote se o macOS pediu de novo as Chaves, a Gravação de Tela ou a Acessibilidade.

## Resultados

| Data | Roteiro | Versões | Computadores | Resultado |
| --- | --- | --- | --- | --- |
| 20/12/2026 | Busca e pedido de arquivo, Windows para macOS | não anotadas | PC Gamer e MacBook | Aprovado na LAN |
