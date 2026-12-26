# Assinatura dos instaladores

Sem assinatura, o Windows e o macOS avisam que não conhecem quem fez o SYNC. O workflow de publicação já sabe assinar e notarizar, e isso fica desligado até os segredos existirem no repositório. Nenhuma conta foi criada e nada foi comprado.

**Ainda não testado.** As regras de ligar e desligar têm testes automáticos. A assinatura de verdade só pode ser conferida com as contas criadas.

## O que comprar

Preços consultados em 26/12/2026, em dólar ou euro, sem impostos nem câmbio.

| Para | O quê | Custo oficial | Observação |
| --- | --- | --- | --- |
| Mac | Apple Developer Program | [US$ 99 por ano](https://developer.apple.com/programs/) | É o único caminho para notarizar. [A conta grátis não permite](https://v2.tauri.app/distribute/sign/macos/) |
| Windows, opção A | SSL.com: certificado IV, para pessoa física, com eSigner | [US$ 129 por ano](https://www.ssl.com/products/software-integrity/code-signing/iv/) mais [US$ 20 por mês, ou US$ 180 por ano](https://www.ssl.com/guide/esigner-pricing-for-code-signing/) | O workflow está pronto para ele. Confirme com a SSL.com se atende o Brasil antes de pagar |
| Windows, opção B | SignPath Foundation | [Grátis para projetos open source](https://signpath.org/terms) | Exige licença aprovada pela OSI, pode recusar, aprova cada versão à mão e aparece como editora no lugar do seu nome. O workflow precisaria de um ajuste |
| Windows, opção C | Certum Open Source, na nuvem | [€ 49](https://shop.certum.eu/open-source-code-signing-on-simplysign.html) | Pede aprovação num aplicativo de celular. Não achei suporte oficial a uso automático |
| Windows, opção D | Azure Artifact Signing | Cerca de US$ 9,99 por mês | [O Brasil não está na lista de países](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart). O workflow aceita, caso isso mude |

**Recomendação:** comece pela Apple, que resolve o aviso do Mac de uma vez. No Windows, escolha a licença do projeto e peça a vaga na SignPath Foundation. Se ela recusar, use a SSL.com.

Um certificado no Windows mostra quem publicou, e o aviso do SmartScreen pode continuar por um tempo. A Microsoft diz que [a reputação se forma com o uso, e que o certificado EV não pula mais essa etapa](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation).

## Segredos

Ficam em **Settings → Secrets and variables → Actions**, no GitHub. Nunca os coloque num arquivo, numa issue ou numa conversa.

- **Nenhum segredo:** a versão sai como hoje, sem assinatura de editor.
- **Todos de um grupo:** a versão sai assinada e o workflow confere o resultado antes de publicar.
- **Só alguns:** a publicação para e diz qual falta.

### Mac

| Segredo | Conteúdo |
| --- | --- |
| `APPLE_CERTIFICATE` | Certificado **Developer ID Application**, exportado como `.p12` e convertido com `base64 -i certificado.p12` |
| `APPLE_CERTIFICATE_PASSWORD` | Senha escolhida ao exportar o `.p12` |
| `APPLE_API_ISSUER` | Issuer ID, em App Store Connect → Usuários e Acesso → Integrações |
| `APPLE_API_KEY` | Identificador da chave criada nessa tela |
| `APPLE_API_KEY_P8` | Conteúdo do arquivo `.p8`, que a Apple deixa baixar uma vez só |

### Windows, pela SSL.com

| Segredo | Conteúdo |
| --- | --- |
| `ESIGNER_USERNAME` e `ESIGNER_PASSWORD` | A conta da SSL.com |
| `ESIGNER_CREDENTIAL_ID` | Identificador do certificado no eSigner |
| `ESIGNER_TOTP_SECRET` | O código secreto mostrado ao ligar a assinatura automática |

O workflow baixa o programa de assinatura da SSL.com numa versão fixa e confere o resumo do arquivo antes de usar.

### Windows, pela Microsoft

`AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_TENANT_ID`, `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT` e `AZURE_SIGNING_PROFILE`. Use um serviço só: com os segredos dos dois, a publicação para.

## Primeira versão assinada

1. Crie os segredos e publique uma versão pequena, só para isso.
2. No Mac, instale por cima da versão anterior. O macOS pode pedir de novo o acesso às Chaves, à Gravação de Tela e à Acessibilidade, porque a identidade do aplicativo mudou. Os pareamentos precisam continuar.
3. Num Mac que nunca teve o SYNC, baixe pelo navegador e abra. O aviso deve citar só que o arquivo veio da internet.
4. No Windows, abra **Propriedades → Assinaturas Digitais** do instalador e atualize a partir da versão anterior.
5. Registre o resultado em [VALIDACAO.md](VALIDACAO.md).

A chave que assina as atualizações (`TAURI_SIGNING_PRIVATE_KEY`) é outra coisa e já está em uso. Guarde uma cópia dela fora do GitHub: sem ela, quem já tem o SYNC não recebe mais atualizações.
