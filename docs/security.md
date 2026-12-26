# Segurança

Modelo de ameaças do SYNC: o que é protegido, de quem, como e o que continua sendo risco. Vale para o código da `feat/sync-1.0` em 26/12/2026. Cada recurso tem os detalhes no próprio documento.

## O que é protegido

| Bem | Onde fica |
| --- | --- |
| Chave de identidade do computador | DPAPI no Windows, Chaves no macOS. Nunca chega à interface |
| Chave da Steam e sessão do provedor de IA | No mesmo cofre |
| Arquivos, histórico, área de transferência e tela | No próprio computador. Só saem com permissão por computador, que começa desligada |
| Confiança entre computadores | Impressão digital da chave de cada par, no banco do Connect |
| Caminhos, endereços e identificadores | Ocultos na tela por padrão |

Os bancos do SYNC não são cifrados. Quem entra na conta da pessoa no sistema consegue lê-los. A cifra do disco (BitLocker ou FileVault) é a proteção para um computador perdido.

## Quem pode atacar

| Quem | O que tenta | Defesa | O que sobra |
| --- | --- | --- | --- |
| Alguém na mesma rede | Fingir ser um par, ler ou alterar a conversa | TLS 1.3 com a chave de cada lado, fixada no pareamento. Um código de 8 dígitos sai da própria conversa e é comparado nos dois computadores | Pode ocupar as 12 vagas de conversa e deixar o Connect lento enquanto insistir |
| Alguém na mesma rede | Mandar anúncios falsos de presença | O anúncio nunca dá confiança. Nome e formato são conferidos, e a lista tem limite | Um nome falso pode aparecer entre os computadores próximos até a pessoa conferir o código |
| Alguém na internet | Alcançar o SYNC de fora | Nenhuma porta é aberta no roteador. O caminho externo é opcional e só aceita pares existentes | O servidor de encontro vê endereços e horários, nunca o conteúdo |
| Um par comprometido | Ler mais do que pode, gravar fora do lugar ou executar algo | Permissão por função, conferida nos dois lados. Nomes, links, tamanho, prazo e repetição são validados. Nenhuma mensagem pede a execução de um comando | O que já foi permitido a ele. Revogar corta novos acessos, e o que ele já copiou continua com ele |
| Um par com controle remoto | Usar o computador como a pessoa | Permissão própria, aviso sempre à vista, atalho para encerrar e registro local | Durante a sessão, ele pode fazer o que a pessoa pode. Só permita para computadores seus |
| Um programa comum no Windows que tenta usar o serviço da tela de login | Responder "Sim" a um aviso e virar administrador | O serviço confere sozinho a chave do par e a senha, e o SYNC só repassa bytes cifrados. Aumentar a lista exige um administrador. O programa e os dados do serviço ficam onde a conta comum não escreve | O serviço conversa pela rede com a conta do sistema: uma falha grave nele valeria pelo computador inteiro. Por isso começa desligado e responde só a pares cadastrados |
| Quem pegou um computador já pareado | Entrar nos outros sem ninguém ver | A entrada sem aceite exige uma senha que não fica guardada nele, com pausa depois de 5 erros. Detalhes em [remote.md](remote.md#entrar-com-senha) | Ele ainda pode pedir acesso, ver o que já foi sincronizado e usar as outras permissões até o pareamento ser removido |
| Uma página ou imagem maliciosa dentro da interface | Rodar código na janela do SYNC | Todo o código da interface vem no aplicativo. A política de conteúdo recusa scripts, estilos, fontes e quadros de fora. Só capas de jogos vêm da internet, de cinco endereços fixos | Uma falha no próprio WebView do sistema |
| Uma interface comprometida | Pedir ações ao sistema | Comandos específicos e tipados, só para a janela principal. Programas e pastas são escolhidos na janela do sistema. Ações de risco pedem confirmação, e a limpeza usa um código de uso único | Pode ler o que a tela mostraria e pedir o que a pessoa poderia pedir |
| Uma atualização falsa | Trocar o aplicativo | O pacote precisa da assinatura feita com a chave do projeto | Quem roubar a chave de publicação. Ela fica nos segredos do GitHub |
| Um programa na mesma conta | Ler os bancos ou usar a sessão | Os segredos ficam no cofre do sistema | Fora do alcance do SYNC: ele tem os mesmos poderes da pessoa |

## Comandos da interface

Os 249 comandos registrados foram revistos em 26/12/2026, já sem os quatro do RustDesk. Os últimos oito tratam do idioma, do reinício, de bancos danificados, da página de opiniões e do arquivo de licenças, e nenhum recebe caminho, endereço ou texto livre.

- `desktop::may_call` decide antes de qualquer comando. A janela principal usa todos. O aviso de acesso remoto usa quatro: consultar, mover, encerrar e ler o idioma. Qualquer outra janela não usa nenhum. Antes, oito comandos sem essa conferência, entre eles o de salvar ajustes, aceitavam qualquer janela do aplicativo.
- Nenhum comando recebe SQL, um programa ou uma linha de comando para o terminal. Caminhos vêm da janela do sistema ou de um item que o SYNC já conhece.
- Uma chave relativa de arquivo do Workspace, um endereço de rede ou uma página recebem validação no Rust.
- Os argumentos de um jogo adicionado à mão vão direto ao programa escolhido, sem passar por um terminal.

A janela principal tem só as permissões do Tauri que usa: ouvir eventos, saber se está visível, minimizada ou maximizada, mover, chamar atenção, ler a versão e atualizar. A leitura de imagens por caminho, menus e bandeja, que vinham no conjunto padrão, saíram.

As notas de uma versão nova vêm da internet e aparecem como texto simples, sem links nem HTML.

## Entrada malformada

`connect/service/tests/hostile.rs` manda 22 mil mensagens cortadas, trocadas ou aleatórias a todos os leitores do protocolo, com um sorteio que se repete. Outro teste manda bytes ao acaso antes do TLS e mensagens hostis depois dele, vindas de um par de verdade. O serviço continua respondendo, não ganha nenhum par e não grava nada fora do lugar. Uma mensagem tem no máximo 192 KiB, e o tamanho é conferido antes de reservar memória.

## Dependências

`node scripts/check-dependencies.mjs` confere falhas conhecidas no npm e no Cargo e as licenças de cada pacote. Uma tarefa semanal no GitHub faz o mesmo quando estiver na branch principal.

Em 26/12/2026, a primeira conferência achou sete avisos de vulnerabilidade em quatro bibliotecas. Todos foram resolvidos com atualização:

| Biblioteca | Problema | Alcance no SYNC |
| --- | --- | --- |
| `serde_json` | Uma mensagem preparada podia esgotar a pilha, e outras duas falhas | A única que lê dados de outros computadores, sempre depois do TLS |
| SQLite, por `rusqlite` | Um banco preparado podia revelar memória do processo | Só abre os bancos do próprio SYNC |
| `quick-xml` | Arquivo preparado podia gastar tempo ou memória demais | Lê arquivos locais das lojas de jogos |
| `cookie` | Repetição de números em processos divididos | Vem com o Tauri. O SYNC não divide processos |

Restam seis avisos sem falha explorável conhecida no SYNC. `chrono`, `proc-macro-error`, `zbus_names`, `zvariant` e `zvariant_derive` não têm mais manutenção. `glib` tem um erro numa função que só existe no Linux e espera a troca da versão pelo Tauri.

As licenças são permissivas, com exceção de cinco pacotes em MPL-2.0, que pede a publicação de mudanças feitas neles. O SYNC não os altera. A fonte Figtree usa a OFL-1.1. Os avisos de licença acompanham os instaladores a partir da próxima versão.

## Riscos aceitos

- Sem assinatura da Apple ou de um certificado do Windows, o sistema avisa ao instalar, e a pessoa não consegue confirmar a origem pelo próprio sistema. O workflow está preparado para assinar quando houver certificados ([ASSINATURA.md](ASSINATURA.md)).
- Alguém na rede local pode atrapalhar o Connect, sem conseguir entrar.
- Entre a última conferência de um arquivo e a ida para a Lixeira há um intervalo muito curto.
- O SYNC não protege contra um programa malicioso já instalado na mesma conta.

## Avisar sobre uma falha

Siga a [política de vulnerabilidades](../SECURITY.md). O aviso é privado, pelo GitHub. Não publique detalhes numa issue aberta.
