# SYNC

- Sempre que criar ou alterar uma interface, consulte e siga [docs/motion-system.md](docs/motion-system.md). Movimento, transições e feedback fazem parte do padrão de produto em todos os módulos.
- Use os tokens e comportamentos compartilhados. Preserve a preferência de movimento do sistema, o foco por teclado, o funcionamento com movimento reduzido e os sinais reais de estado.
- Registre a validação feita em cada ambiente. Mantenha a aprovação nativa pendente nos sistemas que ainda precisarem de teste.
- Toda informação sensível, credencial, endereço de rede ou identificador de dispositivo apresentado na interface do SYNC deve usar a proteção global em `src/design-system/privacy` e permanecer oculto por padrão. Em cada revisão de código, confira também formulários, atributos, textos acessíveis, erros, painéis e ações de cópia. Chaves privadas ficam no backend e nunca podem ser exibidas ou registradas.
