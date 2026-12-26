# Linux e SteamOS

O SYNC não tem versão para Linux nem para SteamOS, e não há previsão de uma. Esta página registra o que a avaliação da etapa 11 encontrou, para quem for continuar.

## Situação em 26/12/2026

- **Os tipos conferem.** O código e os testes passam no `cargo check` para `x86_64-unknown-linux-gnu`, sem erros nem avisos. A conferência roda no Mac, com `scripts/check-linux.sh`, sem as bibliotecas do sistema.
- **Os testes rodaram uma vez no Ubuntu 24.04, no CI:** 270 passaram e 26 falharam. As 26 falhas são do Workspace e têm uma causa só: o SYNC ainda não reconhece um disco fixo no Linux e recusa a pasta, como descrito abaixo. Esses testes passaram a rodar só no Windows e no macOS, onde o recurso existe.
- **O aplicativo nunca foi aberto no Linux.** Nenhum instalador foi gerado e nenhuma tela foi vista. O que aparece abaixo como "tem código" vem da leitura do código e desses testes, e não de uso.
- O trabalho de Linux no CI não reprova a verificação dos outros sistemas.

## O que tem código para Linux

| Parte | Como |
| --- | --- |
| Interface, ajustes, idioma e bancos locais | Os mesmos dos outros sistemas. As pastas de dados são criadas só para o usuário |
| Hora local das automações | `localtime_r`, como no Mac |
| Placas de rede e endereços | `getifaddrs`, como no Mac |
| Programas abertos | `/proc`, só os do próprio usuário |
| Tomada ou bateria | `/sys/class/power_supply`. A bateria de um mouse não conta |
| Uso de memória e processador do SYNC | `/proc/self/statm` e `getrusage` |
| Jogos da Steam | Pasta comum, a do SteamOS e a do Flatpak |
| Janelas de escolha de arquivo e atalho global | Plugins oficiais do Tauri. No Wayland, o atalho global pode não funcionar |

## O que não funciona

Cada parte abaixo responde que não está disponível. Nenhuma tenta um caminho menos seguro.

| Parte | O que falta |
| --- | --- |
| Connect, e tudo o que depende dele: pareamento, transferências, Bridge, acesso remoto e Workspace entre computadores | Um cofre para a chave privada. O caminho natural é o Secret Service. Sem cofre, o SYNC não grava a chave em arquivo comum, e o Connect não liga |
| Pastas da Memória, Armazenamento e Workspace | Reconhecer se o disco é fixo e identificá-lo. Sem isso, a pasta é recusada |
| Limpeza | Enviar à Lixeira pelo padrão do freedesktop. Sem Lixeira, não há limpeza |
| Receber arquivos | Gravação protegida contra links e troca de pasta, com `openat2` ou `O_NOFOLLOW` |
| Área de transferência | Leitura e escrita com os avisos de conteúdo oculto. No Wayland, um programa em segundo plano não pode ler |
| Mostrar e controlar a tela | Portal de captura, PipeWire e entrada simulada |
| Histórico de aplicativos | O Wayland não informa qual janela está em uso |
| Suspender, manter acordado e perceber suspensão ou bloqueio | `systemd-logind` |
| Início com o sistema | Arquivo em `~/.config/autostart` |
| Reconhecer a rede de casa | Endereço do roteador, sem guardá-lo |
| RustDesk | Localizar o programa instalado |
| Outras lojas de jogos | Epic, GOG e as demais não têm cliente oficial para Linux |
| Atualização automática | Um pacote publicado e assinado. O arquivo de versões não tem Linux |

## SteamOS

O Steam Deck usa uma arquitetura já coberta pela conferência, a x64. Faltam três respostas que só o aparelho dá:

- o sistema é somente leitura, então o formato precisa ser Flatpak ou AppImage, e o Flatpak limita o acesso a `/proc`, às pastas e à rede;
- o Modo Jogo abre um programa por vez, sem bandeja e sem janelas de escolha de arquivo;
- a tela tem 1280 × 800 e pede uso por toque e controle, que o SYNC não tem.

## Por onde começar, se um dia houver versão

1. Manter o trabalho de Linux do CI sem falhas.
2. Cofre pelo Secret Service, com recusa clara quando ele não existe. Isso libera o Connect.
3. Discos fixos e Lixeira. Isso libera Memória, Armazenamento e Workspace.
4. Teste num Ubuntu e num Steam Deck reais antes de publicar qualquer pacote.

O aviso de segurança da biblioteca `glib`, descrito em [security.md](security.md), só vale no Linux e precisa ser resolvido antes de uma versão.

## Como o código é separado

- O que depende do sistema fica em funções com `#[cfg]`, ao lado das versões do Windows e do macOS. Uma parte sem suporte tem uma versão que recusa.
- No Linux, os avisos de código sem uso ficam desligados em `src-tauri/src/lib.rs`, porque o que ainda não tem suporte continua compilado. No Windows e no macOS eles valem.
- Os testes do Connect, da área de transferência, da Memória e do Workspace que precisam de cofre ou de disco fixo só rodam no Windows e no macOS.

```sh
rustup target add x86_64-unknown-linux-gnu
sh scripts/check-linux.sh
```
