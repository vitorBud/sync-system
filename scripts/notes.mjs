// Notas de uma versão, tiradas do CHANGELOG.md. A publicação as usa na página da versão, e o
// aplicativo as mostra em Configurações.
//
//   node scripts/notes.mjs 1.0.0
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

export function notesOf(changelog, version) {
  const lines = changelog.split(/\r?\n/);
  const start = lines.findIndex(line => line.startsWith('## ') && line.slice(3).trim().split(/\s/)[0] === version);
  if (start < 0) return '';
  const end = lines.findIndex((line, index) => index > start && line.startsWith('## '));
  return lines.slice(start + 1, end < 0 ? undefined : end).join('\n').trim();
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const notes = notesOf(readFileSync(new URL('../CHANGELOG.md', import.meta.url), 'utf8'), process.argv[2] ?? '');
  if (!notes) {
    console.error(`O CHANGELOG.md não tem uma seção para a versão ${process.argv[2] ?? '(informe a versão)'}.`);
    process.exit(1);
  }
  console.log(notes);
}
