// Chamado pelo código que scripts/texts.mjs gera na compilação. Não use à mão: escreva o texto em
// português no lugar dele e a tradução em en.json.
import { text } from './language.ts';

export const __t = (key: string, ...values: unknown[]) => values.length
  ? text(key).replace(/\{(\d+)\}/g, (_, index: string) => String(values[Number(index)]))
  : text(key);
