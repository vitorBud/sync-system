// Textos da interface. O código continua em português; esta ferramenta acha cada texto, confere se
// ele tem tradução em src/i18n/en.json e, na compilação, o troca por uma consulta ao catálogo.
//
//   node scripts/texts.mjs          lista o que falta e o que sobra
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';

const root = fileURLToPath(new URL('..', import.meta.url));
const read = path => JSON.parse(readFileSync(join(root, path), 'utf8'));
export const catalog = () => read('src/i18n/en.json');
/** Parecem texto, mas são identificadores, consultas ou nomes que não se traduzem. */
const technical = new Set(read('src/i18n/technical.json'));
// Fora da interface por enquanto (docs/PROGRESSO.md).
const outside = /src\/(features\/assistant\/|i18n\/|features\/memory\/syncMindScene|components\/layout\/Icon\.tsx)/;

const quietAttributes = /^(className|type|id|htmlFor|role|name|key|d|viewBox|style|href|src|rel|target|data-.*|aria-(controls|labelledby|describedby|live|current|haspopup|keyshortcuts|activedescendant|owns|autocomplete)|autoComplete|inputMode|method|icon|kind|tone|variant|store|scope)$/;
const quietCalls = /(^|\.)(invoke|listen|emit|emitTo|querySelector|querySelectorAll|closest|matches|matchMedia|addEventListener|removeEventListener|dispatchEvent|getElementById|createElement|setAttribute|getAttribute|removeAttribute|hasAttribute|toggleAttribute|getItem|setItem|removeItem|setProperty|getPropertyValue|getContext|startsWith|endsWith|includes|indexOf|split|join|test|animate|append|getExtension|getUniformLocation|getAttribLocation|supports)$/;

