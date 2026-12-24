const fold = (text: string) => text.normalize('NFD').replace(/\p{M}+/gu, '').toLowerCase();

/** Sem acentos nem maiúsculas, como na busca do banco. */
export const normalizeTerm = fold;

/** Onde o termo aparece no texto original, para o destaque. */
export function matchRange(text: string, term?: string): [number, number] | undefined {
  const wanted = fold(term?.trim() ?? '');
  if (!wanted) return;
  const starts: number[] = [];
  let folded = '';
  let position = 0;
  for (const letter of text) {
    const plain = fold(letter);
    for (let index = 0; index < plain.length; index++) starts.push(position);
    folded += plain;
    position += letter.length;
  }
  const found = folded.indexOf(wanted);
  if (found < 0) return;
  return [starts[found], starts[found + wanted.length] ?? text.length];
}
