# Sync System

O Sync System é um painel de desktop para conectar computadores, despertar o PC gamer pela rede e abrir jogos. A **Visão Geral** mostra este computador e os destinos cadastrados ao redor do SyncOrb. A **Biblioteca** reúne os jogos instalados de várias plataformas, neste e nos seus outros computadores. O aplicativo usa React, TypeScript e Tauri 2/Rust.

## Instalar ou atualizar no Windows

Baixe o instalador `x64-setup.exe` na [release mais recente do Sync System](https://github.com/vitorBud/sync-system/releases/latest). Execute o arquivo e abra o **Sync System** pelo menu Iniciar. Na primeira abertura, escolha o tipo deste computador na **Visão Geral**. Use **Alterar dispositivo** se quiser trocar depois.

A partir da versão 0.1.1, o Sync confere novas versões ao abrir e a cada 30 minutos enquanto estiver rodando. Você também pode usar **Verificar atualizações** no rodapé. Quando houver uma nova versão, **Atualizar agora** baixa e instala o pacote.

## Instalar no Mac com Apple Silicon

Baixe o arquivo `aarch64.dmg` na [release mais recente do Sync System](https://github.com/vitorBud/sync-system/releases/latest). Abra o arquivo, arraste **Sync System** para **Aplicativos** e abra o app dessa pasta. Na Visão Geral, selecione **Mac** para identificar seu computador.

A prévia para Mac M1 ou posterior usa assinatura ad hoc. Se o macOS pedir confirmação na primeira abertura, use **Ajustes do Sistema → Privacidade e Segurança → Abrir Mesmo Assim** após conferir que o arquivo veio da release oficial. [Guia de abertura da Apple](https://support.apple.com/pt-br/guide/mac-help/mh40616/mac)

## Executar

Pré-requisitos Windows: Node.js 22.18+ (testes usam execução de TypeScript do Node), Rust stable MSVC, Visual Studio Build Tools com C++/Windows SDK e WebView2. Veja os [pré-requisitos do Tauri](https://v2.tauri.app/start/prerequisites/).

~~~powershell
npm ci
npm run desktop
~~~

Para ver apenas a interface: npm run dev e http://127.0.0.1:1420. A prévia do navegador não executa ações de sistema. Não execute esse servidor junto com npm run desktop, que inicia o frontend automaticamente.

Se o Cargo não for encontrado após instalar Rust, reabra o VS Code para atualizar o PATH.

## Painel principal

- **Visão Geral** mostra os dispositivos em mapa ou lista. Selecione este computador para ver sua identificação ou um cadastro para conectar pelo RustDesk, editar ou remover. Os controles de Wake-on-LAN ficam em **Dispositivos**.
- **Dispositivos** reúne acesso remoto, Wake-on-LAN e desligamento do computador local com confirmação.
- **Biblioteca** encontra jogos da Steam, Epic Games, Xbox, GOG, Ubisoft Connect, EA App e Battle.net, mostra em qual computador cada um está e leva até o acesso remoto. Horas da Steam e medição de tempo são opcionais. Veja [docs/games.md](docs/games.md).
- **Automações** executa sequências por horário, programa, computador, rede, arquivo novo ou transferência, com autorização para as ações sensíveis. Veja [docs/automations.md](docs/automations.md).
- **Área de transferência** envia textos, links e imagens entre computadores pareados, por pedido ou automaticamente. Começa desligada. Veja [docs/clipboard.md](docs/clipboard.md).
- **Armazenamento** procura o que pode ser apagado em cada HD e SSD, mostra o que ocupa espaço nas pastas autorizadas e manda para a Lixeira só o que você confirmar. Veja [docs/storage.md](docs/storage.md).
- **Workspace** mostra onde você parou num projeto, reabre a sessão e mantém a pasta igual entre computadores, se você ligar. Chaves, senhas e `.env` ficam de fora. Veja [docs/workspace.md](docs/workspace.md).
- Use o menu lateral para alternar entre **Visão Geral**, **Dispositivos**, **Área de transferência**, **Workspace**, **Memória**, **Armazenamento**, **Biblioteca de jogos**, **Automações**, **Tutoriais** e **Configurações**. Em **Configurações**, você encontra a versão instalada e as atualizações da versão distribuída.
- Em **Configurações → Movimento da esfera**, escolha acompanhar o sistema, reduzir o movimento ou usar a esfera parada. A preferência do sistema por movimento reduzido tem prioridade.
- A janela começa em 1160 × 760, com mínimo de 760 × 540. No macOS, os cantos e os botões à esquerda usam a moldura do sistema. No Windows, a janela restaurada usa recorte com transparência. Ao sair normalmente, o Sync guarda o tamanho e a posição da janela no modo restaurado. A bandeja oferece Mostrar, Minimizar e Sair. O botão vermelho do macOS e o Alt+F4 do Windows minimizam: o Connect, a Memória e as automações continuam. Para encerrar, use **Sair** na barra superior ou na bandeja, ou ⌘Q no macOS.

## Configurar a rede

Em **Dispositivos → Configurar despertar**, salve o MAC e o broadcast do PC gamer. Se houver dados antigos de Wake-on-LAN salvos no navegador, o formulário os oferece como preenchimento inicial.

Para ligar o gamer desligado, o comando precisa partir de outro equipamento ativo. BIOS, placa de rede e modo de energia precisam aceitar Wake-on-LAN.

### SYNC Anywhere em desenvolvimento

Em **Dispositivos → SYNC Connect**, configure uma rota IPv4 privada para computadores já pareados. A busca do Memory e as transferências autorizadas usam essa rota quando a LAN estiver indisponível. Um computador ligado na rede doméstica pode operar como SYNC Bridge para enviar o despertar ao PC Gamer. Sem VPN, os computadores pareados também podem se falar pela internet, com um servidor de passagem seu, e isso começa desligado ([como funciona e o que o servidor vê](docs/internet.md)). [Configuração no PC, MacBook e teste pelo hotspot](docs/anywhere.md) · [Changelog](CHANGELOG.md)

Em **Dispositivos → Computadores cadastrados**, o diagnóstico mostra a última comunicação confirmada, as condições para abrir o RustDesk e a situação do Wake-on-LAN. A abertura do RustDesk pode ser solicitada fora da rede doméstica. Para despertar o PC remotamente, um equipamento ou roteador autorizado precisa enviar o pacote dentro da rede doméstica. [Conectividade fora da rede](docs/connect.md#conectividade-fora-da-rede)

## Arquitetura

Consulte [núcleo de dispositivos e ações](docs/architecture.md).

O frontend apresenta o catálogo e solicita ações ao núcleo. O RustDesk abre e autentica as conexões de acesso remoto.

O SYNC Memory usa um banco SQLite local por instalação. Abra **Memória** no menu para consultar a Timeline ou a Lista. Em **Privacidade**, você pode autorizar separadamente o uso de aplicativos, as atividades de arquivos e os novos arquivos em Downloads. Para arquivos e Downloads, selecione as pastas que o SYNC pode observar. Consulte os requisitos e o roteiro de testes na [documentação do Memory](docs/memory.md).

## Verificação

~~~powershell
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
~~~

No Mac, `sh scripts/check-windows.sh` e `sh scripts/check-linux.sh` conferem os tipos para os outros sistemas, sem executar nada. Metas e medições estão em [docs/performance.md](docs/performance.md), o modelo de ameaças em [docs/security.md](docs/security.md) e as traduções em [docs/i18n.md](docs/i18n.md).

## Publicar uma versão

Atualize o número da versão em `package.json`, `src-tauri/Cargo.toml` e `src-tauri/tauri.conf.json`, mantenha os lockfiles atualizados e faça o commit. Envie uma tag que corresponda à versão do app, como `v0.1.3`. O `CHANGELOG.md` precisa ter uma seção para essa versão, porque ela vira as notas mostradas no aplicativo. O GitHub Actions testa e publica juntos os instaladores para Windows x64 e Apple Silicon e o manifesto de atualização. A assinatura do atualizador usa os segredos `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` do repositório.

## Limites do protótipo

Os pacotes de atualização têm assinatura do Tauri. A assinatura de editor do Windows e a notarização da Apple são processos distintos. O desligamento local e a detecção da maioria das plataformas de jogos são voltados ao Windows. No Mac, a Biblioteca encontra a Steam e os aplicativos de jogos. Não há versão para Linux ou SteamOS. A avaliação está em [docs/linux.md](docs/linux.md).

## Tutoriais no aplicativo

Abra **Tutoriais** para ver **Conectar meus computadores** e **Adicionar meus jogos**. Você também encontra os dois atalhos em Dispositivos e na Biblioteca de jogos.

### Acesso remoto

**Pelo próprio SYNC (em desenvolvimento).** Com os computadores pareados, ligue "Ver esta tela" no que será visto e use **Ver a tela** no outro. Cada pedido espera um aceite, e o computador visto pode encerrar na hora. Mostrar a tela de um Windows ainda é experimental. Veja [docs/remote.md](docs/remote.md).

**Pelo RustDesk.** Em **Dispositivos → Acesso remoto**, instale o [RustDesk](https://rustdesk.com/docs/en/client/) em cada computador que quiser acessar ou usar para conectar. Em cada instalação do Sync, clique em **Adicionar computador** e cadastre um nome de exibição e o ID do RustDesk do outro aparelho. O botão de olho permite consultar o ID local. **Conectar** encaminha a solicitação ao RustDesk, onde você vê o estado e confirma a autenticação configurada no destino.

No MacBook M1, coloque o RustDesk em Aplicativos e autorize Gravação da Tela e Acessibilidade para receber conexões. O [guia do macOS](https://rustdesk.com/docs/en/client/mac/) descreve as permissões.
