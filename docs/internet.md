# Connect pela internet

Liga computadores já pareados de qualquer lugar, sem VPN. Começa desligado, e nada muda para quem usa só a rede local ou a [rede privada](anywhere.md).

## Como funciona

O Connect tenta as rotas nesta ordem e usa a primeira que responder:

| Rota | Nome na tela | O que é |
| --- | --- | --- |
| 1. LAN | Conexão local | A mesma rede de casa |
| 2. Privada | Rede privada | Uma VPN sua |
| 3. Direta | Direta pela internet | Os dois computadores falam entre si |
| 4. Relay | Pelo seu servidor | Os dados passam cifrados por um servidor de passagem seu |

As duas últimas usam o mesmo transporte. A conversa começa pelo servidor e passa para o caminho direto se os roteadores permitirem. Quando uma rota cai, a próxima verificação usa a seguinte. Quando a rede local volta, ela volta a ser usada.

Todas carregam a mesma conversa do Connect: o TLS com a chave do pareamento, as mesmas permissões e a mesma revogação. O caminho nunca concede acesso.

## O que o servidor vê

| Recebe | Não recebe |
| --- | --- |
| O endereço de internet de cada computador | Arquivos, textos, nomes e códigos |
| Um identificador de cada um, criado só para este transporte | A chave ou a identidade do pareamento |
| Quando eles conversam e quantos dados passam | Permissão para entrar em qualquer um deles |

Há duas camadas de cifra entre as pontas: a do transporte e, dentro dela, o TLS do Connect. Um servidor malicioso pode recusar, atrasar ou interromper a conexão, e pode saber quem conversa com quem.

Os dois computadores também conhecem o endereço de internet um do outro, porque isso é necessário para falarem direto.

