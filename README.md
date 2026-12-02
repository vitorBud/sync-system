# Sync System

O Sync System é um painel de desktop para conectar computadores, despertar o PC gamer pela rede e abrir jogos. A **Visão Geral** mostra o PC gamer no centro do mapa e os computadores cadastrados ao redor. A **Biblioteca** reúne os jogos instalados da Steam, Epic Games e Xbox, com capas, favoritos e atalhos manuais. O aplicativo usa React, TypeScript e Tauri 2/Rust.

## Executar

Pré-requisitos Windows: Node.js 22.18+ (testes usam execução de TypeScript do Node), Rust stable MSVC, Visual Studio Build Tools com C++/Windows SDK e WebView2. Veja os [pré-requisitos do Tauri](https://v2.tauri.app/start/prerequisites/).

~~~powershell
npm ci
npm run desktop
~~~

Para ver apenas a interface: npm run dev e http://127.0.0.1:1420. A prévia do navegador não executa ações de sistema. Não execute esse servidor junto com npm run desktop, que inicia o frontend automaticamente.

Se o Cargo não for encontrado após instalar Rust, reabra o VS Code para atualizar o PATH.

## Instalar em outro Windows

Abra o instalador `Sync System_0.1.0_x64-setup.exe` e depois procure **Sync System** no menu Iniciar. Para gerar o instalador a partir do código no PC de desenvolvimento, execute:

~~~powershell
npm ci
npm run tauri -- build --bundles nsis
~~~

O instalador fica em `src-tauri/target/release/bundle/nsis/`. Instale o RustDesk nas duas máquinas para testar o acesso remoto. Os tutoriais ficam dentro do Sync em **Tutoriais**.

## Painel principal

- **Visão Geral** mostra o mapa do setup e os atalhos para a Biblioteca e os controles de energia.
- **Dispositivos** reúne acesso remoto, Wake-on-LAN e desligamento do computador local com confirmação.
- **Biblioteca** detecta jogos instalados e aceita jogos avulsos e pastas.
- **Automações** permite abrir jogos e configurar ações por horário, inicialização ou atividade de jogo.
- A janela abre no tamanho do painel. O botão Minimizar recolhe a janela para a barra de tarefas do Windows. A bandeja oferece Mostrar, Minimizar e Sair.

## Configurar a rede

Em **Dispositivos → Configurar despertar**, salve o MAC e o broadcast do PC gamer. Se houver dados antigos de Wake-on-LAN salvos no navegador, o formulário os oferece como preenchimento inicial.

Para ligar o gamer desligado, o comando precisa partir de outro equipamento ativo. BIOS, placa de rede e modo de energia precisam aceitar Wake-on-LAN.

## Arquitetura

Consulte [núcleo de dispositivos e ações](docs/architecture.md).

O frontend apresenta o catálogo e solicita ações ao núcleo. O RustDesk abre e autentica as conexões de acesso remoto.

## Verificação

~~~powershell
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
~~~

## Limites do protótipo

O instalador de teste para Windows ainda está sem assinatura. O Sync para macOS precisa de validação em um Mac.

## Tutoriais no aplicativo

Abra **Tutoriais** para ver **Conectar meus computadores** e **Adicionar meus jogos**. Você também encontra os dois atalhos em Dispositivos e na Biblioteca de jogos.

### Acesso remoto

Em **Dispositivos → Acesso remoto**, instale o [RustDesk](https://rustdesk.com/docs/en/client/) em cada computador que quiser acessar ou usar para conectar. Em cada instalação do Sync, clique em **Adicionar computador** e cadastre o nome e o ID exibido no RustDesk do outro aparelho. O cartão mostra o ID deste computador quando o RustDesk está pronto. **Conectar** abre a sessão de tela, mouse e teclado no RustDesk, que solicita a autenticação configurada no destino.

No MacBook M1, coloque o RustDesk em Aplicativos e autorize Gravação da Tela e Acessibilidade para receber conexões. O [guia do macOS](https://rustdesk.com/docs/en/client/mac/) descreve as permissões.
