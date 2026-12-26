# Armazenamento

Procura o que só ocupa espaço em cada HD ou SSD, mostra o que há nas pastas que você autorizar e manda para a Lixeira só o que você escolher e confirmar. Nenhuma leitura começa sozinha.

## Liberar espaço em cada disco

1. Em **Armazenamento**, **Liberar espaço** lista o disco do sistema e os outros HDs e SSDs fixos, com o espaço livre de cada um. No Windows, também diz se é SSD ou HD.
2. Use **Procurar neste disco** ou **Procurar em todos os discos**. O clique vale como autorização para aquela leitura, de nomes, tamanhos e datas. Dá para pausar ou cancelar.
3. Escolha os itens. **Escolher todos os seguros** marca só o primeiro nível.
4. Abra **Ver prévia** e confirme em **Mandar para a Lixeira**. Valem as mesmas conferências da análise.

| Nível | O que entra |
| --- | --- |
| Seguro apagar | Caches conhecidos com 20 MiB ou mais, incluindo os de vídeo do DirectX, da NVIDIA e da AMD, os de navegadores e os sombreados da Steam |
| Seguro apagar | No Windows, o que está na pasta de temporários há 7 dias sem mudar, e relatórios de erro há 30 dias |
| Seguro apagar | No macOS, registros de programas sem mudanças há 30 dias |
| Desnecessário, mas confira | Instaladores e downloads incompletos em Downloads há 30 dias, dependências de projetos parados há 90 dias e os navegadores baixados pelo Playwright e pelo Cypress |
| Fora do alcance do SYNC | A Lixeira de cada disco, a versão anterior do Windows e os downloads do Windows Update. O SYNC mostra o tamanho, quando o sistema deixa medir, e abre a Lixeira ou a limpeza do Windows |

- No disco do sistema, a procura fica na sua pasta pessoal. Uma Steam instalada em `Arquivos de Programas` não é lida.
- Pendrives, discos de rede, imagens abertas e volumes escondidos não aparecem. Um disco do Time Machine aparece, mas nada nele é procurado. As pastas do Histórico de Arquivos e das imagens de sistema do Windows também ficam de fora.
- Sobras com menos de 1 MiB não aparecem, e cada disco mostra os 500 maiores itens.
- O resultado fica só na memória e some quando o SYNC fecha.
- Cópias de arquivos, arquivos grandes e o mapa continuam na análise das pastas, abaixo.

## Analisar pastas

1. Em **Armazenamento**, use **Autorizar minha pasta pessoal** ou **Escolher uma pasta**. Esta permissão é separada da Memória.
2. Use **Analisar agora**. Dá para pausar ou cancelar. Uma análise cancelada não troca o resultado anterior.
3. Veja os tipos de arquivo, o mapa das pastas, o crescimento desde as análises anteriores e a lista do que mais ocupa espaço.
4. Escolha itens e abra **Ver prévia**. Só **Mandar para a Lixeira** move alguma coisa.
5. Esvazie a Lixeira no sistema quando quiser o espaço de volta. O SYNC nunca a esvazia.

## Os três grupos

| Grupo | O que entra | Evidência |
| --- | --- | --- |
| Candidatos | Caches conhecidos com 20 MiB ou mais | O caminho exato do cache de um programa conhecido |
| Candidatos | Dependências e compilações com 50 MiB ou mais, em projeto sem mudanças há 90 dias | O arquivo do projeto ao lado, como `package.json` ou `Cargo.toml` |
| Candidatos | Instaladores e downloads incompletos parados em Downloads há 30 dias | Tipo e data |
| Candidatos | Cópia em Downloads com outra igual fora de lá | Conteúdo comparado por inteiro |
| Para revisar | Arquivos com 200 MiB ou mais, downloads com mais de 90 dias, outras cópias iguais e projetos sem mudanças há 180 dias | Tamanho, data ou conteúdo |
| Não remover | Jogos instalados, aplicativos com 1 GiB ou mais e arquivos grandes de projetos | O lugar em que estão |

Um item numa pasta de nuvem nunca é candidato, porque removê-lo aqui o remove dos outros aparelhos. Projetos aparecem para revisão, e o SYNC não oferece removê-los.