/** Cores, medidas, comandos, eventos e nomes internos nunca são texto. */
const internal = /^(#[0-9a-f]{3,8}|[a-z0-9]+(?:[_:][\w:-]*)+|[a-z]+[A-Z]\w*|[a-z0-9-]*\{\d+\}[a-z0-9-]*|[a-z]+(?:[-.][a-z0-9]+)+|url\(.*|https?:.*)$/;
const words = text => /\p{L}{2,}/u.test(text.replace(/\{\d+\}/g, ''));
const collapse = text => text.replace(/\s+/g, ' ').trim();
const entities = { nbsp: '\u00a0', amp: '&', lt: '<', gt: '>', quot: '"' };

function inType(node) {
  for (let at = node.parent; at; at = at.parent) if (ts.isTypeNode(at)) return true;
  return false;
}

/** Num campo que costuma ter um código, só conta o que tem cara de palavra escrita. */
const worded = node => /^\p{Lu}\p{Ll}|\s|[À-ú]/u.test(node.text ?? '');

/** O texto está num lugar que a pessoa pode ver? */
function visible(node) {
  const { parent } = node;
  if (inType(node)) return false;
  if (ts.isImportDeclaration(parent) || ts.isExportDeclaration(parent) || ts.isExternalModuleReference(parent)) return false;
  if ((ts.isPropertyAssignment(parent) || ts.isPropertySignature(parent) || ts.isPropertyDeclaration(parent) || ts.isEnumMember(parent)) && parent.name === node) return false;
  if (ts.isPropertyAssignment(parent) && /^(id|kind|type|key|state|tone|icon|store|code|event|view|name)$/.test(parent.name.getText()) && !worded(node)) return false;
  if (ts.isElementAccessExpression(parent) || ts.isCaseClause(parent)) return false;
  if (ts.isBinaryExpression(parent) && /^(===|!==|==|!=|in)$/.test(parent.operatorToken.getText())) return false;
  for (let at = node; at.parent; at = at.parent) {
    if (ts.isJsxAttribute(at)) return !quietAttributes.test(at.name.getText()) || (/^(kind|name)$/.test(at.name.getText()) && worded(node));
    if (ts.isCallExpression(at.parent) && at.parent.arguments.includes(at)) {
      if (ts.isImportCall?.(at.parent) || at.parent.expression.kind === ts.SyntaxKind.ImportKeyword) return false;
      if (quietCalls.test(at.parent.expression.getText()) && at === node) return false;
    }
    if (ts.isTemplateSpan(at.parent) && at.parent.expression === at) return true;
    if (ts.isJsxExpression(at) && !ts.isJsxAttribute(at.parent)) return true;
    if (ts.isStatement(at) || ts.isArrowFunction(at)) return true;
  }
  return true;
}

/** O que o JSX mostra deste trecho: linhas aparadas, sem as quebras do código. */
function jsxText(raw) {
  const lines = raw.replace(/&(\w+);/g, (all, name) => entities[name] ?? all).split(/\r?\n/);
  return lines.map((line, index) => {
    let text = line.replace(/\t/g, ' ');
    if (index) text = text.trimStart();
    if (index < lines.length - 1) text = text.trimEnd();
    return text;
  }).filter(Boolean).join(' ');
}

const around = text => [text.slice(0, text.length - text.trimStart().length), text.trimStart().slice(text.trim().length)];

/** Troca os textos conhecidos de um arquivo. `seen` recebe todos os textos encontrados. */
export function compile(code, file, known, seen = () => {}) {
  const source = ts.createSourceFile(file, code, ts.ScriptTarget.Latest, true, file.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  let changed = false;
  const line = node => source.getLineAndCharacterOfPosition(node.getStart()).line + 1;
  const found = (text, node) => {
    if (!words(text) || internal.test(text) || technical.has(text)) return false;
    seen(text, line(node));
    const hit = Object.hasOwn(known, text);
    changed ||= hit;
    return hit;
  };
  const quote = text => JSON.stringify(text);

  const inner = node => {
    let out = '';
    let at = node.getStart();
    node.forEachChild(child => {
      const start = child.getStart();
      if (start < at) return;
      out += code.slice(at, start) + print(child);
      at = child.end;
    });
    return out + code.slice(at, node.end);
  };

  /** Os filhos de um elemento viram uma frase só quando há texto entre eles. */
  const children = nodes => {
    if (!nodes.length) return '';
    const parts = nodes.map(node => ts.isJsxText(node) ? { text: jsxText(node.text) }
      : ts.isJsxExpression(node) && !node.expression ? { text: '' }
      : ts.isJsxExpression(node) && ts.isStringLiteral(node.expression) ? { text: node.expression.text } : { node });
    // Um ícone nas pontas não faz parte da frase.
    const blank = part => part.node ? ts.isJsxSelfClosingElement(part.node) : !part.text.trim();
    const edge = list => { let count = 0; while (count < list.length && blank(list[count])) count++; return count; };
    const [first, last] = [edge(parts), parts.length - edge([...parts].reverse())];
    if (first < last && (first || last < parts.length) && parts.slice(0, first).concat(parts.slice(last)).some(part => part.node)) {
      const side = list => list.map(node => ts.isJsxText(node) ? node.getFullText() : print(node)).join('');
      const middle = children(nodes.slice(first, last));
      return side(nodes.slice(0, first)) + middle + side(nodes.slice(last));
    }
    let key = '';
    let index = 0;
    for (const part of parts) key += part.node ? `{${index++}}` : part.text;
    const [before, after] = around(key);
    const plain = parts.some(part => !part.node && words(part.text));
    if (plain && found(collapse(key), nodes.find(node => ts.isJsxText(node) && node.text.trim()) ?? nodes[0])) {
      const values = parts.filter(part => part.node).map(({ node }) =>
        ts.isJsxExpression(node) ? `(${node.dotDotDotToken ? '' : print(node.expression)})` : print(node));
      const call = values.length ? `__x(${[quote(collapse(key)), ...values].join(', ')})` : `__t(${quote(collapse(key))})`;
      return `${before ? `{${quote(before)}}` : ''}{${call}}${after ? `{${quote(after)}}` : ''}`;
    }
    let out = '';
    for (const node of nodes) out += ts.isJsxText(node) ? node.getFullText() : print(node);
    return out;
  };

  const print = node => {
    if (ts.isJsxElement(node) || ts.isJsxFragment(node)) {
      const [open, close] = ts.isJsxElement(node) ? [node.openingElement, node.closingElement] : [node.openingFragment, node.closingFragment];
      return print(open) + children(node.children) + code.slice(close.getStart(), close.end);
    }
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
      const text = collapse(node.text);
      if (visible(node) && found(text, node)) {
        const [before, after] = around(node.text);
        const call = [before && quote(before), `__t(${quote(text)})`, after && quote(after)].filter(Boolean).join(' + ');
        if (ts.isJsxAttribute(node.parent)) return `{${call}}`;
        return before || after ? `(${call})` : call;
      }
      return code.slice(node.getStart(), node.end);
    }
    if (ts.isTemplateExpression(node) && !ts.isTaggedTemplateExpression(node.parent)) {
      const raw = node.head.text + node.templateSpans.map((span, index) => `{${index}}${span.literal.text}`).join('');
      if (visible(node) && found(collapse(raw), node)) {
        const [before, after] = around(raw);
        const call = `__t(${[quote(collapse(raw)), ...node.templateSpans.map(span => `(${print(span.expression)})`)].join(', ')})`;
        return before || after ? `(${[before && quote(before), call, after && quote(after)].filter(Boolean).join(' + ')})` : call;
      }
    }
    return inner(node);
  };

  const body = source.statements.map(statement => code.slice(statement.pos, statement.getStart()) + print(statement)).join('');
  if (!changed) return code;
  const tail = code.slice(source.statements.at(-1)?.end ?? 0);
  const imports = [['__t', 'runtime'], ['__x', 'phrase']].filter(([name]) => body.includes(`${name}(`))
    .map(([name, from]) => `import { ${name} } from ${quote(`/src/i18n/${from}`)};\n`).join('');
  return `${imports}${body}${tail}`;
}

export function sources() {
  const files = [];
  const walk = folder => {
    for (const name of readdirSync(folder)) {
      const path = join(folder, name);
      if (statSync(path).isDirectory()) walk(path);
      else if (/\.tsx?$/.test(name) && !/\.test\.ts$/.test(name)) files.push(path);
    }
  };
  walk(join(root, 'src'));
  return files.filter(path => !outside.test(path.split(sep).join('/')));
}

/** Todos os textos da interface, com o primeiro lugar em que aparecem. */
export function collect() {
  const all = new Map();
  for (const path of sources()) {
    const name = relative(root, path).split(sep).join('/');
    compile(readFileSync(path, 'utf8'), path, {}, (text, line) => { if (!all.has(text)) all.set(text, `${name}:${line}`); });
  }
  return all;
}

/** Textos do catálogo usados em comparações, onde a troca mudaria o comportamento. */
export function compared() {
  const known = catalog();
  const found = [];
  for (const path of sources()) {
    const source = ts.createSourceFile(path, readFileSync(path, 'utf8'), ts.ScriptTarget.Latest, true, path.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
    const walk = node => {
      if (ts.isStringLiteralLike(node) && Object.hasOwn(known, collapse(node.text))) {
        const { parent } = node;
        const asked = ts.isCallExpression(parent) && /\.(startsWith|endsWith|includes|indexOf|get|has)$/.test(parent.expression.getText());
        const same = ts.isBinaryExpression(parent) && /^[!=]==?$/.test(parent.operatorToken.getText());
        if (same || asked || ts.isCaseClause(parent) || ts.isElementAccessExpression(parent)) {
          found.push(`${relative(root, path)}:${source.getLineAndCharacterOfPosition(node.getStart()).line + 1} ${node.text}`);
        }
      }
      ts.forEachChild(node, walk);
    };
    walk(source);
  }
  return found;
}

/** Usado pelo Vite antes do React. */
export function texts() {
  let known;
  return {
    name: 'sync-texts',
    enforce: 'pre',
    buildStart() { known = catalog(); },
    transform(code, id) {
      const [path] = id.split('?');
      if (!/\/src\/.*\.tsx?$/.test(path) || outside.test(path)) return null;
      const out = compile(code, path, known ??= catalog());
      return out === code ? null : { code: out, map: null };
    },
  };
}

/** Apaga comentários, testes e chamadas que só escrevem no terminal, e devolve os textos do que sobra. */
export function rustLiterals(code) {
  const token = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|b?r(#*)"[\s\S]*?"\1|b?"((?:[^"\\]|\\[\s\S])*)"|b?'(?:[^'\\\n]|\\[^\n]{1,8}?)'|(?:\be?println!|\bpanic!|\bunreachable!|\bassert\w*!|\bdebug_assert\w*!|\.expect)\s*\(|#\[cfg\(test\)\]\s*(?:pub(?:\(\w+\))?\s+)?mod\s+\w+\s*\{|[(){}]/g;
  const found = [];
  const quiet = [];
  let depth = 0;
  for (let hit; (hit = token.exec(code));) {
    const [text] = hit;
    const last = text.at(-1);
    if (/^(\/\/|\/\*|b?'|b"|b?r#*")/.test(text)) continue;
    if (hit[2] !== undefined) {
      if (!quiet.length) {
        const value = hit[2].replace(/\\\r?\n\s*/g, '').replace(/\\(["\\])/g, '$1').replace(/\\n/g, '\n');
        found.push({ text: value, line: code.slice(0, hit.index).split('\n').length });
      }
    } else if (last === '(' || last === '{') {
      depth++;
      if (text.length > 1) quiet.push(depth);
    } else {
      if (quiet.at(-1) === depth) quiet.pop();
      depth--;
    }
  }
  return found;
}

export const nativeCatalog = () => read('src/i18n/native.en.json');
/** Frases que o Rust pode mostrar. Nomes técnicos, consultas e caminhos ficam de fora. */
const sentence = text => !technical.has(text) && !/^\s*(SELECT|INSERT|UPDATE|DELETE|CREATE|ALTER|WITH|PRAGMA|https?:|--)/i.test(text)
  && (/^[\p{Lu}“{].*[.…?]$/u.test(text) || /[À-ÖØ-öø-ú]/.test(text));

/** Todos os textos do Rust: os que são frases e o conjunto completo, para achar tradução sem uso. */
export function collectNative() {
  const needed = new Map();
  const present = new Set();
  const walk = folder => {
    for (const name of readdirSync(folder)) {
      const path = join(folder, name);
      if (statSync(path).isDirectory()) { if (!/^(tests|assistant)$/.test(name)) walk(path); continue; }
      if (!name.endsWith('.rs') || /test/.test(name)) continue;
      const where = relative(root, path).split(sep).join('/');
      for (const { text, line } of rustLiterals(readFileSync(path, 'utf8'))) {
        present.add(text);
        if (sentence(text) && !needed.has(text)) needed.set(text, `${where}:${line}`);
      }
    }
  };
  walk(join(root, 'src-tauri/src'));
  return { needed, present };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const known = catalog();
  const all = collect();
  const rust = collectNative();
  const translated = nativeCatalog();
  const missing = [...all].filter(([text]) => !Object.hasOwn(known, text))
    .concat([...rust.needed].filter(([text]) => !Object.hasOwn(translated, text)));
  const unused = Object.keys(known).filter(text => !all.has(text))
    .concat(Object.keys(translated).filter(text => !rust.present.has(text)));
  for (const [text, where] of missing) console.log(`falta   ${where}  ${text}`);
  for (const text of unused) console.log(`sobra   ${text}`);
  console.log(`${all.size} textos da interface e ${Object.keys(translated).length} do Rust, ${missing.length} sem tradução, ${unused.length} sem uso.`);
  process.exitCode = missing.length || unused.length ? 1 : 0;
}
