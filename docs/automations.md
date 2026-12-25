# Automações

Uma regra tem um gatilho, condições opcionais e uma sequência de ações. Tudo roda neste computador, pelo [registro de ações](architecture.md#registro-de-ações) que a tela também usa. Uma regra nova começa desativada.

## O que uma regra pode usar

| Parte | Opções |
| --- | --- |
| Gatilho | Pedido da pessoa, horário com dias da semana, início do SYNC, programa aberto ou fechado, computador que responde ou para de responder, entrada ou saída de uma rede, arquivo novo numa pasta com busca autorizada, transferência terminada |
| Condição | Horário e dias, computador, rede, tomada ou bateria, programa aberto |
| Ação | Avisar, pedir confirmação, esperar, abrir aplicativo, jogo ou projeto, despertar (direto ou pelo Bridge), enviar ou pedir um arquivo, resumo do dia, suspender e desligar |

As condições formam grupos. Dentro de um grupo, todas precisam valer; basta um grupo valer. O que não pôde ser conferido nunca conta como verdadeiro.

Executar pelo botão ignora o gatilho e as condições.

## Autorização

Enviar arquivo, pedir despertar ao Bridge, suspender e desligar são ações sensíveis. O risco vem do registro de ações, não da regra.

- Cada regra guarda quais passos foram autorizados e um resumo do conteúdo exato: gatilho, condições, ações e limite. Qualquer mudança nesses itens derruba a autorização e desativa a regra. Trocar só o nome não muda nada.
- Se faltar autorização para um passo, a regra não começa. Os passos anteriores também não rodam.
- A execução pelo botão pede confirmação toda vez que há um passo sensível.
- Aplicativos são escolhidos no seletor do sistema, e o caminho fica no backend. Arquivos são conferidos de novo a cada envio: pasta ainda autorizada, sem atalhos e sem sair dela.

## Execução

- Uma execução por regra. Só o gatilho de arquivo novo forma fila, de até 20.
- Cada ação tem prazo, até três novas tentativas e a escolha de parar ou seguir. Uma ação que passou do prazo não é repetida, porque pode ter sido feita.
- Cada regra tem um limite por hora, de 1 a 60. O padrão é 12.
- **Ciclos.** O SYNC liga cada execução ao que a provocou. Uma regra que volta a disparar por efeito dela mesma é interrompida na terceira vez, com registro no histórico.
- Uma pergunta aparece em qualquer tela, com prazo. Sem resposta, a regra para.
- Pausar as automações, desativar, mudar ou excluir uma regra cancela o que ela estava fazendo.

"Solicitada" quer dizer que o pedido saiu. O SYNC não afirma que o computador despertou nem que o arquivo chegou.

## Teste

"Testar sem executar" confere as condições e o que cada ação precisa naquele momento. Nada é executado nem entra no histórico.

## Armazenamento

- `automation-rules.json` guarda as regras, as redes e os aplicativos escolhidos. Uma regra que esta versão não entende por inteiro fica no arquivo como estava e nunca roda.
- `automations.json`, da 0.2.3, nunca é alterado. As regras dele valem convertidas, e passam para o arquivo novo na primeira mudança. Dali em diante, uma edição feita na 0.2.3 não aparece na versão nova.
- Uma regra antiga com desligamento só continua autorizada se "Confirmar desligamento" estava desligado. Nos outros casos, pede autorização.
- `automations.sqlite3` guarda o resultado de cada passo por 7, 30 ou 90 dias.
- A rede é reconhecida pelo roteador, guardado como um resumo criptográfico e só no backend. O nome é escolhido pela pessoa.

## Limites conhecidos

- Desligar por automação só funciona no Windows.
- Com uma VPN como rota principal, a rede fica desconhecida, e as regras de rede não rodam.
- Passar de uma rede a outra com os mesmos endereços pode não ser percebido na hora.
- Um horário perdido com o SYNC fechado não é recuperado. Depois de uma suspensão, ele ainda vale por até 10 minutos.
- "Programa aberto" quer dizer em execução, não em primeiro plano.
- As propostas em linguagem natural estão prontas no backend, e só guardam uma regra desativada. Elas não aparecem enquanto o [Assistente](assistant.md) estiver fora da interface.
