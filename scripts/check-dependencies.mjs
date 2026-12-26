// Confere vulnerabilidades conhecidas e licenças das dependências do npm e do Cargo.
// Precisa de rede. O cargo-audit é opcional: cargo install cargo-audit --locked
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';

const manifest = 'src-tauri/Cargo.toml';
// Permissivas, ou com reciprocidade só no próprio arquivo (MPL-2.0). A lista não substitui uma análise jurídica.
const accepted = new Set(['0BSD', 'Apache-2.0', 'BSD-1-Clause', 'BSD-2-Clause', 'BSD-3-Clause', 'BSL-1.0', 'CC0-1.0', 'CDLA-Permissive-2.0', 'ISC', 'MIT', 'MIT-0', 'MPL-2.0', 'OFL-1.1', 'Unicode-3.0', 'Unlicense', 'Zlib']);
// Dados usados só para compilar a interface, sem ir para o aplicativo.
const buildOnly = { 'caniuse-lite': 'CC-BY-4.0' };

/** Uma expressão serve se cada parte do AND tem ao menos uma opção aceita. */
function acceptable(license) {
  return license.replace(/[()]/g, '').replaceAll('/', ' OR ').split(/\s+AND\s+/)
    .every(part => part.split(/\s+OR\s+/).some(option => accepted.has(option.trim().replace(/ WITH LLVM-exception$/, ''))));
}

const problems = [];
const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--locked', '--format-version', '1', '--manifest-path', manifest], { encoding: 'utf8', maxBuffer: 1 << 28 }));
const crates = metadata.packages.filter(item => item.source);
for (const { name, version, license } of crates) if (!license || !acceptable(license)) problems.push(`${name} ${version}: licença ${license ?? 'não declarada'}`);

const lock = JSON.parse(readFileSync('package-lock.json', 'utf8'));
let packages = 0;
for (const [path, item] of Object.entries(lock.packages)) {
  if (!path) continue;
  packages++;
  const name = path.slice(path.lastIndexOf('node_modules/') + 13);
  const file = `${path}/package.json`;
  const license = item.license ?? (existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')).license : undefined);
  if (typeof license === 'string' && (acceptable(license) || buildOnly[name] === license && item.dev)) continue;
  problems.push(`${name} ${item.version}: licença ${license ?? 'não declarada'}`);
}
console.log(`Licenças conferidas: ${crates.length} pacotes do Cargo e ${packages} do npm.`);

if (spawnSync('npm', ['audit', '--audit-level=low'], { stdio: 'inherit', shell: process.platform === 'win32' }).status) problems.push('npm audit encontrou vulnerabilidades');
const audit = spawnSync('cargo', ['audit', '--file', 'src-tauri/Cargo.lock'], { encoding: 'utf8' });
if (/no such command/.test(audit.stderr ?? '')) console.log('cargo-audit não está instalado. As falhas conhecidas do Cargo não foram conferidas.');
else if (audit.status) problems.push(`cargo audit:\n${audit.stdout}${audit.stderr}`);
else console.log('cargo audit: nenhuma vulnerabilidade conhecida.');

if (problems.length) {
  console.error(problems.join('\n'));
  process.exitCode = 1;
}
