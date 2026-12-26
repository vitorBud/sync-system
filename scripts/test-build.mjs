// Ajustes de um instalador de teste: o número vira, por exemplo, 0.8.0-teste, que vem antes da
// 0.8.0. Assim, a versão pública aparece como atualização. Sem a chave de atualização.
// Uso: node scripts/test-build.mjs src-tauri/tauri.test.json
import { readFileSync, writeFileSync } from 'node:fs';

const { version } = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'));
writeFileSync(process.argv[2], JSON.stringify({ version: `${version}-teste`, bundle: { createUpdaterArtifacts: false } }));
console.log(`${version}-teste`);
