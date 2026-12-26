# Política de privacidade

Vale para o aplicativo SYNC System. Última revisão: 26/12/2026.

**Em resumo:** o SYNC guarda tudo no seu computador. Não há conta, anúncio, telemetria nem servidor do projeto. Quem faz o SYNC não recebe os seus dados.

## O que fica no seu computador

| O quê | Quando | Por quanto tempo |
| --- | --- | --- |
| Computadores cadastrados, ajustes e regras de automação | Quando você cria | Até você apagar |
| Histórico da Memória: programas usados, nomes de arquivos e atividade de projetos | Só depois de ligar cada tipo e escolher as pastas | 90 dias no começo. Você escolhe de 7 dias a sem limite |
| Índice de busca: nome, tamanho e datas dos arquivos | Só nas pastas em que você ligar a busca | Até desligar ou retirar a pasta |
| Histórico da área de transferência | Só depois de ligar | 1 hora, 1 dia ou 7 dias. Itens fixados ficam |
| Resultado das análises de armazenamento | Quando você pede uma análise | Até você apagar |
| Resultado das automações | A cada execução | 7, 30 ou 90 dias |
| Registro de acessos remotos: quem, quando e por quanto tempo | A cada sessão | As últimas 200 |
| Senha para entrar neste computador de longe, só como um resumo que não pode ser lido de volta | Se você ligar Entrar com senha | Até você trocar, desligar ou remover o pareamento |
| Cópia da chave deste computador, dos pares autorizados e do resumo da senha, para o serviço da tela de login do Windows. Fica numa pasta que só administradores abrem | Se você ligar Tela de login e avisos do Windows | Os pares e a senha, até você desligar. O resto, até desinstalar o SYNC |
| Biblioteca, coleções e tempo de jogo | A lista é lida no computador. O tempo só é medido depois de ligar | Até você apagar |
| Chave da Steam e chave de identidade do computador | Quando você conecta ou liga o Connect | No cofre do sistema, até desconectar ou apagar |

O SYNC não grava a sua tela, o seu som nem o que você digita.

Os bancos de dados do SYNC não têm cifra própria. Quem entra na sua conta do computador consegue lê-los. Para o caso de perda ou roubo, ligue o BitLocker no Windows ou o FileVault no Mac.

## O que sai do computador

**Para os seus outros computadores**, só o que você permitir, por função e por computador. Tudo começa desligado, a conversa é cifrada, e você pode retirar a permissão quando quiser. O que já foi copiado para o outro computador continua nele.

**Para a internet:**

| Destino | O que recebe | Quando |
| --- | --- | --- |
| GitHub | O endereço de internet do computador, como em qualquer site | Ao procurar uma versão nova: ao abrir e a cada 30 minutos |
| Steam e Epic Games | O endereço de internet e o número ou o nome do jogo | Ao mostrar uma capa que não está no disco |
| Steam | A sua chave e o seu perfil | Só depois de conectar a conta, e quando você pede para atualizar |
| Um servidor de passagem escolhido por você | O endereço de cada computador, quando conversam e quantos dados passam. Nunca o conteúdo | Só depois de configurar a conexão pela internet |
| O servidor do seu repositório Git | O que o próprio Git envia | Só quando você pede e confirma |

Cada empresa trata o que recebe pela própria política.

**Na rede local**, com o SYNC Connect ligado, o computador anuncia o nome que você deu a ele e uma impressão digital da chave, para os outros o encontrarem. Quem está na mesma rede pode ver esse anúncio.

## Como apagar

- Cada tela tem o próprio botão para apagar o histórico ou o resultado dela.
- Desligar uma função interrompe a coleta na hora.
- Remover um computador pareado encerra o acesso dele.
- Para apagar tudo, saia do SYNC e apague a pasta `com.sync.desktop`:
  - Windows: em `%APPDATA%` e em `%LOCALAPPDATA%`.
  - Mac: em `~/Library/Application Support`. No aplicativo **Acesso às Chaves**, procure por `com.sync.desktop` e apague o que aparecer.

Desinstalar o aplicativo não garante a remoção dessas pastas.

Os arquivos recebidos e a pasta `.sync-system`, criada dentro de um projeto sincronizado, também ficam até você apagá-los.

## Mudanças

Toda mudança nesta política entra no [changelog](../CHANGELOG.md) da versão em que passa a valer. Uma função nova que envie dados começa desligada.

## Dúvidas

Abra uma [issue no GitHub](https://github.com/vitorBud/sync-system/issues), sem dados pessoais. Para uma falha de segurança, siga a [política de vulnerabilidades](../SECURITY.md).
