# Biblioteca de jogos

Mostra os jogos instalados neste computador e, com permissão, os dos seus outros computadores. O SYNC não inventa horas, conquistas nem disponibilidade: o que uma plataforma não informa aparece como não informado.

## Usar

- **Jogos.** Busca, favoritos e filtros por plataforma, computador e coleção. A ordem pode ser por nome, última atividade, horas na Steam, tempo medido ou espaço. O botão ao lado de **Jogar** abre os detalhes.
- **Computadores.** Quem pode ver os jogos daqui e a lista dos outros. **Jogar lá** leva até o acesso remoto.
- **Resumo.** Jogos por plataforma, espaço em disco, horas da Steam e tempo medido.
- **Ajustes.** Conta Steam, medição de tempo, pastas e coleções.

Um jogo com o mesmo nome em plataformas ou computadores diferentes aparece uma vez, com as cópias nos detalhes. Se não forem o mesmo jogo, use **Separar**. A comparação ignora acentos, pontuação e sinais de marca. Edições com nomes diferentes ficam separadas.

## O que cada plataforma permite

Cada leitor roda isolado. Se um falhar, a tela diz qual, e os outros continuam.

| Plataforma | De onde vem a lista | Espaço | Última vez | Horas e conquistas | Abrir |
| --- | --- | --- | --- | --- | --- |
| Steam (Windows e macOS) | `libraryfolders.vdf` e `appmanifest_*.acf` | Informado | Informada | API oficial, com a sua chave | `steam://` |
| Epic Games (Windows) | Manifestos `.item` do launcher | Informado | Não | Sem fonte oficial para a pessoa | Endereço da Epic |
| Xbox (Windows) | `.GamingRoot` e `MicrosoftGame.Config` | Medido por você | Não | Sem fonte oficial aberta | Programa do jogo |
| GOG (Windows) | Registro do Windows e `goggame-*.info` | Medido por você | Não | Sem fonte oficial aberta | Programa do jogo |
| Ubisoft Connect (Windows) | Registro do Windows | Medido por você | Não | Sem fonte oficial aberta | `uplay://` |
| EA App (Windows) | Programas instalados e `installerdata.xml` | Do Windows, quando existe, ou medido por você | Não | Sem fonte oficial aberta | Endereço da EA |
| Battle.net (Windows) | Programas instalados | Do Windows, quando existe, ou medido por você | Não | Sem fonte oficial aberta | Battle.net |
| Aplicativos (macOS) | Categoria de jogos do próprio aplicativo | Medido por você | Não | Não | Aplicativo |
| Pasta ou jogo cadastrado | O que você escolher no seletor do sistema | Medido por você | Não | Não | Programa, aplicativo ou atalho |

"Última vez" também usa o tempo medido e o que você abriu pelo SYNC. A tela diz de onde veio a data.

**EA App.** A lista interna do programa é cifrada. O SYNC não a abre, porque isso contornaria uma proteção. Um jogo sem o arquivo do instalador pode ficar de fora: cadastre-o.

**Steam Deck e Linux.** O SYNC não tem versão para Linux. Fica para depois da 1.0.

**Situação dos testes.** Cada leitor tem testes com amostras reproduzidas do formato. A da Steam veio de uma instalação real, sem os dados da pessoa. As outras seguem projetos abertos que leem os mesmos arquivos e ainda precisam de um PC com cada launcher: G1 em [VALIDACAO.md](VALIDACAO.md).

## Conta Steam

