const pattern = /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?(?:-----END [A-Z0-9 ]*PRIVATE KEY-----|$)|\bhttps?:\/\/[^\s/@]+:[^\s/@]+@[^\s<>"]+|(?:\b(?:token|password|passwd|senha|api[_ -]?key|access[_ -]?key|secret)\s*[:=]\s*|\bBearer\s+)(?:"[^"\n]+"|'[^'\n]+'|[^\s,;]+)/gi;
const locations = /(?:\b[a-z]:[\\/]|\\\\[^\\/\s]+\\|\/(?:Users|home|Volumes|private|var)\/)[^\r\n<>"]+|\[[a-f\d:.]+(?:%[\w.-]+)?\](?::\d{1,5})?|(?<![\w:.])(?:[a-f\d]{0,4}:){2,7}(?:\d{1,3}\.){3}\d{1,3}(?![\w]|\.\d)|(?<![\w.])(?:\d{1,3}\.){3}\d{1,3}(?::\d{1,5})?(?![\w]|\.\d)|(?<![\w:])(?:[a-f\d]{2}[:-]){5}[a-f\d]{2}(?![\w:])|(?<![\w:])[a-f\d:]*:[a-f\d:]*:[a-f\d:]*(?:%[\w.-]+)?(?![\w:])|\b(?:[a-f\d]{8}(?:-[a-f\d]{4}){3}-[a-f\d]{12}|[a-f\d]{64})\b|\b(?:localhost|[\w.-]+\.local):\d{1,5}\b/gi;

export type TextPart =
  | { text: string; kind?: undefined }
  | { text: string; kind: 'endpoint' | 'ipv4' | 'ipv6' | 'mac' | 'path' | 'identifier' }
  | { kind: 'blocked'; text: '' };

function kindFor(value: string): TextPart['kind'] {
  if (/^[a-z]:[\\/]|^\\\\|^\//i.test(value)) return 'path';
  if (value.startsWith('[') || /(?:localhost|\.local):/i.test(value)) return 'endpoint';
  if (/^(?:[a-f\d]{2}[:-]){5}[a-f\d]{2}$/i.test(value)) return 'mac';
  const [address, port] = value.split(':');
  if (address.includes('.')) {
    return address.split('.').every(octet => Number(octet) <= 255) ? port ? 'endpoint' : 'ipv4' : undefined;
  }
  if (value.includes(':')) {
    const ipv6 = value.split('%')[0].replace(/(?:\d{1,3}\.){3}\d{1,3}$/, '0:0');
    const groups = ipv6.split(':');
    if (ipv6.includes(':::') || ipv6.split('::').length > 2 ||
      groups.some(group => group.length > 4)) return undefined;
    if (ipv6.includes('::') ? groups.filter(Boolean).length < 8 : groups.length === 8) return 'ipv6';
    return undefined;
  }
  return 'identifier';
}

export function privateTextParts(text: string): TextPart[] {
  const parts: TextPart[] = [];
  let offset = 0;
  for (const match of text.matchAll(pattern)) {
    parts.push(...locationParts(text.slice(offset, match.index)), { kind: 'blocked', text: '' });
    offset = match.index + match[0].length;
  }
  parts.push(...locationParts(text.slice(offset)));
  return parts;
}

function locationParts(text: string): TextPart[] {
  const parts: TextPart[] = [];
  let offset = 0;
  for (const match of text.matchAll(locations)) {
    const kind = kindFor(match[0]);
    if (!kind || kind === 'blocked') continue;
    if (match.index > offset) parts.push({ text: text.slice(offset, match.index) });
    parts.push({ kind, text: match[0] });
    offset = match.index + match[0].length;
  }
  if (offset < text.length) parts.push({ text: text.slice(offset) });
  return parts;
}

export function maskedText(text: string) {
  return privateTextParts(text).map(part => part.kind ? '••••••••' : part.text).join('');
}
