// Junta os avisos de licença do que vai dentro do aplicativo. O texto acompanha os instaladores.
// Uso: node scripts/notices.mjs src-tauri/THIRD-PARTY.txt
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const legal = /^(licen[cs]e|copying|notice|copyright|unlicense|ofl)([-_.].*)?$/i;
const read = folder => !existsSync(folder) ? [] : readdirSync(folder, { withFileTypes: true })
  .filter(entry => entry.isFile() && legal.test(entry.name)).map(entry => readFileSync(join(folder, entry.name), 'utf8').replaceAll('\r\n', '\n').trim()).filter(Boolean);

/** Só o que é ligado ao programa: sem ferramentas de compilação e sem os pacotes dos testes. */
function crates() {
  const found = new Map();
  for (const target of ['x86_64-pc-windows-msvc', 'aarch64-apple-darwin']) {
    const { packages, resolve } = JSON.parse(execFileSync('cargo', ['metadata', '--locked', '--format-version', '1', '--filter-platform', target, '--manifest-path', 'src-tauri/Cargo.toml'],
      { encoding: 'utf8', maxBuffer: 1 << 28 }));
    const [byId, nodes] = [new Map(packages.map(item => [item.id, item])), new Map(resolve.nodes.map(node => [node.id, node]))];
    const visit = id => {
      for (const dep of nodes.get(id).deps) {
        if (!dep.dep_kinds.some(kind => kind.kind === null) || found.has(dep.pkg)) continue;
        found.set(dep.pkg, byId.get(dep.pkg));
        visit(dep.pkg);
      }
    };
    visit(resolve.root);
  }
  return [...found.values()].map(item => ({ name: item.name, version: item.version, license: item.license, home: item.repository ?? item.homepage, texts: read(dirname(item.manifest_path)) }));
}

function modules() {
  const { packages } = JSON.parse(readFileSync('package-lock.json', 'utf8'));
  return Object.entries(packages).filter(([path, item]) => path && !item.dev && !item.optional).map(([path, item]) => {
    const own = JSON.parse(readFileSync(join(path, 'package.json'), 'utf8'));
    return { name: own.name, version: item.version, license: item.license ?? own.license, home: typeof own.repository === 'string' ? own.repository : own.repository?.url, texts: read(path) };
  });
}

const items = [...modules(), ...crates()].sort((a, b) => a.name.localeCompare(b.name, 'en') || a.version.localeCompare(b.version, 'en'));
if (items.length < 100) throw new Error('A lista de dependências está incompleta.');
const groups = new Map();
for (const item of items) for (const text of item.texts) groups.set(text, [...groups.get(text) ?? [], `${item.name} ${item.version}`]);
const rule = '\n\n' + '-'.repeat(72) + '\n\n';
const body = [
  'SYNC System\n\nO SYNC inclui os programas livres abaixo. Cada um mantém a própria licença.\nSYNC includes the free software listed below. Each one keeps its own license.\n\nTambém fazem parte · Also included: Rust standard library (MIT OR Apache-2.0), SQLite (public domain).',
  items.map(item => `${item.name} ${item.version} · ${item.license}${item.home ? ` · ${item.home}` : ''}`).join('\n'),
  ...[...groups].map(([text, names]) => `${names.join(', ')}\n\n${text}`),
].join(rule) + '\n';
writeFileSync(process.argv[2], body);
const without = items.filter(item => !item.texts.length);
console.log(`${items.length} pacotes, ${groups.size} textos, ${Math.round(Buffer.byteLength(body) / 1024)} KiB. Sem arquivo de licença no pacote: ${without.length}.`);
if (without.length) console.log(without.map(item => `${item.name} (${item.license})`).join(', '));
