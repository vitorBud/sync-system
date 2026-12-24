// Markdown das respostas, sem React, para teste direto no Node. O texto vem de um modelo, então
// nada aqui vira HTML nem carrega algo de fora: links aparecem como texto, com o endereço à vista.

export type Inline =
  | { type: 'text' | 'code' | 'strong' | 'em'; text: string }
  /** Nome curto de uma fonte, como f1. */
  | { type: 'source'; name: string };

export type Block =
  | { type: 'paragraph' | 'quote'; content: Inline[] }
  | { type: 'heading'; content: Inline[] }
  | { type: 'list'; ordered: boolean; start: number; items: Inline[][] }
  | { type: 'code'; language: string; text: string }
  | { type: 'table'; head: Inline[][]; rows: Inline[][][] }
  | { type: 'rule' };

const inlinePattern = /(`+)([\s\S]*?[^`])\1(?!`)|\*\*([^\s*](?:[^*]*[^\s*])?)\*\*|(?<![\w*])\*([^\s*](?:[^*]*[^\s*])?)\*(?![\w*])|(?<!\w)_([^\s_](?:[^_]*[^\s_])?)_(?!\w)|!?\[([^\]\n]*)\]\(([^)\s]+)[^)\n]*\)|\[((?:[dfpgi]\d{1,4})(?:\s*[,;]\s*[dfpgi]\d{1,4})*)\]/g;

export function parseInline(text: string): Inline[] {
  const parts: Inline[] = [];
  const push = (value: string) => {
    if (!value) return;
    const last = parts.at(-1);
    if (last?.type === 'text') last.text += value;
    else parts.push({ type: 'text', text: value });
  };
  let offset = 0;
  for (const match of text.matchAll(inlinePattern)) {
    push(text.slice(offset, match.index));
    offset = match.index + match[0].length;
    const [, , code, strong, em, underlined, label, address, names] = match;
    if (code !== undefined) parts.push({ type: 'code', text: code.trim() });
    else if (strong !== undefined) parts.push({ type: 'strong', text: strong });
    else if (em ?? underlined) parts.push({ type: 'em', text: em ?? underlined });
    else if (address !== undefined) push(label && label !== address ? `${label} (${address})` : address);
    else for (const name of names.split(/\s*[,;]\s*/)) parts.push({ type: 'source', name });
  }
  push(text.slice(offset));
  return parts;
}

const cells = (line: string) => line.trim().replace(/^\||\|$/g, '').split('|').map(cell => parseInline(cell.trim()));
const isDivider = (line = '') => line.includes('-') && /^\s*\|?(?:\s*:?-+:?\s*\|)+\s*(?::?-+:?\s*)?$/.test(line);
const listItem = /^\s{0,6}(?:([-*+])|(\d{1,4})[.)])\s+(.*)$/;
const rule = /^\s{0,3}(?:(?:-\s*){3,}|(?:\*\s*){3,}|(?:_\s*){3,})$/;
const fence = /^\s{0,3}(`{3,}|~{3,})\s*([\w+#.-]*)/;

export function parseMarkdown(source: string): Block[] {
  const lines = source.replace(/\r\n?/g, '\n').split('\n');
  const blocks: Block[] = [];
  let paragraph: string[] = [];
  const flush = () => {
    if (paragraph.length) blocks.push({ type: 'paragraph', content: parseInline(paragraph.join('\n')) });
    paragraph = [];
  };
  for (let index = 0; index < lines.length; index++) {
    const line = lines[index];
    const opening = fence.exec(line);
    if (opening) {
      flush();
      const body: string[] = [];
      // Durante a escrita o bloco ainda não fechou: vale até o fim.
      while (++index < lines.length && !lines[index].trim().startsWith(opening[1])) body.push(lines[index]);
      blocks.push({ type: 'code', language: opening[2], text: body.join('\n') });
      continue;
    }
    if (!line.trim()) { flush(); continue; }
    const heading = /^\s{0,3}#{1,6}\s+(.+?)\s*#*$/.exec(line);
    if (heading) { flush(); blocks.push({ type: 'heading', content: parseInline(heading[1]) }); continue; }
    if (rule.test(line)) { flush(); blocks.push({ type: 'rule' }); continue; }
    if (line.includes('|') && isDivider(lines[index + 1])) {
      flush();
      const head = cells(line);
      const rows: Inline[][][] = [];
      index++;
      while (lines[index + 1]?.includes('|')) rows.push(cells(lines[++index]));
      blocks.push({ type: 'table', head, rows });
      continue;
    }
    const item = listItem.exec(line);
    if (item) {
      flush();
      const ordered = item[2] !== undefined;
      const last = blocks.at(-1);
      const previous = lines[index - 1] ?? '';
      if (last?.type === 'list' && last.ordered === ordered && previous.trim()) last.items.push(parseInline(item[3]));
      else blocks.push({ type: 'list', ordered, start: Number(item[2] ?? 1), items: [parseInline(item[3])] });
      continue;
    }
    if (/^\s{0,3}>/.test(line)) {
      flush();
      const quoted = [line];
      while (/^\s{0,3}>/.test(lines[index + 1] ?? '')) quoted.push(lines[++index]);
      blocks.push({ type: 'quote', content: parseInline(quoted.map(text => text.replace(/^\s*>\s?/, '')).join('\n')) });
      continue;
    }
    // A continuação de um item de lista vem recuada.
    const last = blocks.at(-1);
    if (!paragraph.length && last?.type === 'list' && /^\s{2,}\S/.test(line) && lines[index - 1]?.trim()) {
      last.items[last.items.length - 1].push({ type: 'text', text: ' ' }, ...parseInline(line.trim()));
      continue;
    }
    paragraph.push(line);
  }
  flush();
  return blocks;
}

/** Fontes citadas no texto, na ordem e sem repetição. */
export function citedSources(texts: readonly string[]) {
  const names = new Set<string>();
  const read = (parts: Inline[]) => { for (const part of parts) if (part.type === 'source') names.add(part.name); };
  for (const block of texts.flatMap(parseMarkdown)) {
    if (block.type === 'list') block.items.forEach(read);
    else if (block.type === 'table') [block.head, ...block.rows].flat().forEach(read);
    else if (block.type !== 'code' && block.type !== 'rule') read(block.content);
  }
  return [...names];
}
