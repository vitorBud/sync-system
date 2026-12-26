# Como contribuir

Obrigado pelo interesse. Dá para ajudar sem programar: conte um problema, sugira uma melhoria, teste num computador diferente ou corrija uma tradução.

**Licença ainda não escolhida.** Até ela existir, abra uma issue antes de escrever código, para o seu trabalho não ficar parado. As opções estão em [docs/LICENCAS.md](docs/LICENCAS.md).

## Contar um problema ou uma ideia

Procure primeiro nas [issues abertas](https://github.com/vitorBud/sync-system/issues). Depois, use o modelo que combina com o seu caso. Tudo ali é público: apague nomes, endereços, códigos e caminhos antes de enviar uma captura.

Uma falha de segurança vai pelo [canal privado](SECURITY.md).

## Enviar código

1. Combine a mudança numa issue, se ela for além de uma correção pequena.
2. Prepare o ambiente com o [guia para desenvolvedores](docs/desenvolvimento.md).
3. Faça uma mudança por pull request, com testes para o comportamento novo.
4. Rode as verificações do guia.
5. Diga no pull request o que testou, em qual sistema, e o que não conseguiu testar.

## O que não muda

- Os dados ficam no computador da pessoa. Não há telemetria.
- Uma função que compartilha, captura ou envia dados começa desligada e pede permissão por computador.
- Chaves e senhas ficam no cofre do sistema e nunca chegam à interface nem aos registros.
- O SYNC não executa comandos de outro computador e não abre portas na internet sozinho.
- A tela só afirma o que foi confirmado. Um pedido enviado não é um resultado.
- Todo texto existe em português e inglês. Uma tela nova segue o [padrão de movimento](docs/motion-system.md) e funciona pelo teclado.

O resto do processo está em [AGENTS.md](AGENTS.md), que também vale para quem usa um assistente de código. Se você usou um, revise e entenda o resultado antes de enviar.

Todos seguem o [código de conduta](CODE_OF_CONDUCT.md).
