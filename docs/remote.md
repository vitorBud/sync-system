# Acesso remoto próprio

Ver, controlar e ouvir um computador já pareado, sem outro programa. Tudo começa desligado. Desde a 0.8.0, é o único acesso remoto do SYNC: o atalho para o RustDesk saiu.

## Usar

1. No computador que será visto, abra **Dispositivos**, escolha o outro computador e ligue **Ver esta tela** em "Acesso à sua tela". **Controlar** e **Ouvir** são permissões separadas.
2. No Mac, permita o que a tela pedir (veja [Permissões do sistema](#permissões-do-sistema)).
3. No outro computador, escolha o cadastro e use **Ver a tela**. O pedido só sai depois de "Pedir acesso".
4. Quem está no primeiro computador escolhe Recusar, Só mostrar ou Permitir controle. Sem resposta em 60 segundos, o pedido termina. Com uma [senha](#entrar-com-senha), não é preciso ter alguém lá.

Durante a sessão, um aviso com o botão **Encerrar** fica à frente das janelas do computador controlado. O atalho também encerra: `Ctrl + Shift + Alt + X` no Windows e `⌃ ⌥ ⌘ X` no Mac. Se outro programa já usa a letra X, o SYNC tenta Q e depois K, e o aviso mostra qual vale.

Quem controla sai da imagem com `Ctrl + Alt + Shift + Esc`, que leva o foco para a barra da sessão.

## Segurança

| Situação | O que acontece |
| --- | --- |
| Identidade | A sessão usa o Connect: só pares com a chave confirmada, por qualquer rota já autorizada, com TLS 1.3 de ponta a ponta |
| Permissões | Ver, controlar e ouvir são conferidos no computador controlado, no pedido e durante a sessão |
| Aviso ou atalho indisponível | A sessão não começa |
| Registro indisponível | A sessão não começa |
| Fechar o aviso | Encerra a sessão |
| Tela bloqueada | Ninguém entra, e quem estava sai. A exceção é a opção [Tela de login e avisos do Windows](#tela-de-login-e-avisos-do-windows), só com senha |
| Permissão retirada ou pareamento removido | A sessão aberta termina. Retirar só o controle deixa a imagem |
| Sessão com controle aberta | O SYNC recusa ampliar permissões de acesso remoto, porque um clique nessa hora pode ser de quem está controlando |
| Fim por qualquer motivo | Teclas e botões pressionados são soltos |
| Falha interna | Aparece como falha, e nunca como revogação |

O computador controlado aceita uma sessão por vez, só gestos de uma lista fechada de teclas e até um limite por segundo. Energia, volume e mídia ficam de fora. Não há terminal, comando nem registro do que foi digitado. Nenhuma imagem ou som é gravado.

### Entrar com senha

Para usar um computador seu sem ninguém lá. No computador que será visto, ligue **Entrar com senha** no cadastro do outro, crie a senha e escolha o prazo: 1 hora, 8 horas, 7 dias, 30 dias ou até você desligar. No outro, digite a senha em **Ver a tela**.

São duas provas: a chave do computador pareado e a senha. Uma sem a outra não abre nada.

| Situação | O que acontece |
| --- | --- |
| Onde a senha fica | Só no computador que será visto, como um resumo Argon2id (64 MiB, três passadas) com sal próprio. Ninguém consegue lê-la de volta. Quem entra a digita a cada acesso, e ela não é guardada lá |
| No caminho | Vai dentro da conexão TLS 1.3 do Connect, depois de a chave do outro computador ser confirmada. Não passa por registro nem por mensagem de erro |
| Senha fraca | Recusada: menos de 10 caracteres, menos de 5 diferentes ou sequências comuns |
| Senha errada | A tentativa termina e nunca vira um pedido para alguém aceitar. É contada antes da conferência, então cair a conexão não dá uma tentativa grátis |
| 5 erros seguidos | Nenhuma senha é testada por 15 minutos, nem a certa. Depois, cada novo erro para por 1 hora. A contagem continua depois de reabrir o SYNC, e o computador mostra quantos erros houve |
| Trocar ou desligar a senha | Encerra a sessão que entrou com a anterior. Só pode ser feito no próprio computador e nunca durante uma sessão com controle |
| Queda da conexão | A mesma sessão volta sem a senha por até 45 segundos. Quem foi encerrado lá precisa digitar de novo |
| Tela bloqueada | Ninguém entra, e a senha nem é testada, a não ser com a opção abaixo, no Windows |
| Cópia de segurança restaurada | A senha e as permissões não voltam |
| Outro computador na 0.8.0 | Não conhece a senha. Alguém precisa aceitar |

O aviso, o atalho para encerrar, as permissões e o registro valem como nas outras sessões. No Mac, para uso sem ninguém por perto, o computador precisa ficar ligado, com a sessão do usuário aberta e sem bloqueio automático de tela. Isso deixa quem estiver fisicamente perto usar o computador: escolha isso só num lugar de confiança. No Windows, prefira a opção abaixo e deixe a tela bloquear.

### Tela de login e avisos do Windows

O Windows mostra a tela de bloqueio, a de login e os avisos de administrador ("Sim" ou "Não") numa área que um programa comum não vê. Esta opção instala um serviço do SYNC que alcança essa área.

1. No Windows que será visto, ligue **Entrar com senha** para o outro computador.
2. Logo abaixo, ligue **Tela de login e avisos do Windows** e responda "Sim" ao aviso do Windows. Só um administrador pode instalar.
3. Em Configurações, deixe o SYNC abrir com o Windows. O serviço atende sozinho enquanto ninguém entrou. Depois que alguém entra, ele precisa do SYNC aberto para mostrar o aviso da sessão.

| Situação | O que acontece |
| --- | --- |
| Quem entra | Só o computador pareado que você escolheu, com a chave dele e a senha criada em Entrar com senha. As duas são conferidas pelo próprio serviço, e a pausa depois de 5 erros também vale nele |
| Senha ou PIN do Windows | Continuam necessários para desbloquear. São digitados na sessão, e o SYNC não os guarda |
| Outro programa deste computador | Não consegue usar o serviço para responder "Sim" a um aviso. O SYNC da pessoa só repassa bytes cifrados, e incluir um computador ou trocar a senha exige um administrador |
| Tirar a permissão | Vale na hora, sem administrador: desligue a opção, a senha ou o pareamento |
| Aviso de sessão | Com alguém no computador, é a janela de sempre, e a sessão não começa sem ela. Na tela protegida e antes do login, é uma faixa no alto. Um clique nela encerra |
| Rede | Antes de alguém entrar, o serviço abre uma porta só para a rede local e redes privadas, com uma regra própria no firewall do Windows. As rotas de fora de casa que você já autorizou continuam valendo |
| Alguém entra durante a sessão | O SYNC assume quando abre, e a sessão volta sozinha, sem pedir a senha de novo |
| Atualização do SYNC | O serviço fica na versão anterior até você usar "Atualizar o serviço", porque trocá-lo exige um administrador |
| Ligar Controlar ou Ouvir depois | Antes de alguém entrar, vale a permissão guardada no serviço. Até você confirmar "Atualizar o serviço", a tela de login aparece, mas não aceita o mouse nem o teclado. O SYNC pede essa confirmação ao ligar a permissão |
| Desinstalar o SYNC | O desinstalador retira o serviço, os dados dele e a regra do firewall, com a permissão de administrador |

O serviço fica em `Arquivos de Programas\Sync System Guard` e roda com a conta do sistema. A chave deste computador, a lista de quem entra e o resumo da senha ficam numa pasta que só o sistema e administradores abrem.

O que ele não faz: enviar `Ctrl + Alt + Del`, mostrar sessões da Área de Trabalho Remota do Windows e alcançar a tela de login do Mac.

O computador controlado guarda as últimas 200 sessões: quem, quando, por quanto tempo, com que permissões e como terminou. O conteúdo da tela não entra no registro.

## Permissões do sistema

| Sistema | O que é preciso | Limite |
| --- | --- | --- |
| macOS, ser visto | macOS 13 ou mais novo e Gravação de Tela. Reabra o SYNC depois de permitir | Sem ela, quem pede recebe o motivo |
| macOS, ser controlado | Acessibilidade | Sem ela, a sessão só mostra a tela |
| macOS, ver outro computador | macOS 13.3 ou mais novo, por causa do decodificador do WKWebView | A tela avisa e não envia o pedido |
| Windows, ser visto e controlado | Nada além do SYNC | Janelas abertas como administrador e a tela de login não recebem mouse nem teclado |
| Windows, tela de login e avisos | Um administrador, uma vez, para instalar o serviço | O computador precisa estar ligado. Um disco com BitLocker que pede PIN ao ligar para antes do Windows |

## Decisão técnica

A captura e a codificação são do próprio sistema, e a imagem usa a conexão que o Connect já tem.

| Parte | macOS | Windows |
| --- | --- | --- |
| Tela | ScreenCaptureKit | Windows Graphics Capture. No serviço, Desktop Duplication, com GDI como alternativa |
| H.264 | VideoToolbox, no modo de baixa latência | Media Foundation: placa de vídeo primeiro, codificador do Windows como alternativa |
| Som | ScreenCaptureKit | WASAPI |
| Mouse e teclado | Eventos do Core Graphics | `SendInput` |

Os quadros chegam ao WebView por um `Channel` do Tauri em binário, sem JSON, e são decodificados pelo WebCodecs em um canvas. O som vai como PCM de 48 kHz.

Uma sessão usa duas conexões, uma para gestos e avisos e outra para a imagem, para que um quadro grande não atrase um clique. Se a rede não acompanha, quadros são descartados antes de codificar, em vez de formar fila. A qualidade automática segue a ida e volta medida durante a sessão, que é o número na barra.

| Alternativa | Por que não |
| --- | --- |
| WebRTC | Traria outra identidade, outra negociação e outro atravessador de rede ao lado dos que o Connect já tem |
| Codificador H.264 embutido | Gasta mais processador, e distribuí-lo envolve licença de patentes. O do sistema já vem licenciado |
| JPEG ou PNG por quadro | Muito mais dados para a mesma imagem |
| Código do RustDesk | A licença AGPL restringe o reuso. Nada dele foi copiado |

## Medições

MacBook M1, compilação de depuração, uma janela de teste do próprio protótipo, WKWebView no mesmo computador, 10 segundos por linha. A coluna de processador não inclui o processo do WebView. Não há rede nestes números.

| Configuração | Quadros por segundo | Processador (de um núcleo) | Mb/s | Captura até codificar, mediana e p95 | Captura até desenhar, mediana e p95 |
| --- | --- | --- | --- | --- | --- |
| 1080p, baixa latência | 57,6 | 14,7% | 11,91 | 7,5 e 7,8 ms | 10,4 e 11,2 ms |
| 1080p, sem baixa latência | 57,1 | 14,9% | 11,94 | 7,6 e 8,7 ms | 80,7 e 85,8 ms |
| 720p, baixa latência | 57,4 | 12,9% | 11,85 | 4,2 e 5,3 ms | 6,0 e 7,2 ms |

O modo de baixa latência decidiu a escolha: sem ele, o decodificador segura quadros e o atraso cresce oito vezes. O código que foi para o aplicativo repetiu o resultado da primeira linha: 57,7 quadros por segundo, 14,7% e 10,9 e 11,7 ms até desenhar.

## Limites conhecidos

- **Windows é experimental.** Os tipos são conferidos no Mac. O CI instala o serviço num Windows Server descartável, mostra a tela, bloqueia, digita a senha, desbloqueia e responde a um aviso de administrador, tudo pela sessão. Ele também sai da sessão e, só pela rede, usa o mouse e digita a senha na tela de login sem ninguém na frente. Ligar um computador desligado e entrar ainda não foi conferido. A captura comum, sem o serviço, só tem telas simuladas nos testes. Nada disso rodou num PC físico. A interface diz isso no computador que será visto. A permissão começa desligada, como nas demais.
- **Som não verificado.** A medição não produziu som, porque o macOS exclui o som do próprio aplicativo.
- Um aplicativo ou jogo em tela cheia pode cobrir o aviso. O atalho continua valendo.
- Conteúdo protegido, como filmes, pode aparecer preto.
- No Mac, a tela de entrada do sistema não aparece. O SYNC só responde depois do login. No Windows, isso depende da opção Tela de login e avisos do Windows.
- O SYNC não desbloqueia o computador sozinho: alguém digita a senha do Windows na sessão. O despertar é um pedido separado.
- `⌘` e `Ctrl` são trocados entre Mac e Windows, para copiar e colar funcionarem como de costume. "Teclas de jogo" envia cada tecla pela posição.

O que falta conferir em computadores reais está em [VALIDACAO.md](VALIDACAO.md), roteiros E1 a E5.
