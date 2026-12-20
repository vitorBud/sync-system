# Changelog

## 0.2.1 · SYNC Anywhere · 20/12/2026

Primeira versão distribuída da série 0.2. A 0.2.0 não foi publicada, porque um teste falhou no macOS.

- Rotas privadas configuráveis por pareamento, com preferência pela LAN e presença autenticada.
- Pesquisa compartilhada, metadados atualizados e transferências usando a rota autenticada disponível. Cópias conhecidas continuam consultáveis offline.
- SYNC Bridge com destinos locais autorizados, histórico de pedidos e verificação posterior da comunicação. A opção de acesso encaminha ao RustDesk quando o destino responde.
- Busca compartilhada avisa quando falta escolher uma pasta, quando uma fonte mudou e quando a Memória está desativada. Salvar arquivos ou projetos exige uma fonte.
- Uma falha interna na origem deixou de ser interpretada como revogação, o que apagava permissões e cópias no outro computador. As duas máquinas precisam desta versão.
- Acrescentar fontes ao compartilhamento mantém a cópia já recebida disponível para pesquisa.
- Diagnóstico de rota nas telas existentes e migração do Connect que preserva dispositivos, permissões e checkpoints.
- Contratos de dispositivos, Memory, despertar e transferências preparados para a futura integração do SYNC Assistant.

O Anywhere e o Bridge ainda precisam de validação em redes diferentes e em equipamentos reais. O banco do Connect passa para um formato que a 0.1.13 não abre. Os testes pendentes estão na [verificação para publicar](docs/anywhere.md#checklist-da-v020).
