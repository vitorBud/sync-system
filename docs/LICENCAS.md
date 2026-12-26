# Escolha da licença

O código está público, mas ainda não tem licença. Sem ela, outras pessoas podem ler o projeto e não têm permissão para usar, mudar ou distribuir. A escolha é de quem criou o SYNC, por isso o arquivo `LICENSE` ainda não existe.

Isto é um resumo para ajudar na decisão, e não orientação jurídica.

## Comparação

| | MIT | Apache-2.0 | MPL-2.0 | GPL-3.0 | AGPL-3.0 |
| --- | --- | --- | --- | --- | --- |
| Usar, mudar e vender | Sim | Sim | Sim | Sim | Sim |
| Alguém pode lançar uma versão fechada | Sim | Sim | Sim, mas os arquivos do SYNC que mudar continuam abertos | Não | Não |
| Quem oferece como serviço precisa abrir o código | Não | Não | Não | Não | Sim |
| Trata de patentes | Não | Sim | Sim | Sim | Sim |
| Diz que o nome do projeto não vem junto | Não | Sim | Sim | Permite acrescentar | Permite acrescentar |
| Facilidade para receber ajuda | Alta | Alta | Média | Média | Menor |

Os textos oficiais estão em [choosealicense.com](https://choosealicense.com/licenses/) e na [lista da OSI](https://opensource.org/licenses).

## Dependências

As cinco opções são compatíveis com o que o SYNC usa hoje: 728 pacotes do Rust e 136 do npm, contando ferramentas e outros sistemas. Quase todos usam licenças permissivas.

- Cinco pacotes do Rust usam MPL-2.0. Ela pede que mudanças nesses pacotes sejam publicadas, e o SYNC não os altera.
- A fonte Figtree usa OFL-1.1, que permite distribuir junto com o aplicativo.
- Várias licenças pedem que o aviso delas acompanhe o programa. A partir da próxima versão, os instaladores levam esse arquivo, aberto em **Configurações → Licenças de terceiros**.
- `node scripts/check-dependencies.mjs` recusa um pacote com licença fora da lista aceita.

O RustDesk é um programa separado, que o SYNC só abre. A licença dele não alcança o código do SYNC.

## Recomendação: Apache-2.0

- Qualquer pessoa pode usar e contribuir, sem precisar de advogado para entender.
- Quem contribui também concede o uso das patentes que tiver sobre aquele código. A MIT não fala disso.
- Deixa claro que o nome SYNC não faz parte da licença.
- Já é comum entre os pacotes que o SYNC usa.
- Atende ao pedido de licença aberta da assinatura gratuita descrita em [ASSINATURA.md](ASSINATURA.md).

**Escolha a GPL-3.0** se o mais importante for impedir que alguém lance uma versão fechada do SYNC. O custo é afastar algumas empresas e limitar o uso do código em outros projetos.

## Antes de decidir

- Quem publica uma licença precisa ser dono do código. O histórico tem dois nomes de autor muito parecidos. Se outra pessoa escreveu alguma parte, ela precisa concordar.
- Versões já publicadas com uma licença aberta continuam com ela, mesmo que o projeto mude depois.
- Vender uma versão com outra licença no futuro é possível enquanto todo o código for seu. Com contribuições de outras pessoas, você precisaria da permissão delas. A SignPath não aceita projetos com licença comercial paralela.

Depois da escolha, faltam três passos: criar o `LICENSE` com o texto oficial, preencher o campo `license` em `package.json` e `src-tauri/Cargo.toml` e trocar o aviso do `README.md` e do `CONTRIBUTING.md`.
