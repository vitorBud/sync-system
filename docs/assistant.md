# Assistente

> Fora da interface desde 24/12/2026, por decisão do usuário. O código, os testes e este documento continuam no repositório. Para trazer de volta, reverta o commit "deixa o Assistente fora da interface".

Conversa sobre os dados que o SYNC já tem, no visual do SYNC. A IA principal é o ChatGPT, com a conta e o plano da própria pessoa. Um modelo do Ollama fica para emergência.

## Provedores

| | ChatGPT | IA de emergência |
| --- | --- | --- |
| Onde roda | OpenAI | Neste computador, pelo Ollama |
| Quem paga | O plano ou os créditos da pessoa | Ninguém |
| Quando responde | Sempre, depois de entrar e autorizar | Só quando a pessoa clica, depois de uma falha do ChatGPT |
| Dados | Só as categorias autorizadas | Nada sai do computador |

O SYNC nunca troca de IA sozinho. A pergunta feita à IA de emergência começa uma conversa nova, sem o que já foi dito na anterior.

**Memória.** O modelo de emergência sai da memória cerca de 60 segundos depois da última resposta. A tela marca como pesado o que passaria de um terço da memória do computador.

## Conta do ChatGPT

Usa o [login oficial da OpenAI para outros aplicativos](https://developers.openai.com/siwc/token-sharing-open-source.md), ainda em prévia.

1. O SYNC abre o navegador padrão no site da OpenAI, com PKCE, `state` e `nonce` novos a cada entrada.
2. A volta chega a um endereço `127.0.0.1` aberto só durante a entrada, por até 5 minutos.
3. O Rust confere assinatura, emissor, destinatário, prazo e `nonce` da identidade, e se o uso do plano foi permitido.
4. Os tokens ficam no Keychain ou no DPAPI. Eles não vão para o banco, para a tela nem para registros.

O banco guarda um identificador sorteado deste computador, o registro na OpenAI e o e-mail, que fica oculto na tela. Entrar com outra conta retira a autorização anterior. Sair apaga a conexão daqui e a encerra na OpenAI, e a tela avisa quando a OpenAI não confirma.

O SYNC não lê senhas, sessões ou tokens de outros aplicativos e não acessa as conversas do ChatGPT.

## O que sai do computador

- As perguntas e a data e hora locais.
- O resultado das consultas, só nas categorias autorizadas, e só quando o modelo as pede. São nomes, pastas, datas e contagens. Conteúdo de arquivos nunca é lido.
- Cópias de outro computador, só se o dono permitir em "Permissões de compartilhamento".

A prévia mostra o texto exato de uma consulta. Cada consulta da conversa também pode ser aberta. Se uma autorização for retirada, a conversa que já tem aquele dado não continua.

O SYNC envia `store: false`. A documentação deste acesso não informa prazo de retenção nem uso em treinamento, e a tela diz isso.

## Ações

Pedir um arquivo, ligar um computador, abrir o acesso remoto, abrir um jogo e propor uma automação viram um cartão. O alvo e o efeito vêm do cadastro. A aprovação nasce do clique, vale para aquela ação, uma vez, por 2 minutos. O texto do modelo ou de um arquivo não consegue aprovar nada.

## Limites conhecidos

- A documentação da OpenAI cobre aplicativos "open-source and locally hosted". Para um aplicativo pago ou hospedado, ela pede o [formulário de interesse](https://openai.com/form/sign-in-with-chatgpt-interest/). Confirme o enquadramento antes de publicar o SYNC.
- O nome que um computador anuncia é ocultado nas fontes, mas pode aparecer no texto escrito pelo modelo.
- Modelos pequenos erram mais a escolha das consultas.
