// Troca, no latest.json, o endereço de cada arquivo pelo de download público da versão.
// O tauri-action grava o endereço da API do GitHub, que aceita só 60 pedidos por hora
// por rede e responde 403 depois disso. O aplicativo então não consegue atualizar.
// Uso: node scripts/update-urls.mjs <latest.json> <arquivos.json> <dono/projeto> <tag>
import { readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

export function publicUrls(manifest, assets, repository, tag) {
  const base = `https://github.com/${repository}/releases/download/${encodeURIComponent(tag)}/`;
  const names = new Map(assets.map(asset => [String(asset.id), asset.name]));
  const platforms = Object.fromEntries(Object.entries(manifest.platforms).map(([platform, entry]) => {
    if (entry.url.startsWith(base)) return [platform, entry];
    const id = entry.url.match(/^https:\/\/api\.github\.com\/repos\/[^/]+\/[^/]+\/releases\/assets\/(\d+)$/)?.[1];
    const name = id && names.get(id);
    if (!name) throw new Error(`O arquivo de ${platform} não foi encontrado nesta versão.`);
    return [platform, { ...entry, url: base + encodeURIComponent(name) }];
  }));
  return { ...manifest, platforms };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [file, assets, repository, tag] = process.argv.slice(2);
  if (!tag) throw new Error('Informe o latest.json, a lista de arquivos, o projeto e a tag.');
  const read = path => JSON.parse(readFileSync(path, 'utf8'));
  writeFileSync(file, JSON.stringify(publicUrls(read(file), read(assets), repository, tag), null, 2));
}