O SYNC **não usa servidor público**. A documentação do iroh diz que os servidores gratuitos do projeto servem para desenvolvimento e não os recomenda para dados sensíveis ([relays públicos](https://docs.iroh.computer/iroh-services/relays/public)). O SYNC recusa esses endereços e não tem nenhum servidor de fábrica.

## Ligar

Faça com os dois computadores na mesma rede local, porque a troca dos identificadores nunca acontece pela internet.

1. Prepare o servidor ([abaixo](#servidor-próprio)).
2. Em **Dispositivos → Este computador → Fora de casa → Conexão pela internet**, escolha **Configurar servidor**. Leia o que ele recebe, aceite e ligue.
3. Abra o outro computador na lista, em **Usar fora de casa**, e ligue **Pela internet**.
4. No outro computador, abra o cartão deste, escolha **Usar o mesmo servidor**, aceite e ligue **Pela internet**.
5. Espere alguns segundos até aparecer **Pronta** nos dois. No primeiro, abra **Quem pode usar o servidor**, copie a linha, que agora tem os dois computadores, e coloque na configuração do servidor.
6. Use **Testar pela internet**.

Desligar **Pela internet** em um computador corta a conexão na hora, sem desfazer o pareamento. Remover o pareamento corta todas as rotas.

## Servidor próprio

É opcional e fica por sua conta. O SYNC não contrata, publica nem administra nada. Use o `iroh-relay`, o servidor oficial do projeto iroh.

**O que é preciso:** um servidor Linux pequeno com Docker e IP público (1 núcleo e 512 MB devem bastar para poucos computadores; esse tamanho não foi medido), um nome de domínio apontando para ele e as portas **443 TCP** e **7842 UDP** liberadas. O tráfego que não consegue ir direto conta na franquia do servidor.

1. Copie a pasta [relay](../relay/) para o servidor.
2. Em `config.toml`, troque `hostname`, `contact` e a linha `access.allowlist` pela linha copiada do SYNC. No primeiro uso, ela pode ter só o seu computador.
3. Inicie com `docker compose up -d` e veja `docker compose logs`. O certificado é pedido ao Let's Encrypt na primeira conexão, pela porta 443, o que publica o nome do domínio nos registros públicos de certificados.
4. Confira com `curl https://SEU_NOME/healthz`.
5. No SYNC, informe `https://SEU_NOME`.
6. Ao permitir outro computador, copie a linha de novo, troque no arquivo e rode `docker compose restart`.

> **Não apague a linha `access.allowlist` nem inicie sem o `config.toml`.** Nos dois casos, o `iroh-relay` aceita qualquer pessoa, que passaria a usar a sua franquia. Ela não conseguiria ler seus dados nem entrar nos seus computadores.

O modelo desliga as medições, que por padrão ficariam abertas na porta 9090, limita cada computador a 10 MB/s e roda com o mínimo de permissões. A imagem está presa pelo conteúdo. Para atualizar, troque a versão e o `sha256` pelos da [página oficial](https://hub.docker.com/r/n0computer/iroh-relay/tags).

## Limites

- **Um computador desligado não responde.** Nenhuma rota chega até ele. Para ligá-lo de longe, algo precisa ficar ligado em casa para receber o pedido e mandar o despertar pela rede local: outro computador com o [SYNC Bridge](anywhere.md#configurar-o-bridge), um roteador com esse recurso ou um Echo. O servidor de passagem não faz isso.
- O pareamento continua só na rede local.
- Se um dos lados for revogado enquanto está longe, ele apenas deixa de ser atendido. Não recebe a notícia pela internet. As cópias que já tinha são apagadas na próxima conexão pela rede local ou privada.
- Algumas redes de empresa, hotel ou operadora bloqueiam o caminho direto. Nelas, tudo passa pelo servidor.
- No Windows, o firewall pode perguntar sobre o SYNC. Sem a permissão, o caminho direto pode falhar, e o servidor continua servindo.

## Qual serviço a sua Alexa usa para ligar o PC

A Amazon oferece um meio oficial: uma skill de casa inteligente informa o MAC do computador, e o próprio Echo manda o pacote pela rede local ([Alexa.WakeOnLANController](https://developer.amazon.com/en-US/docs/alexa/device-apis/alexa-wakeonlancontroller.html)). Para descobrir o que você usa:

1. No aplicativo Alexa, abra **Dispositivos**, toque no PC e abra as configurações dele. Procure o nome da skill ou do serviço que o adicionou.
2. Se não aparecer, veja **Mais → Skills e jogos → Suas skills**. Procure uma skill de Wake on LAN, da placa-mãe, do roteador ou de uma tomada inteligente.
3. Veja também **Mais → Rotinas**. O PC pode ligar por uma rotina que aciona outra coisa, como uma tomada.
4. Para confirmar, desative a skill suspeita por um minuto e peça para ligar o PC. Se parar de funcionar, é ela. Reative depois.

Os nomes dos menus podem mudar com a versão do aplicativo. Com o nome do serviço em mãos, dá para avaliar uma integração, que só será feita se ele tiver uma interface oficial para isso. Entrar na sua conta da Amazon, imitar o aplicativo ou reaproveitar a sessão dele fica fora. Uma skill própria do SYNC exigiria um serviço na nuvem, que não faz parte do projeto. O SYNC Bridge cobre o mesmo caso sem depender da Alexa.

## Escolha do transporte

Comparação feita em 25/12/2026.

| | **iroh 1.7** (escolhido) | rust-libp2p 0.57 | str0m 0.26 com TURN |
| --- | --- | --- | --- |
| O que é | QUIC entre identificadores, com servidor de passagem | Conjunto de protocolos p2p | WebRTC em Rust, com um servidor TURN como o coturn |
| Licença | MIT ou Apache 2.0 | MIT | MIT ou Apache 2.0. O TURN é outro programa |
| Manutenção | 1.0 estável desde 15/06/2026 ([anúncio](https://iroh.computer/blog/v1)) | Ativa, sem versão 1.0 | Ativa, sem versão 1.0 |
| Travessia de NAT | Embutida, começa pelo servidor e troca sem cair | DCUtR. Medição na rede IPFS: 70% ± 7,1% dos casos em que a tentativa era possível ([estudo](https://arxiv.org/abs/2510.27500)) | ICE. A coleta de endereços e a sinalização ficam por nossa conta |
| Servidor próprio | Programa e imagem oficiais, com lista de acesso | Seria preciso escrever e manter o nosso | Programa maduro, com usuário e senha |
| O que o servidor vê | Identificadores, IPs, horários e volume | O mesmo | O mesmo |
| Tamanho | Grande: 171 pacotes a mais no `Cargo.lock`, somando os dos testes | Não medido aqui | Não medido aqui |
| Bateria | Sem uso, a ligação entre pares se desfaz em 45 s. A do servidor fica aberta. Consumo não medido | Não medido | Não medido |

O iroh foi escolhido por ter o servidor pronto com lista de acesso, a versão estável e a troca de caminho sem derrubar a conversa. O preço é o tamanho. Não há medição comparável de sucesso da travessia para os três, então a tabela não aponta um vencedor nisso.

## Segurança na implementação

- `connect/internet.rs` só transporta bytes. `connect/transport.rs` corre o mesmo TLS 1.3 mútuo por dentro, com a chave do pareamento fixada, e `connect/service.rs` confere par, permissão e rota em cada operação.
- Uma rota pela internet só é aceita com cinco condições: chave geral ligada, par permitido aqui, identificador informado pelo par, mesmo servidor nos dois lados e chave do pareamento correta.
- Quem não está na lista é ignorado sem resposta, antes do handshake, para que este computador não revele os próprios endereços. Uma chegada direta de um endereço desconhecido também é ignorada.
- O transporte tem uma chave própria, no DPAPI ou no Keychain. Ela não dá acesso a nada. Se for perdida, outra é criada e os pares recebem o identificador novo pela rede local.
- O identificador e o servidor só são trocados pela rede local ou privada, entre pares já autenticados.
- Ficam de fora na compilação ou na configuração: abertura de porta no roteador (UPnP), métricas, publicação de endereços em DNS, busca de pares em serviços públicos e o recurso que recorre a um DNS público quando o do sistema falha.
- Restaurar uma cópia do banco volta com a internet e as permissões por computador desligadas.
