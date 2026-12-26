# SYNC System

Seus computadores funcionando como um só, mesmo que um seja Windows e o outro seja Mac. O SYNC envia arquivos, leva o que você copia, mostra a tela, liga o PC pela rede e continua projetos de um computador no outro.

Não há conta nem servidor do projeto. Os dados ficam nos seus computadores, e tudo o que compartilha começa desligado.

**[Baixar para Windows ou Mac](https://github.com/vitorBud/sync-system/releases/latest)** · [Privacidade](docs/PRIVACIDADE.md) · [Roadmap](docs/ROADMAP.md) · [Contar um problema ou uma ideia](https://github.com/vitorBud/sync-system/issues/new/choose)

![Visão Geral do SYNC: este computador no centro, com as funções de um lado e os outros computadores do outro](site/images/visao-geral.webp)

*As imagens mostram a próxima versão, com dados de exemplo.*

## O que dá para fazer

| Função | O que faz |
| --- | --- |
| **Dispositivos** | Junta os seus computadores com um código conferido nos dois. Envia arquivos e pastas, liga um PC pela rede e retoma uma transferência interrompida |
| **Área de transferência** | Copie em um computador e cole em outro: texto, links e imagens |
| **Acesso remoto** | Veja e controle a tela de outro computador seu, com aviso sempre visível. Mostrar a tela de um Windows ainda é experimental |
| **Memória** | Encontra arquivos e mostra no que você estava trabalhando, só nas pastas que você escolher |
| **Armazenamento** | Mostra o que ocupa espaço e o que é seguro apagar em cada disco. O que você confirmar vai para a Lixeira |
| **Workspace** | Continua um projeto em outro computador e mantém a pasta igual nos dois |
| **Biblioteca de jogos** | Reúne os jogos de várias lojas e diz em qual computador cada um está |
| **Automações** | Faz tarefas por horário, programa, rede ou arquivo novo |

O Workspace, a procura por disco, a Biblioteca completa e a interface em inglês chegam na próxima versão. O [changelog](CHANGELOG.md) mostra o que já saiu.

![Armazenamento, com o que é seguro apagar separado do que precisa de conferência](site/images/armazenamento.webp)

![Workspace, com um projeto que pode continuar neste computador](site/images/workspace.webp)

## Instalar

### Windows 10 ou 11 (64 bits)

1. Baixe o arquivo que termina em `x64-setup.exe` na [página de versões](https://github.com/vitorBud/sync-system/releases/latest).
2. Abra o arquivo. O Windows pode avisar que não conhece o editor, porque o SYNC ainda não tem um certificado pago. Confira se o arquivo veio da página acima e escolha **Mais informações → Executar assim mesmo**.
3. Abra o **Sync System** pelo menu Iniciar.

### Mac com chip M1 ou mais novo

1. Baixe o arquivo que termina em `aarch64.dmg` na [página de versões](https://github.com/vitorBud/sync-system/releases/latest).
2. Abra o arquivo e arraste o **Sync System** para **Aplicativos**.
3. Abra o aplicativo. Se o macOS bloquear, vá em **Ajustes do Sistema → Privacidade e Segurança → Abrir Mesmo Assim** ([guia da Apple](https://support.apple.com/pt-br/guide/mac-help/mh40616/mac)).

Não há versão para Mac com Intel, Linux ou celular.

O SYNC avisa quando há uma versão nova. Ela só é instalada quando você escolhe **Atualizar agora**.

## Começar

1. Instale o SYNC nos seus computadores e deixe-os na mesma rede.
2. Em **Dispositivos**, ligue o **SYNC Connect** nos dois.
3. Peça o pareamento e confira se o código é igual nas duas telas.
4. Escolha o que cada computador pode fazer. Nada é liberado sozinho.

A tela **Tutoriais** explica cada função passo a passo e ajuda quando algo não funciona.

Fora de casa, você pode usar a sua própria VPN ou um servidor de passagem seu ([como funciona](docs/internet.md)).

## Segurança

- A conversa entre os computadores é cifrada, e cada um confere a chave do outro.
- Você permite cada função por computador e pode retirar quando quiser.
- Nenhuma porta do roteador é aberta.
- Chaves e senhas ficam no cofre do sistema.
- Uma atualização só é aceita com a assinatura do projeto.

Os riscos que continuam existindo estão descritos no [modelo de ameaças](docs/security.md). Para avisar sobre uma falha, siga a [política de vulnerabilidades](SECURITY.md).

## Situação do projeto

O SYNC está em fase de testes antes da 1.0. Boa parte foi conferida por testes automáticos, e ainda falta testar em mais computadores e redes. Mantenha cópias do que for importante.

## Participar

- [Contar um problema ou uma ideia](https://github.com/vitorBud/sync-system/issues/new/choose)
- [Como contribuir](CONTRIBUTING.md) e [código de conduta](CODE_OF_CONDUCT.md)
- [Guia para desenvolvedores](docs/desenvolvimento.md)

## Licença

O projeto ainda não tem uma licença. O código pode ser lido, e a permissão para usar e modificar depende dessa escolha ([opções](docs/LICENCAS.md)).

---

**English:** SYNC System makes your Windows PCs and Macs work together: file transfers, clipboard, remote view, wake on LAN, projects, storage and games. No account and no telemetry; data stays on your computers and every sharing feature starts turned off. The next version includes an English interface, under Settings.
