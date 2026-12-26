// O idioma é escolhido em Configurações e guardado pelo Rust. Ele é lido uma vez, antes de a interface
// carregar: em português nenhum catálogo entra, e trocar de idioma recarrega a janela.
import { invoke, isTauri } from '@tauri-apps/api/core';

export type Language = 'pt' | 'en';

let current: Language = 'pt';
let texts: Record<string, string> = {};
let fromRust: Record<string, string> = {};
let patterns: { find: RegExp; text: string }[] = [];

export const language = () => current;
export const text = (key: string) => texts[key] ?? key;

/** Usado na abertura e nos testes. */
export function use(next: Language, interfaceTexts: Record<string, string> = {}, rustTexts: Record<string, string> = {}) {
  current = next;
  texts = interfaceTexts;
  fromRust = rustTexts;
  patterns = Object.entries(rustTexts).filter(([key]) => /\{\w*\}/.test(key)).map(([key, translated]) => ({
    find: new RegExp(`^${key.split(/\{\w*\}/).map(part => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('(.+?)')}$`),
    text: translated,
  }));
}

export async function loadLanguage() {
  if (!isTauri()) return;
  try {
    if (await invoke<Language>('interface_language') !== 'en') return;
    const [interfaceTexts, rustTexts] = await Promise.all([import('./en.json'), import('./native.en.json')]);
    use('en', interfaceTexts.default, rustTexts.default);
    document.documentElement.lang = 'en-US';
  } catch { /* Sem resposta, a interface abre em português. */ }
}

export async function chooseLanguage(next: Language) {
  await invoke('choose_language', { language: next });
  window.location.reload();
}

/** Mensagem escrita pelo Rust, inclusive as que já estavam guardadas em português. */
export function rustText(message: string): string {
  const exact = fromRust[message];
  if (exact) return exact;
  for (const { find, text } of patterns) {
    const values = find.exec(message)?.slice(1).map(rustText);
    if (values) return text.replace(/\{\w*\}/g, () => values.shift() ?? '');
  }
  return message;
}

/** Campos curtos que o Rust preenche. Os outros textos curtos podem ser nomes dados pela pessoa. */
const labels = new Set(['title', 'status', 'origin', 'category', 'sourceLabel', 'tool', 'detail', 'format']);

/** Traduz as mensagens de uma resposta. Só frases completas e campos conhecidos são tocados. */
export function rustAnswer<T>(value: T, field = ''): T {
  if (current === 'pt') return value;
  if (typeof value === 'string') {
    return (labels.has(field) || /^[\p{Lu}“].*[.…]$/u.test(value) ? rustText(value) : value) as T;
  }
  if (Array.isArray(value)) value.forEach((item, index) => { value[index] = rustAnswer(item, field); });
  else if (value && Object.getPrototypeOf(value) === Object.prototype) {
    const record = value as Record<string, unknown>;
    for (const key of Object.keys(record)) record[key] = rustAnswer(record[key], key);
  }
  return value;
}

/** “a, b e c” no idioma da interface. */
export const listed = (items: string[]) => new Intl.ListFormat(current === 'en' ? 'en-US' : 'pt-BR').format(items);
export const and = () => current === 'en' ? ' and ' : ' e ';
