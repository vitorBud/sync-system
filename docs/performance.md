# Desempenho do SYNC

O SYNC fica aberto o dia inteiro. Por isso as metas valem primeiro para o computador parado, com o aplicativo aberto e ninguém usando.

## Metas

| O que | Meta | Medido na etapa 11 | Como conferir |
| --- | --- | --- | --- |
| Processador com a janela oculta | Até 0,5% de um núcleo | 0,03% | `ps`, 60 s, instalação nova |
| Processador com a janela visível, 20 s depois do último uso | Até 1% de um núcleo | 0,05% (era 41,6%) | `ps`, 60 s, soma do SYNC e do WebKit |
| Memória do processo principal | Até 80 MB | 31 MB | `footprint` |
| Memória da parte que desenha a interface | Até 250 MB | 177 MB | `footprint`, processos do WebKit |
| Primeira tela carregada | Até 450 kB de JavaScript | 431 kB (era 771 kB) | `npm run build` |
| Busca com 100 mil arquivos | Até 0,5 s | 0,04 a 0,09 s | teste `cem_mil` |
| Um arquivo alterado com 100 mil no índice | Até 0,25 s | 0,06 s | teste `cem_mil` |
| Primeira leitura de 100 mil arquivos | Até 60 s | 21,6 s | teste `cem_mil` |
| Rolagem com 2.000 jogos abertos | Metade do layout anterior | 845 ms em 40 quadros (era 1.770 ms) | Chromium com IPC simulado |

A bateria acompanha o processador e a quantidade de vezes que o aplicativo acorda o computador. Não há medida em mAh: ela dependeria do aparelho, do brilho e dos outros programas.

## O que foi medido e onde

- MacBook com M1 e 16 GB, macOS, versão otimizada com identificador e pasta próprios, sem tocar no SYNC instalado. A instalação era nova: Connect, Memória e área de transferência estavam desligados. Com eles ligados o consumo é maior e ainda precisa ser medido numa instalação real.
- As medidas com a janela visível foram feitas com a tela ligada. Uma primeira medida, com a tela apagada, mostrava 0,05% e foi descartada, porque o sistema já congela a interface nesse caso.
- Os tempos do índice usam arquivos sintéticos em SSD. Um HD ou um disco de rede demora mais na primeira leitura.
- Windows: nada disto foi medido ainda. A última medida do índice no Windows, na 0.2, foi de 11,2 s para 10 mil arquivos.

## O que mantém as metas

- Cada módulo é um arquivo próprio, carregado quando a tela abre. Os outros são preparados 1,5 s depois da primeira tela.
- Depois de 20 segundos sem mouse, teclado ou rolagem, os efeitos de ambiente desaceleram e param. Voltam na primeira interação. Indicadores de carregamento não param, e o modo Completo mantém o movimento.
- O índice guarda o texto de busca pronto e não o normaliza de novo a cada pesquisa.
- Avisos de pastas que o índice não lê, como `node_modules`, `.git` e `target`, são ignorados. Uma pasta que chega inteira é lida sozinha até 512 itens. Releituras completas por excesso de avisos têm intervalo mínimo de dois minutos.
- Listas mostram uma parte por vez. Os cartões de jogos fora da tela não são desenhados.

## Como repetir

```sh
cd src-tauri
cargo test --release --lib cem_mil -- --ignored --nocapture
```

Esse teste cria 100 mil arquivos numa pasta temporária, confere as metas do índice e apaga tudo no fim. Ele não faz parte da execução comum.
