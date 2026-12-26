# Guia para desenvolvedores

O SYNC é um aplicativo de desktop em Tauri 2. A interface usa React 19 e TypeScript. Todas as regras, permissões e o acesso ao sistema ficam no Rust: a interface só pede.

## Preparar

| Sistema | O que instalar |
| --- | --- |
| Windows | Node.js 22.18 ou mais novo, Rust stable MSVC, Visual Studio Build Tools com C++ e Windows SDK, WebView2 |
| macOS (Apple Silicon) | Node.js 22.18 ou mais novo, Rust stable, Xcode Command Line Tools |

Os detalhes estão nos [pré-requisitos do Tauri](https://v2.tauri.app/start/prerequisites/). No Linux, só a compilação e parte dos testes são avaliadas ([linux.md](linux.md)).

```sh
npm ci
npm run desktop   # o aplicativo
npm run dev       # só a interface, em http://127.0.0.1:1420
```

- Use um comando por vez. O `npm run desktop` já inicia a interface.
- No navegador, nada do sistema funciona.
- **O `npm run desktop` usa a mesma pasta de dados do SYNC instalado.** Para não misturar, rode `npm run desktop -- --config '{"identifier":"com.sync.dev"}'`. No Mac, a chave da Steam continua no mesmo item do cofre: não conecte nem desconecte a conta nesse modo.
- Se o Cargo não for encontrado depois da instalação, abra o terminal ou o editor de novo.

## Verificar

```sh
npm test
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
node scripts/check-dependencies.mjs   # falhas conhecidas e licenças; usa o cargo-audit
```

No Mac, `sh scripts/check-windows.sh` e `sh scripts/check-linux.sh` conferem os tipos dos outros sistemas, sem executar nada. O CI roda os testes no Windows e no macOS a cada envio.

Em computadores com pouca memória, limite a compilação com `CARGO_BUILD_JOBS=2` e os testes com `-- --test-threads=4`.

Os testes usam pastas e bancos temporários. Eles não podem ler a pasta pessoal, a área de transferência, a Lixeira ou o cofre reais.

## Onde fica cada coisa

| Caminho | Conteúdo |
| --- | --- |
| `src/features` | Uma pasta por tela |
| `src/design-system/privacy` | Componentes que ocultam dados sensíveis |
| `src/styles/tokens.css` | Cores, espaços e movimento |
| `src/i18n` | Textos em inglês. O português fica no código |
| `src-tauri/src/connect` | Pareamento, conexão cifrada, transferências, Bridge e internet |
| `src-tauri/src/{memory,clipboard,remote,storage,workspace,games}` | Um módulo por função, com banco próprio quando precisa |
| `src-tauri/src/core` | Ações comuns, automações, avisos e recuperação de bancos |
| `scripts` | Verificações, notas da versão, avisos de licença e assinatura |
| `site` | Página do projeto, estática |

## Leitura

- [Arquitetura](architecture.md), [modelo de ameaças](security.md) e [metas de desempenho](performance.md)
- [Connect](connect.md), [internet](internet.md), [Anywhere e Bridge](anywhere.md), [acesso remoto](remote.md)
- [Memória](memory.md), [área de transferência](clipboard.md), [armazenamento](storage.md), [Workspace](workspace.md), [jogos](games.md), [automações](automations.md)
- [Traduções](i18n.md) e [padrão de movimento](motion-system.md)
- [Testes em computadores reais](VALIDACAO.md), [roadmap](ROADMAP.md) e [progresso](PROGRESSO.md)
- [Como publicar uma versão](RELEASE.md) e [assinatura](ASSINATURA.md)

As regras de contribuição estão em [CONTRIBUTING.md](../CONTRIBUTING.md).