## Arquivos iguais

São comparados arquivos com 1 MiB ou mais: primeiro o tamanho, depois três amostras e por fim o SHA-256 do arquivo inteiro. Nada do conteúdo é guardado.

- Dois nomes para o mesmo arquivo (link físico) não contam como cópia.
- No APFS, uma cópia pode dividir o espaço com a original. O SYNC pergunta ao sistema quanto cada uma libera de verdade e avisa quando é pouco.
- Um arquivo que existe só na nuvem não é aberto nem baixado. Ele aparece numa contagem separada.
- A estimativa desconta uma cópia de cada conjunto, porque ao menos uma precisa ficar.

## O que a análise não abre

- Links e atalhos, discos que não sejam o da pasta escolhida e pastas de rede. Só discos fixos podem ser autorizados.
- No disco do sistema, tudo o que fica fora da sua pasta pessoal. A tela diz que essa parte não foi lida.
- Pastas de chaves e senhas, bibliotecas de Fotos, Música e TV, a Lixeira e, no macOS, a pasta Library, com exceção dos caches conhecidos, dos registros de programas, do Xcode e dos jogos do Steam.

A tela mostra quantos itens ficaram de fora e por quê.

## Antes de mover

A confirmação vale 2 minutos, uma vez, e só para os itens da prévia. Cada item é conferido na prévia e de novo na hora de mover:

| Situação | O que acontece |
| --- | --- |
| Tamanho, data, criação ou identidade do arquivo mudou | Fica onde está |
| Qualquer arquivo entrou, saiu ou mudou numa pasta | A pasta inteira fica |
| Um link apareceu no caminho | Recusado |
| Lugar de sistema, segredo, aplicativo, jogo ou projeto | Recusado, mesmo que a lista diga outra coisa |
| Nenhuma outra cópia igual ficaria | Recusado. As duas são lidas por inteiro de novo |
| A pasta saiu da lista ou o disco é outro | Recusado |
| O sistema não aceita na Lixeira | Fica onde está. Não existe exclusão definitiva como alternativa |
| O registro de ações não abre | Nada é movido |

Um item só conta como movido depois de sair do lugar. O registro de ações guarda que houve uma limpeza, sem nomes.

Entre a última conferência e o envio existe um intervalo muito curto em que outro programa ainda poderia mudar o arquivo. Nesse caso, ele estaria na Lixeira, de onde pode ser recuperado.

## Outros computadores

Cada computador pareado tem uma permissão própria, **Pode ver os totais deste computador**, que começa desligada. Quem tem a permissão recebe os discos, os tipos de arquivo e os totais de cada grupo. Nomes de arquivos, pastas e discos não são enviados, e não existe pedido de limpeza a distância. Os totais recebidos não são gravados.

## Assistente e automações

O Assistente pode consultar os mesmos totais, se você autorizar a categoria Armazenamento, e não tem como apagar nada. A limpeza não faz parte das ações do SYNC, então nenhuma automação consegue pedi-la. O Assistente continua fora da interface.

## Dados guardados

`storage/storage.sqlite3`, na pasta de dados do SYNC, guarda as pastas autorizadas, o último resultado com nomes de arquivos e até 400 totais por pasta. **Retirar** apaga o que se sabia de uma pasta, e **Apagar resultados** apaga tudo menos a autorização. Nenhum dos dois toca nos seus arquivos.

## Limites conhecidos

- O cache de um programa aberto costuma mudar o tempo todo. Feche o programa e analise de novo antes de limpar.
- A lista guarda os 2 mil maiores itens e até 500 conjuntos de cópias.
- No Windows, um programa instalado fora da sua pasta pessoal, no disco do sistema, não é analisado.
- Ler tudo de novo a cada análise é proposital: o SYNC não acompanha os arquivos em segundo plano.

## Código

`src-tauri/src/storage`: `place` diz onde entrar e o que pode ser tocado, `scan` lê, `twins` compara, `found` define evidência e grupo, `sweep` procura por disco, `clean` confere, `trash` fala com a Lixeira e `store` guarda. `connect/service/storage.rs` troca os totais. A tela fica em `src/features/storage`.
