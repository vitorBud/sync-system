# Workspace

Continue um projeto em outro computador. O Workspace mostra onde você parou, reabre a sua sessão e, se você ligar, mantém a pasta do projeto igual nos dois lados. Nada é dividido até você escolher um projeto, um computador e o sentido.

## Usar

1. Em **Workspace**, use **Adicionar projeto** e escolha a pasta.
2. Em **Com quem você divide**, use **Dividir** e escolha: nos dois sentidos, só daqui para lá, só de lá para cá ou só mostrar onde parou.
3. No outro computador, abra **Workspace**. O projeto aparece em **Continuar aqui**. Use **Escolher pasta aqui**: uma cópia que já existe ou uma pasta vazia.
4. Confira a prévia e use **Começar a receber**. Antes disso, nenhum arquivo é copiado.

O envio de um lado precisa do recebimento do outro. Quem entra num projeto começa só recebendo. Para as mudanças voltarem, use **Mudar** e escolha **Nos dois sentidos** em cada computador.

## Continuar aqui

O outro computador vê: nome do projeto, branch, quantidade de alterações sem commit e de commits por enviar, nomes dos últimos arquivos alterados, as páginas do projeto e a sua anotação em **O que falta**. A lista **Para continuar aqui** mostra os passos que faltam. Se o computador não responde, a tela diz de quando é a informação.

## Reabrir a sessão

**Reabrir sessão** pede ao sistema para abrir a pasta, no VS Code se você quiser, e os aplicativos e páginas que você escolheu **neste** computador. O SYNC diz que pediu, porque não tem como confirmar que cada programa abriu.

Um computador nunca abre nada no outro. Aplicativos não são divididos. Uma página vinda de outro computador só entra na sua sessão com **Usar aqui**.

## Git

A tela compara a branch e os commits recentes dos computadores e avisa sobre commits que só existem em um deles.

- O histórico do Git nunca viaja como arquivo. A pasta `.git` fica sempre de fora.
- **Buscar do servidor** e **Enviar commits** mostram a branch e o servidor e pedem confirmação. Buscar não muda os seus arquivos. Enviar nunca força.
- Só servidores por HTTPS ou SSH. Projetos que trocam comandos do Git ou que têm uma verificação antes do envio são recusados: use o seu editor. Assim o SYNC não executa um programa definido pelo projeto.
- Com branches diferentes, ou com o Git no meio de uma operação, a troca de arquivos espera.

## Como a troca funciona

- **Cada computador só escreve na própria pasta.** Ele pergunta o que o outro tem, compara e busca. Não existe mensagem que mande o outro lado gravar, excluir ou abrir.
- **O relógio não decide nada.** Cada arquivo leva a contagem de quantas vezes mudou em cada computador. Um relógio errado não faz uma versão velha vencer.
- **Nada é substituído direto.** O arquivo novo chega completo, o SHA-256 é conferido, o antigo vai para a área recuperável e só então o novo entra. Se o arquivo daqui mudou nesse meio-tempo, a troca é cancelada. Se a energia cair no meio, a próxima abertura termina ou desfaz o passo.
- **Queda de conexão.** O que chegou inteiro fica, e um arquivo pela metade continua de onde parou.

A comparação acontece a cada 30 segundos, com intervalos maiores quando nada muda, ou na hora com **Sincronizar agora**.

## Conflitos

Se um arquivo mudou nos dois computadores, as duas versões ficam guardadas e o projeto continua com a daqui até você escolher: **A daqui**, **A de lá** ou **As duas**. A versão que não foi escolhida vai para a área recuperável.

## Exclusões

- Uma exclusão recebida leva o arquivo para a área recuperável, por 30 dias.
- **Muitas exclusões de uma vez param a troca e pedem confirmação**: 200 arquivos ou mais, 10 ou mais que somem um quarto do projeto, ou todos, a partir de 3. Isso vale no computador em que os arquivos sumiram e em quem receberia a exclusão. A confirmação serve só para o conjunto que estava na tela.
- Uma pasta que não abre, um disco desconectado ou um arquivo sem leitura não contam como exclusão.

A área recuperável fica em `.sync-system`, dentro da pasta do projeto. O Git a ignora. Ela ocupa espaço até a limpeza de 30 dias ou até você usar **Apagar de vez**.

## O que fica de fora

A tela mostra a quantidade, o motivo e os nomes.

| Motivo | Exemplos | Dá para liberar? |
| --- | --- | --- |
| Chaves, senhas e `.env` | `.env*`, `.ssh`, `id_*`, `.pem`, `.npmrc`, `credentials`, arquivos com chave privada | Não |
| Podem ter uma credencial | Tokens conhecidos no primeiro 1 MiB, ou nomes como `senhas.txt` | Sim, um por um, e dá para bloquear de novo |
| Histórico do Git | `.git` | Não |
| Ajustes do editor | `.vscode`, `.idea` | Não. Eles podem mandar o editor executar comandos |
| Dependências e compilação | `node_modules`, `target`, `dist` com o arquivo do projeto ao lado | Não |
| Atalhos, outros discos e arquivos só na nuvem | | Não |
| Nomes que não valem nos dois sistemas | `aux.ts`, `a:b.txt`, final com ponto, caminhos longos demais | Renomeie |
| Nomes iguais em maiúsculas ou acentos | `Foto.png` e `foto.png` | Renomeie |
| Acima do limite | 100 MiB por arquivo no começo | Até 4 GiB, em **Ajustes** |

Nenhuma detecção é perfeita. Uma senha comum escrita no meio de um texto pode passar. Não guarde senhas em arquivos do projeto.

Em **Pastas que sincronizam**, desmarque o que não quer trocar. Os arquivos continuam nos dois lados.

## Limites

- 20 projetos por computador e 20 mil arquivos por projeto, em discos fixos. No disco do sistema, só dentro da sua pasta pessoal.
- O SYNC não lê o `.gitignore`. Se uma pasta gerada aparecer, desmarque-a.
- Se o Git de um computador troca o fim de linha dos textos (`core.autocrlf`, comum no Windows), a primeira cópia pode mostrar muitos conflitos entre arquivos que parecem iguais. Use a mesma configuração nos dois.
- Renomear ou mover envia o arquivo de novo. Mudar só maiúsculas renomeia no lugar.
- Pastas vazias não são criadas, e a permissão de execução de um arquivo novo não vai junto.
- Uma edição feita por um programa que preserva tamanho e data só é percebida na mudança seguinte.

## Permissões e dados guardados

- Cada computador tem a permissão **Workspace**, desligada no começo, e cada projeto tem o próprio sentido. A permissão é conferida a cada pedido. **Parar** vale na hora. O que já foi copiado continua no outro computador.
- Desfazer ou refazer um pareamento apaga as divisões com ele.
- O banco local `workspace.sqlite3` guarda caminhos, tamanhos, datas, SHA-256, versões, histórico e o último contexto recebido. Não guarda conteúdo de arquivos. As cópias da área recuperável ficam na pasta do projeto.
- **Tirar do Workspace** apaga esses registros. Os arquivos continuam onde estão, inclusive os recuperáveis.
- O Workspace não faz parte das ações das automações nem do Assistente.