É opcional e usa a [Steam Web API](https://partner.steamgames.com/doc/webapi_overview/auth).

1. Em **Ajustes**, use **Conectar a Steam** e **Abrir a página da Steam**. Crie a chave na sua conta.
2. Informe a chave e o SteamID ou o endereço do perfil. Autorize a consulta.
3. Use **Atualizar da Steam** quando quiser números novos. As conquistas chegam em grupos de até 60 jogos por vez.

| Dado | Onde fica |
| --- | --- |
| Chave | Keychain no macOS, DPAPI no Windows. Nunca volta para a tela, não entra em logs e não vai para outro computador |
| SteamID, horas, data da última partida e total de conquistas | Banco local dos jogos |

- A consulta vai direto deste computador para `api.steampowered.com`, com a chave num cabeçalho. Só acontece quando você pede.
- A Steam só entrega as horas se **Detalhes dos jogos** estiver visível nas configurações de privacidade da conta.
- **Desconectar** apaga a chave e os dados daqui. Para invalidar a chave, use a página da Steam.
- O SYNC não tem ligação com a Valve nem é aprovado por ela. Os dados aparecem como a Steam informa, sem garantia. Valem os [termos da Steam Web API](https://steamcommunity.com/dev/apiterms).

As capas vêm do disco ou dos servidores públicos da Steam e da Epic. Uma capa pela internet mostra a esses servidores o seu endereço e o número ou o nome do jogo, como num navegador.

## Tempo medido pelo SYNC

Começa desligado. Com ele ligado e o SYNC aberto, a cada 30 segundos o SYNC confere se algum programa em execução está na pasta de um jogo.

- Guarda o jogo, o começo e a duração, só neste computador. Não vê o que acontece no jogo.
- O erro é de até 30 segundos em cada ponta. Uma suspensão não vira tempo de jogo.
- Atalhos sem pasta conhecida ficam de fora.
- As horas da Steam e o tempo medido nunca são somados, porque podem contar a mesma partida.
- São guardadas até 20 mil sessões. **Apagar os tempos medidos** remove todas.

## Outros computadores

Cada computador decide, um por um, quem vê os jogos dele. Começa desligado e vale num sentido só.

- Vão: nome, plataforma, espaço e o número público do jogo na loja da Steam. Não vão: caminhos, horas, conquistas, conta, favoritos ou coleções.
- A lista chega quando você pede e fica guardada com a data. Cabem até 2 mil jogos. Se não couber, a tela diz que está incompleta.
- Tirar a permissão vale na hora para novos pedidos. A cópia que o outro já tem sai no próximo pedido dele ou quando o pareamento é desfeito.
- Não existe pedido para abrir um jogo de longe.

## Jogar em outro computador

| Fase | O que confirma |
| --- | --- |
| Ver se já responde | Uma resposta autenticada, posterior ao seu pedido |
| Despertar | Só o envio. Não diz que o computador ligou |
| Confirmar a comunicação | Uma resposta autenticada dele, em até 5 minutos |
| Abrir o acesso remoto | Você pede, e a sessão começa quando o outro lado aceita |

O despertar usa o destino cadastrado em **Dispositivos** ou um [SYNC Bridge](connect.md) que já autorizou este computador. Sem nenhum dos dois, a tela explica e nada é enviado. Falta de resposta não quer dizer que o computador está desligado: ele pode estar na tela de senha, com o SYNC fechado. O acesso usa o [acesso remoto do SYNC](remote.md). Se o outro computador ainda não o suportar, a tela pede para atualizar o SYNC de lá.

## Espaço em disco

A Steam e a Epic informam o espaço, e o Windows às vezes o informa para EA e Battle.net. Nos outros, **Medir espaço** soma os blocos da pasta do mesmo jeito que o [Armazenamento](storage.md), sem seguir links. O **Resumo** diz quantas cópias ficaram fora da soma. O SYNC não desinstala jogos: use a loja de cada um.

## Spotify: avaliação

Fica de fora por enquanto. Pelas [regras de fevereiro de 2026](https://developer.spotify.com/blog/2026-02-06-update-on-developer-access-and-platform-security), um aplicativo em modo de desenvolvimento exige Premium de quem o registra, atende até cinco pessoas e tem menos funções. Atender mais gente depende de uma aprovação do Spotify. Um aplicativo aberto a todos não cabe nesse limite, e pedir que cada pessoa registre o próprio aplicativo seria um caminho longo para pouco ganho. Reavaliar se as regras mudarem.

## Fontes dos formatos

- GOG e EA: [GameFinder, GOG](https://github.com/erri120/GameFinder/wiki/GOG-Galaxy) e [GameFinder, EA](https://github.com/erri120/GameFinder/wiki/EA-Desktop).
- Epic, Ubisoft e Battle.net: [extensões do Playnite](https://github.com/JosefNemec/PlayniteExtensions/tree/master/source/Libraries).
- Xbox: [GameFinder](https://github.com/erri120/GameFinder).
- Abertura pela EA: [BoilR, PR 638](https://github.com/PhilipK/BoilR/pull/638).
- Steam: [GetOwnedGames](https://partner.steamgames.com/doc/webapi/IPlayerService) e [GetPlayerAchievements](https://partner.steamgames.com/doc/webapi/ISteamUserStats).

Esses projetos serviram para confirmar os formatos. Nenhum código foi copiado.
