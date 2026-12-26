# SYNC Motion System

O movimento faz parte da identidade do SYNC. Use-o para comunicar interação, mudança de estado e continuidade espacial. A interface padrão deve responder de forma perceptível a uma ação e preservar a relação do conteúdo com a navegação. Respeite acessibilidade, modo econômico e limitações técnicas documentadas. Toda ação deve permanecer utilizável com movimento reduzido. [Apple Human Interface Guidelines](https://developer.apple.com/design/human-interface-guidelines/motion) · [Fluent 2](https://fluent2.microsoft.design/motion/)

## Arquitetura

- `src/design-system/motion/motion.css` define tokens e keyframes. `MotionProvider.tsx` combina a preferência persistida, a mídia do sistema e a visibilidade da janela.
- `frameLoop.ts` é o agendador de Canvas, com um único `requestAnimationFrame` pendente. `visibility.ts` ignora respostas nativas obsoletas e preserva a visibilidade do documento se o IPC falhar.
- `useListMotion.ts` usa Web Animations API para reposicionar cartões já visíveis e identificados. O limite de 16 cartões restringe o trabalho por atualização. Se a API estiver indisponível, a lista renderiza normalmente e os estados CSS continuam operando.
- O SyncOrb é pintado por um único shader WebGL em `drawField.ts`. O cérebro da Memória também usa WebGL. CSS cuida das transições e microinterações. Foram avaliados os recursos de layout, presença e gestos da biblioteca Motion. Os casos atuais cabem nas APIs já usadas pelo projeto, com curvas CSS que aproximam uma mola. [Motion for React](https://motion.dev/docs/react) · [Animações de layout](https://motion.dev/docs/react-layout-animations) · [Gestos](https://motion.dev/docs/react-gestures)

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
| Completo | Prioriza a qualidade de partículas, filamentos, iluminação e rastros |
| Econômico | Reduz camadas de luz, resolução e cadência da esfera. Mantém o feedback e as transições importantes |
| Reduzido | Esfera estática. Elimina deslocamentos de tela, escalas de interação e movimento contínuo. Mantém feedback curto de cor e opacidade |

O valor efetivo respeita `prefers-reduced-motion` mesmo quando **Completo** foi escolhido. O CSS consulta a mídia desde o primeiro paint e o React acompanha mudanças em tempo de execução. A preferência continua em `sync.orb.motion`. O valor legado `system` passa a **Automático**, `reduced` continua como **Reduzido**, e `off` mantém a seleção antiga sem movimento até que o usuário escolha outro modo. Valores ausentes ou desconhecidos usam **Automático**.

## Padrões de componentes

- **Navegação**. Anime a entrada do conteúdo com direção ligada à ordem do dock. Os primeiros blocos do módulo entram em sequência de 35 ms, sem atraso em Reduzido. Fundo e dock permanecem montados. Apenas um módulo fica visível por vez e a transição pode ser interrompida sem fila. Use `Activity` do React para preservar os estados das páginas já abertas e liberar efeitos do módulo invisível. Restaure a rolagem ao voltar.
- **Dock e vidro**. Mantenha a geometria fixa. Use um único indicador móvel, iluminação de seleção, transformação curta do ícone e tooltip leve. Ao chegar, o indicador mostra um clarão curto, recriado por chave a cada troca e ausente em Reduzido. Teclado deve oferecer o mesmo feedback com foco visível.
- **Botões, controles e formulários**. Comece o feedback no pressionamento. Se um comando for assíncrono, mantenha o texto de carregamento e o resultado real. Use o indicador contínuo dos controles segmentados e o switch com `aria-checked`. Checkboxes continuam operáveis pelo teclado e usam a apresentação nativa em cores forçadas.
- **Modais e painéis**. Use `Dialog` e `DialogDismiss`. O diálogo nativo preserva foco, Escape e modalidade. Ao dispensar, a saída breve preserva conteúdo e fundo até o fechamento. Uma transição entre painéis dentro do mesmo diálogo deve manter o contexto e as confirmações existentes.
- **Memória**. Anime apenas a entrada de registros novos durante uma atualização. Use chaves estáveis para manter os anteriores e a posição horizontal na Timeline. Preserve Lista, seletor de data, detalhes e contagens reais.
- **Dispositivos, Biblioteca, Automações e Tutoriais**. Dispositivos sinalizam seleção com ícone, luz e conexão destacada. A Biblioteca transita capas, favoritos e reposicionamento dos cartões visíveis. As Automações animam expansão, switches, novas regras e estados produzidos pelo motor existente. Tutoriais trocam o conteúdo mantendo o menu estável.
- **Dispositivos**. A troca de computador anima só a entrada dos cartões com `surface-enter`. O destaque desenha a ligação deste computador com o escolhido. Pulsos percorrem o feixe só com comunicação confirmada pelo Connect. Sem confirmação, o traço fica tracejado e parado. Os pulsos param em Reduzido e com a janela oculta. Os botões redondos de ação usam deslocamento e pressionamento pelos tokens e mantêm o anel de foco no círculo. Os indicadores de estado são estáticos.
- **Esfera de sincronização da Visão Geral**. `fieldMotion.ts` define, com funções puras e testadas, uma batida a cada 6 s, a respiração da esfera (contrai antes, expande na batida) e o giro lento da casca. `drawField.ts` pinta tudo num único shader WebGL, calibrado pelo perfil radial e pelas cores do GIF de referência. A casca é uma elipse de vidro com filetes verticais de luz na frente e atrás, uma faixa central escura, um arco mais claro no alto à esquerda e polos que alternam de força. O canvas é desenhado em baixa resolução e recebe um desfoque CSS leve, o que reproduz o desfoque óptico do GIF. O ruído é amostrado em 3D, sem costura nem entalhe nos polos. O próprio shader escurece suavemente o fundo em volta da esfera. O modo Econômico usa menos camadas de ruído, resolução e cadência. O Reduzido mostra um quadro parado logo após a batida. Sem WebGL, um anel em CSS substitui o desenho.
- **Cabos da Visão Geral**. O `SyncOrb` informa a posição e o raio da esfera a cada desenho, e o mapa redesenha os cabos numa camada SVG só com atributos, sem renderizar o React. Cada cabo termina na borda elíptica da esfera e acompanha a respiração. Pacotes de luz percorrem o cabo só quando o Connect confirma comunicação. O cabo deste computador pulsa quando algum outro responde. Os pacotes param em Reduzido e com a janela oculta. A geometria usa medidas de layout e ignora as animações de entrada.
- **Fundo**. Azul-marinho com aurora fria em `transform` lento (46 s), granulação estática e linhas de fluxo em SVG. A deriva para em Reduzido e com a janela oculta.
- **Pendências do Connect**. A central "Aguardando você" entra acima do dock com `motion-dialog-in` e cada cartão com `surface-enter`. A barra de prazo diminui em `transform` linear a cada segundo e fica estática em Reduzido. O tempo aparece também em texto. O indicador do dock pulsa só fora de Reduzido e pausa com a janela oculta. Na tela de Dispositivos a central vira um atalho que rola até a seção do painel.
- **Arrastar e soltar**. O aviso cobre o conteúdo com `motion-dialog-in` só enquanto os arquivos estão sobre a janela e não recebe cliques. Ao soltar, um `Dialog` pergunta o computador. A lista muda só cor e borda. A barra de progresso mostra bytes reais e fica parada em pausa.
- **Central de comandos**. Abre com Ctrl+K no Windows, ⌘K no macOS ou pelo botão da barra superior, usando `Dialog`. O campo é um combobox com `aria-activedescendant`. As setas dão a volta na lista, Enter executa e Escape fecha. A opção ativa muda só cor e borda, com `--motion-instant`, o que vale também em Reduzido. A central reúne só ações seguras: navegar, abrir computadores e tutoriais, buscar jogos, ocultar dados sensíveis, enviar ou pausar a área de transferência quando ela está ligada e executar automações manuais, com confirmação se houver ação sensível. Despertar e acesso continuam nas telas próprias, com as confirmações delas.
- **Configuração inicial**. Um só `Dialog` com cinco passos. Cada passo entra com `surface-enter`, e o foco vai para o título dele. O progresso muda só de cor, e o texto "Passo 2 de 5" diz a mesma coisa. Os passos usam os componentes das telas de origem, com as mesmas confirmações.
- **Conexão pela internet**. O aceite usa um só `Dialog`, com o que o servidor recebe antes do botão. Os switches seguem o padrão com `aria-checked`, e o estado da rota muda só em texto, com `role="status"`.
- **Automações**. A sequência é o próprio editor: cada etapa abre no lugar com `motion-enter`, e só o chevron gira. Subir ou descer uma ação troca a posição sem animar, mantém o foco nela e anuncia a posição nova. A etapa em execução muda só cor e brilho do ponto. A pergunta de uma automação usa o cartão e a barra de prazo das Pendências e aparece em todas as telas. O resultado de um botão fica preso ao topo enquanto a lista rola.
- **Área de transferência**. A tela entra como os outros módulos, e os switches seguem o padrão com `aria-checked`. Uma cópia que chega ou sai atualiza as listas sem animação, para não chamar atenção para cada Ctrl+C. O conteúdo do histórico usa `SensitiveValue`, abre só depois do clique e volta a ficar oculto quando a janela perde o foco. O ponto da atividade muda só de cor, e o texto diz o mesmo resultado.
- **Armazenamento**. Durante a leitura, o andamento é só texto com `motion-loading`, porque o total ainda é desconhecido. A barra aparece na comparação, com bytes reais. No mapa, abrir uma pasta troca as áreas com `motion-feedback`, sem animar tamanho ou posição, e o foco segue para o conteúdo novo. A barra de escolha entra com `surface-enter` e fica à vista enquanto a lista rola. O ponto do gráfico de crescimento segue o ponteiro sem animação, e os números também ficam numa tabela.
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

O SyncOrb usa delta em milissegundos, limita saltos a 80 ms, dimensiona o buffer por escala e tamanho e para ao ficar oculto, fora do mapa ou reduzido. Ao ficar visível sem foco, baixa a cadência para 30 FPS e reduz a granulação. Em primeiro plano, os perfis miram 60, 45 e 30 FPS. A amostragem automática observa intervalos de callbacks e tempo de desenho. Os números são metas e observações locais. Eles variam conforme hardware, aceleração e WebView.

Use ResizeObserver e IntersectionObserver quando presentes. Redimensionamento da janela e rolagem dão suporte quando os observadores faltam. O Canvas indisponível ou com contexto perdido mantém um substituto visual leve. O React recebe mudanças de modo e visibilidade, enquanto cada frame é pintado diretamente no Canvas. Ao minimizar, os efeitos ambientais são suspensos. Os coletores, automações e demais serviços nativos seguem o ciclo de vida próprio.

Nas verificações locais com IPC simulado, o modo Econômico desenhou 117 partículas a aproximadamente 30 FPS no WKWebView do macOS Apple Silicon e no Chromium. A duração observada da função de pintura ficou abaixo de 1 ms nessas amostras. CPU, GPU, bateria e desempenho do WebView2 instalado ainda precisam ser medidos.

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

1. Em **Configurações**, confira o modo **Automático**. Com a redução do sistema inativa, deixe a Visão Geral aberta por alguns segundos e verifique a respiração da esfera e a alternância de brilho dos polos. Abra **Diagnóstico de movimento** e registre a amostra.
2. Minimize pela janela e pela bandeja. Restaure pela barra de tarefas ou dock e pela bandeja. Troque de aplicativo, suspenda e retome. O movimento volta sem salto de fase e o Histórico registra atividades elegíveis de teste se o coletor correspondente estiver autorizado.
3. Redimensione, maximize e mova entre telas com escalas diferentes, se houver. Confira que a esfera mantém definição e movimento. No modo **Econômico**, o relatório deve mostrar menos camadas de luz mantendo o loop em execução.
4. Alterne rapidamente pelo dock, incluindo o retorno à Visão Geral. Procure foco visível, brilho, pressionamento, indicador móvel e ausência de páginas sobrepostas ou flashes. Navegue por Tab/Enter/Escape, acione switches e segmentados, abra e feche Preferências do Memory e confirme que um filtro ou formulário em edição permanece ao voltar.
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
