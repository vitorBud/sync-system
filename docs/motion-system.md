# SYNC Motion System

O movimento faz parte da identidade do SYNC. Use-o para comunicar interação, mudança de estado e continuidade espacial. A interface padrão deve responder de forma perceptível a uma ação e preservar a relação do conteúdo com a navegação. Respeite acessibilidade, modo econômico e limitações técnicas documentadas. Toda ação deve permanecer utilizável com movimento reduzido. [Apple Human Interface Guidelines](https://developer.apple.com/design/human-interface-guidelines/motion) · [Fluent 2](https://fluent2.microsoft.design/motion/)

## Arquitetura

- `src/design-system/motion/motion.css` define tokens e keyframes. `MotionProvider.tsx` combina a preferência persistida, a mídia do sistema e a visibilidade da janela.
- `frameLoop.ts` é o agendador de Canvas, com um único `requestAnimationFrame` pendente. `visibility.ts` ignora respostas nativas obsoletas e preserva a visibilidade do documento se o IPC falhar.
- `useListMotion.ts` usa Web Animations API para reposicionar cartões já visíveis e identificados. O limite de 16 cartões restringe o trabalho por atualização. Se a API estiver indisponível, a lista renderiza normalmente e os estados CSS continuam operando.
- O SyncOrb desenha uma malha em Canvas 2D: `mesh.ts` tem a geometria e o tempo, em funções puras e testadas, e `SyncOrb.tsx`, o desenho. O cérebro da Memória usa WebGL. CSS cuida das transições e microinterações. Foram avaliados os recursos de layout, presença e gestos da biblioteca Motion. Os casos atuais cabem nas APIs já usadas pelo projeto, com curvas CSS que aproximam uma mola. [Motion for React](https://motion.dev/docs/react) · [Animações de layout](https://motion.dev/docs/react-layout-animations) · [Gestos](https://motion.dev/docs/react-gestures)

## Cor, superfície e forma

Os valores ficam em `src/styles/tokens.css`. Uma tela nova usa os tokens, sem cores próprias.

- **Laranja é a pessoa agindo**: botão principal, seleção, foco e este computador. Use um só botão laranja por grupo de ações. Os outros são neutros.
- **Azul e violeta são dados e conexão**: comunicação confirmada, gráficos, switches ligados e funções entre computadores. Os dois tons são próximos para quem não distingue bem as cores, então nunca separam estados sozinhos: mude também forma, traço, ícone ou texto.
- **Vermelho é risco ou falha**, sempre com texto. O verde fica nos pontos de estado positivo, também com texto.
- Texto branco vai sobre `--color-accent-fill`, que tem contraste de 4,7 para 1. `--color-accent` é mais claro e serve para traços, ícones e links sobre fundo escuro.
- A elevação vem de superfícies mais claras, e não de sombra. Os cantos são pequenos (`--radius-*`). Só switches, trilhos e marcadores usam `--radius-round`.
- As telas respondem à largura do conteúdo com `@container content`, e não à da janela, porque o menu lateral muda de tamanho.

## Tokens

| Token | Padrão | Uso |
| --- | --- | --- |
| `--motion-instant` | 95 ms | Pressionamento e feedback imediato |
| `--motion-fast-duration` | 155 ms | Hover, luz e borda |
| `--motion-normal` | 230 ms | Mudança de estado, lista e painel pequeno |
| `--motion-slow` | 350 ms | Navegação entre módulos |
| `--motion-spatial` | 540 ms | Transição espacial especial quando o contexto pedir |
| `--motion-dismiss` | 155 ms | Saída de modal |
| `--ease-enter`, `--ease-exit`, `--ease-standard` | Curvas cúbicas | Entrada rápida, saída curta e transição de estado |
| `--spring-subtle`, `--spring-interactive`, `--spring-spatial` | Curvas cúbicas com retorno leve | Indicadores, liberação do pressionamento e transição espacial |
| `--motion-distance`, `--motion-page-distance`, `--motion-press-scale`, `--motion-hover-scale` | 5 px, 11 px, 0,955 e 1,075 | Intensidade de deslocamento e escala |

`--motion-fast` e `--motion-slide` combinam duração e curva para uso em `transition`. Prefira `transform` e `opacity` para mover ou revelar. Luz, borda e preenchimento podem variar em interações breves. Preserve o vidro e evite animar blur, dimensões e sombras grandes continuamente.

## Preferências

| Modo | Comportamento |
| --- | --- |
| Automático | Começa com a qualidade completa e simplifica a esfera após duas amostras lentas consecutivas, mantendo o movimento |
| Completo | Prioriza a definição da esfera e do cérebro da Memória |
| Econômico | Reduz fios, resolução e cadência da esfera. Mantém o feedback e as transições importantes |
| Reduzido | Esfera estática. Elimina deslocamentos de tela, escalas de interação e movimento contínuo. Mantém feedback curto de cor e opacidade |

O valor efetivo respeita `prefers-reduced-motion` mesmo quando **Completo** foi escolhido. O CSS consulta a mídia desde o primeiro paint e o React acompanha mudanças em tempo de execução. A preferência continua em `sync.orb.motion`. O valor legado `system` passa a **Automático**, `reduced` continua como **Reduzido**, e `off` mantém a seleção antiga sem movimento até que o usuário escolha outro modo. Valores ausentes ou desconhecidos usam **Automático**.

### Descanso

Depois de 20 segundos sem mouse, teclado ou rolagem, os efeitos de ambiente desaceleram e param: esfera, brilho de fundo e pulsos. Voltam na primeira interação. Indicadores de carregamento e de estado nunca param, e o modo **Completo** mantém o movimento. Um efeito novo de ambiente deve seguir a mesma regra, por `src/design-system/motion/rest.ts`.

## Padrões de componentes

- **Navegação**. Anime a entrada do conteúdo com direção ligada à ordem do menu. Os primeiros blocos do módulo entram em sequência de 35 ms, sem atraso em Reduzido. Fundo e menu permanecem montados. Apenas um módulo fica visível por vez e a transição pode ser interrompida sem fila. Use `Activity` do React para preservar os estados das páginas já abertas e liberar efeitos do módulo invisível. Restaure a rolagem ao voltar.
- **Menu lateral**. Mantenha a geometria fixa. Um único marcador móvel, com um filete laranja à esquerda, desliza até o item escolhido. O ícone muda de cor e responde ao pressionamento. Em janelas de até 940 px, o menu vira uma coluna de ícones com tooltip, e os títulos dos grupos viram linhas. A ordem dos itens é a mesma nas duas formas. No alto contraste do sistema, a seleção vira contorno. Teclado deve oferecer o mesmo feedback com foco visível.
- **Botões, controles e formulários**. Comece o feedback no pressionamento. Se um comando for assíncrono, mantenha o texto de carregamento e o resultado real. Use o indicador contínuo dos controles segmentados e o switch com `aria-checked`. Checkboxes continuam operáveis pelo teclado e usam a apresentação nativa em cores forçadas.
- **Modais e painéis**. Use `Dialog` e `DialogDismiss`. O diálogo nativo preserva foco, Escape e modalidade. Ao dispensar, a saída breve preserva conteúdo e fundo até o fechamento. Uma transição entre painéis dentro do mesmo diálogo deve manter o contexto e as confirmações existentes.
- **Memória**. Anime apenas a entrada de registros novos durante uma atualização. Use chaves estáveis para manter os anteriores e a posição horizontal na Timeline. Na Timeline, a roda do mouse anda para o lado sem animação própria: para baixo, a página termina antes, e para cima a Timeline volta antes. Preserve Lista, seletor de data, detalhes e contagens reais.
- **Dispositivos, Biblioteca, Automações e Tutoriais**. Dispositivos sinalizam seleção com ícone, luz e conexão destacada. A Biblioteca transita capas, favoritos e reposicionamento dos cartões visíveis. As Automações animam expansão, switches, novas regras e estados produzidos pelo motor existente. Tutoriais trocam o conteúdo mantendo o menu estável.
- **Dispositivos**. A troca de computador anima só a entrada dos cartões com `surface-enter`. O destaque desenha a ligação deste computador com o escolhido. Pulsos percorrem o feixe só com comunicação confirmada pelo Connect. Sem confirmação, o traço fica tracejado e parado. Os pulsos param em Reduzido e com a janela oculta. Os botões redondos de ação usam deslocamento e pressionamento pelos tokens e mantêm o anel de foco no círculo. Os indicadores de estado são estáticos.
- **Esfera da Visão Geral**. Representa este computador. É uma malha geodésica que gira devagar e se desfaz em fios soltos no alto. `mesh.ts` garante, com teste, que nenhum ponto sai do canvas em nenhum instante. O desenho junta os fios em cinco faixas de profundidade, para custar poucos traçados por quadro. O modo Econômico usa menos fios, resolução e cadência. O Reduzido mostra sempre o mesmo quadro. O estado do computador nunca depende da esfera: nome e estado são texto.
- **Constelação da Visão Geral**. `constellation.ts` calcula, com funções puras e testadas, onde fica cada item: os módulos à esquerda e os computadores à direita. O mapa só mostra dados reais. O anel azul e a linha cheia aparecem com comunicação confirmada pelo Connect. Sem ela, a linha é tracejada e parada. Os satélites violeta são funções ligadas entre os dois computadores, e a mesma lista aparece em texto ao selecionar. A luz que percorre a linha para em Reduzido e com a janela oculta. Quando não cabem todos, o mapa avisa e leva à Lista. A poeira do fundo é fixa e não representa nada.
- **Fundo**. Grafite com um brilho de brasa no alto, em `transform` lento (46 s), e granulação estática. A deriva para em Reduzido e com a janela oculta.
- **Pendências do Connect**. A central "Aguardando você" entra no canto do conteúdo com `motion-dialog-in` e cada cartão com `surface-enter`. A barra de prazo diminui em `transform` linear a cada segundo e fica estática em Reduzido. O tempo aparece também em texto. O indicador do menu pulsa só fora de Reduzido e pausa com a janela oculta. Na tela de Dispositivos a central vira um atalho que rola até a seção do painel.
- **Arrastar e soltar**. O aviso cobre o conteúdo com `motion-dialog-in` só enquanto os arquivos estão sobre a janela e não recebe cliques. Ao soltar, um `Dialog` pergunta o computador. A lista muda só cor e borda. A barra de progresso mostra bytes reais e fica parada em pausa.
- **Central de comandos**. Abre com Ctrl+K no Windows, ⌘K no macOS ou pelo botão do menu lateral, usando `Dialog`. O campo é um combobox com `aria-activedescendant`. As setas dão a volta na lista, Enter executa e Escape fecha. A opção ativa muda só cor e borda, com `--motion-instant`, o que vale também em Reduzido. A central reúne só ações seguras: navegar, abrir computadores e tutoriais, buscar jogos, ocultar dados sensíveis, enviar ou pausar a área de transferência quando ela está ligada e executar automações manuais, com confirmação se houver ação sensível. Despertar e acesso continuam nas telas próprias, com as confirmações delas.
- **Configuração inicial**. Um só `Dialog` com cinco passos. Cada passo entra com `surface-enter`, e o foco vai para o título dele. O progresso muda só de cor, e o texto "Passo 2 de 5" diz a mesma coisa. Os passos usam os componentes das telas de origem, com as mesmas confirmações.
- **Conexão pela internet**. O aceite usa um só `Dialog`, com o que o servidor recebe antes do botão. Os switches seguem o padrão com `aria-checked`, e o estado da rota muda só em texto, com `role="status"`.
- **Automações**. A sequência é o próprio editor: cada etapa abre no lugar com `motion-enter`, e só o chevron gira. Subir ou descer uma ação troca a posição sem animar, mantém o foco nela e anuncia a posição nova. A etapa em execução muda só cor e brilho do ponto. A pergunta de uma automação usa o cartão e a barra de prazo das Pendências e aparece em todas as telas. O resultado de um botão fica preso ao topo enquanto a lista rola.
- **Área de transferência**. A tela entra como os outros módulos, e os switches seguem o padrão com `aria-checked`. Uma cópia que chega ou sai atualiza as listas sem animação, para não chamar atenção para cada Ctrl+C. O conteúdo do histórico usa `SensitiveValue`, abre só depois do clique e volta a ficar oculto quando a janela perde o foco. O ponto da atividade muda só de cor, e o texto diz o mesmo resultado.
- **Armazenamento**. Durante a leitura, o andamento é só texto com `motion-loading`, porque o total ainda é desconhecido. A barra aparece na comparação, com bytes reais. No mapa, abrir uma pasta troca as áreas com `motion-feedback`, sem animar tamanho ou posição, e o foco segue para o conteúdo novo. Na procura por disco, cada disco troca o próprio resultado quando termina, sem animar a lista. A barra de escolha entra com `surface-enter` e fica à vista enquanto a lista rola. O ponto do gráfico de crescimento segue o ponteiro sem animação, e os números também ficam numa tabela.
- **Workspace**. O projeto escolhido entra com `surface-enter`, e **Ver projeto** leva a rolagem e o foco até o título, sem animar a rolagem. O estado de cada computador é um texto com um marcador que muda também de forma: cheio, anel ou quadrado. A barra mostra bytes reais e só existe durante uma cópia. "Trazer de volta" e "Manter os arquivos" são os botões laranja das decisões, porque não perdem nada. As opções de divisão usam a lista de Arrastar e soltar. O resultado de um botão fica preso ao topo com a página rolada, e um erro dentro de um diálogo aparece nele. A faixa da Visão Geral entra com `surface-enter` e só existe quando outro computador mostrou um projeto.
- **Biblioteca de jogos**. As abas usam o segmento compartilhado, e a lista reordena com `useListMotion`, no máximo 120 jogos por vez. No percurso até outro computador, cada fase tem um marcador que muda de forma e um texto: cheio para confirmado, anel azul para enviado, quadrado para sem confirmação e tracejado para o que não aconteceu. Um despertar enviado nunca recebe o marcador de confirmado. Só a fase em andamento usa `motion-loading`, sem barra, porque o tempo é desconhecido. O percurso continua com o diálogo fechado, e uma faixa na Biblioteca leva de volta a ele. As barras do Resumo não têm animação e só aparecem com dois itens ou mais. Horas da Steam e tempo medido usam bordas diferentes, contínua e tracejada, além do nome.
- **Assistente**. O texto da resposta aparece conforme chega, sem animação própria, e a conversa só acompanha o fim se a pessoa já estiver nele. O cartão de confirmação entra com `motion-enter`. A barra de prazo segue a das Pendências, com o tempo também em texto, e fica estática em Reduzido. "Pensando…" e o nome da consulta usam `motion-loading`.
- **Rolagem**. Só `.app-content` e as áreas internas rolam, com `overscroll-behavior: contain`. O documento fica fixo, sem efeito elástico que revele o fundo transparente da janela nativa. As bordas do conteúdo esmaecem por máscara, sem animação.
- **Sessão remota**. A tela de `RemoteScreen` só aparece e some com `motion-backdrop-in`; a imagem nunca é animada. Em tela cheia, a barra desliza com `--motion-slide` e volta com o ponteiro ou o foco. O aviso do computador controlado pulsa em opacidade e fica fixo com movimento reduzido.
- **Carregamento e feedback**. Use `motion-loading` para espera real e `motion-skeleton` para conteúdo inicialmente indisponível. Mantenha mensagens de erro, sucesso e progresso perceptíveis sem depender de animação ou cor.

```tsx
<button className="ui-button" type="button" onClick={save} disabled={saving}>
  {saving ? 'Salvando…' : 'Salvar'}
</button>
{saving && <p className="motion-loading" role="status">Salvando alterações…</p>}
```

```css
.example-indicator {
  transition: transform var(--motion-slide), background-color var(--motion-fast);
}
```

O Motion Lab separado foi avaliado. O painel de diagnóstico e a validação nos componentes reais atendem esta etapa, com a vantagem de exercitar os fluxos e o WebView efetivamente usados.

## Multiplataforma e desempenho

O Tauri usa WebView2 no Windows, WKWebView no macOS e WebKitGTK no Linux. Use transformações e animações CSS estáveis, verifique APIs opcionais e mantenha o fallback funcional. A matriz de aprovação atual cobre Windows x64 e macOS Apple Silicon. [Versões de WebView no Tauri](https://v2.tauri.app/reference/webview-versions/)

O SyncOrb usa delta em milissegundos, limita saltos a 80 ms, dimensiona o buffer por escala e tamanho e para ao ficar oculto, fora do mapa ou reduzido. Ao ficar visível sem foco, baixa a cadência para 24 FPS. Em primeiro plano, os perfis miram 45, 30 e 24 FPS. A amostragem automática observa intervalos de callbacks e tempo de desenho. Os números são metas e observações locais. Eles variam conforme hardware, aceleração e WebView.

Use ResizeObserver e IntersectionObserver quando presentes. Redimensionamento da janela e rolagem dão suporte quando os observadores faltam. O Canvas indisponível ou com contexto perdido mantém um substituto visual leve. O React recebe mudanças de modo e visibilidade, enquanto cada frame é pintado diretamente no Canvas. Ao minimizar, os efeitos ambientais são suspensos. Os coletores, automações e demais serviços nativos seguem o ciclo de vida próprio.

Na verificação local com IPC simulado, no Chromium, cada quadro da esfera levou cerca de 0,3 ms para ser desenhado, com 1.470 fios. WKWebView, WebView2, CPU, GPU e bateria ainda precisam ser medidos com esta interface.

### Diagnóstico da versão anterior

- O SyncOrb exigia confirmação de foco nativo para iniciar. As consultas de foco e minimização estavam juntas e qualquer rejeição gravava foco falso. Perder foco também cancelava o loop. A retomada ficava condicionada a uma nova notificação bem-sucedida.
- A inicialização esperava o primeiro IntersectionObserver e criava ambos os observadores sem fallback. Um atraso deixava a esfera parada até a notificação. Uma API indisponível podia interromper a inicialização.
- As preferências legadas afetavam a interface inteira, embora o controle se chamasse **Movimento da esfera**. `off` e a mídia de redução do sistema zeravam as durações da interface. O modo anterior também excluía a entrada da Visão Geral da regra de mudança de tela.
- Nenhum teste local confirmou qual condição ocorreu no Windows relatado. Redução do sistema, preferência persistida, ciclo de visibilidade, runtime e aceleração precisam ser conferidos naquele computador. A configuração Tauri não aplicava um bloqueio de motion por plataforma.

Em **Configurações → Diagnóstico de movimento**, atualize a amostra após visitar a Visão Geral. O relatório mostra o modo escolhido, o modo efetivo, a mídia do sistema, a visibilidade, o estado do Canvas, os observadores e uma estimativa real de cadência e custo do desenho. Os campos de motor e versão vêm dos sinais declarados pelo runtime. O FPS mostrado é o de desenhos do Canvas, e o tempo de desenho mede a função de pintura, sem medir o custo total da GPU. O relatório fica local.

## Validação e critérios de aprovação

Execute na raiz do projeto.

| Comando | Resultado esperado |
| --- | --- |
| `npm test` | Testes de preferências, visibilidade, cadência e contratos existentes passam |
| `npm run dev` | Prévia Vite abre com animações, redução de movimento e transições |
| `npm run build` | TypeScript e bundle de produção passam |
| `npm run desktop` | Checkout local abre no WebView nativo. Encerre a instância instalada pelo menu da bandeja antes de abrir |

### Windows x64 e macOS Apple Silicon

1. Em **Configurações**, confira o modo **Automático**. Com a redução do sistema inativa, deixe a Visão Geral aberta por alguns segundos e verifique o giro lento da esfera e os fios do alto. Abra **Diagnóstico de movimento** e registre a amostra.
2. Minimize pela janela e pela bandeja. Restaure pela barra de tarefas ou pelo Dock do macOS e pela bandeja. Troque de aplicativo, suspenda e retome. O movimento volta sem salto de fase e o Histórico registra atividades elegíveis de teste se o coletor correspondente estiver autorizado.
3. Redimensione, maximize e mova entre telas com escalas diferentes, se houver. Confira que a esfera mantém definição e movimento. No modo **Econômico**, o relatório deve mostrar menos fios mantendo o loop em execução.
4. Alterne rapidamente pelo menu lateral, incluindo o retorno à Visão Geral. Procure foco visível, brilho, pressionamento, indicador móvel e ausência de páginas sobrepostas ou flashes. Navegue por Tab/Enter/Escape, acione switches e segmentados, abra e feche Preferências do Memory e confirme que um filtro ou formulário em edição permanece ao voltar.
5. Ative a redução do sistema mantendo **Completo** selecionado. Confira **Reduzido** como modo efetivo, esfera estática, ausência de deslocamento e operação normal. No Windows 11 a opção fica em **Configurações → Acessibilidade → Efeitos visuais → Efeitos de animação**. No Mac fica em **Ajustes do Sistema → Acessibilidade → Tela → Reduzir movimento**. Restaure a preferência de conforto desejada ao final. [Microsoft](https://support.microsoft.com/en-us/accessibility/windows/make-it-easier-to-focus-on-tasks) · [Apple](https://developer.apple.com/design/human-interface-guidelines/motion)
6. Repita na versão de produção quando esta revisão for publicada e instalada pelo atualizador. Se a esfera congelar com movimento habilitado, copie o diagnóstico após abrir a Visão Geral e informe a versão do SYNC, o modo, o passo de reprodução e a versão do WebView2 ou macOS.

A aprovação requer movimento e feedback consistentes nas duas plataformas, respeito à acessibilidade, retomada após minimizar, preservação de foco e dados e funcionamento dos serviços em segundo plano. O navegador, o harness WKWebView e os testes de lógica fornecem evidências complementares à aprovação da instalação nativa.

## Checklist para novos módulos

- [ ] Cada interação comunica início, alteração e resultado reais.
- [ ] Durações, curvas e intensidades vêm dos tokens compartilhados.
- [ ] Entrada e saída preservam foco, estado, leitura e posição de rolagem.
- [ ] Cliques rápidos podem interromper a animação. O resultado já está disponível para interação.
- [ ] Modos Econômico e Reduzido preservam todos os controles e mensagens.
- [ ] Efeitos contínuos suspendem fora da área visível e liberam recursos no desmontar.
- [ ] Tecnologia opcional possui fallback e a validação diferencia navegador, WebView nativo e instalação.
