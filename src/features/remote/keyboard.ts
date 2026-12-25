// Teclado de uma sessão, sem React, para teste direto no Node.
//
// Letras seguem como texto já composto, então acentos e layouts diferentes funcionam. O resto segue
// pela posição da tecla. Shift, Ctrl, Alt e ⌘ esperam: só são apertados lá quando acompanham uma
// tecla ou um clique, e não quando serviram para escrever um caractere aqui.
import type { Gesture, Platform } from './api';

type Key = Pick<KeyboardEvent, 'code' | 'key' | 'repeat' | 'ctrlKey' | 'altKey' | 'metaKey' | 'isComposing'> & {
  altGraph?: boolean;
};

const MODIFIER = /^(Shift|Control|Alt|Meta)(Left|Right)$/;
/** As mesmas teclas aceitas pelo outro lado. Energia, volume e mídia ficam de fora. */
const KNOWN = new RegExp('^(Key[A-Z]|Digit\\d|F([1-9]|1[0-2])|Arrow(Left|Right|Up|Down)|(Shift|Control|Alt|Meta)(Left|Right)'
  + '|Numpad(\\d|Decimal|Multiply|Add|Subtract|Divide|Enter|Equal|Comma)|Bracket(Left|Right)|Page(Up|Down)'
  + '|Intl(Backslash|Ro|Yen)|Minus|Equal|Backslash|Semicolon|Quote|Backquote|Comma|Period|Slash|Enter|Tab|Space|Backspace'
  + '|Escape|CapsLock|ContextMenu|Home|End|Insert|Delete|PrintScreen|NumLock)$');

export type Options = {
  /** Todas as teclas pela posição, para jogos. */
  physical: boolean;
  /** Troca Ctrl e ⌘, para os atalhos conhecidos valerem do outro lado. */
  swap: boolean;
  /** Este computador é um Mac. */
  mac: boolean;
};

export class Keyboard {
  options: Options;
  /** Apertadas aqui, com o que já foi feito delas. */
  private modifiers = new Map<string, 'waiting' | 'sent' | 'spent'>();
  private held = new Set<string>();
  private emit: (gesture: Gesture) => void;
  constructor(emit: (gesture: Gesture) => void, options: Options) {
    this.emit = emit;
    this.options = options;
  }

  private key(code: string, down: boolean) {
    const swapped = this.options.swap ? code.replace(/^(Control|Meta)/, name => name === 'Control' ? 'Meta' : 'Control') : code;
    this.emit({ do: 'key', code: swapped, down });
  }

  /** Aperta lá o que está apertado aqui, antes de uma tecla ou de um clique. */
  arm() {
    for (const [code, state] of this.modifiers) {
      if (state === 'sent') continue;
      this.key(code, true);
      this.modifiers.set(code, 'sent');
    }
  }

  /** Verdadeiro quando a tecla foi tratada e não deve agir aqui. Falso deixa o texto se formar. */
  down(event: Key): boolean {
    const { code } = event;
    if (event.isComposing || event.key === 'Dead' || event.key === 'Process') return false;
    if (MODIFIER.test(code)) {
      if (!this.modifiers.has(code)) {
        this.modifiers.set(code, 'waiting');
        if (this.options.physical) this.arm();
      }
      return true;
    }
    if (!KNOWN.test(code)) return [...event.key].length !== 1;
    const plain = !event.ctrlKey && !event.metaKey && !event.altKey;
    const composed = plain || event.altGraph || (this.options.mac && event.altKey && !event.ctrlKey && !event.metaKey);
    if (!this.options.physical && composed && code !== 'Space' && [...event.key].length === 1) {
      for (const [modifier, state] of this.modifiers) if (state === 'waiting') this.modifiers.set(modifier, 'spent');
      return false;
    }
    this.arm();
    this.key(code, true);
    // O macOS não avisa quando uma tecla é solta com ⌘ apertado.
    if (this.options.mac && event.metaKey) this.key(code, false);
    else this.held.add(code);
    return true;
  }

  up(event: Pick<KeyboardEvent, 'code'>) {
    const { code } = event;
    const state = this.modifiers.get(code);
    if (state) {
      this.modifiers.delete(code);
      // Sozinha, a tecla também tem função, como abrir o menu Iniciar. Shift não tem.
      if (state === 'waiting' && !code.startsWith('Shift')) { this.key(code, true); this.key(code, false); }
      if (state === 'sent') this.key(code, false);
    } else if (this.held.delete(code)) this.key(code, false);
  }

  /** Texto formado aqui, com acentos e tudo. */
  text(value: string) {
    const letters = [...value.replace(/[\u0000-\u001f\u007f-\u009f]/g, '')];
    for (let at = 0; at < letters.length; at += 32) this.emit({ do: 'text', text: letters.slice(at, at + 32).join('') });
  }

  /** Solta tudo. Ao perder o foco, o aviso de tecla solta não chega. */
  release() {
    for (const code of this.held) this.key(code, false);
    for (const [code, state] of this.modifiers) if (state === 'sent') this.key(code, false);
    this.held.clear();
    this.modifiers.clear();
  }

  /** Atalho que este sistema não deixa chegar ao SYNC. Os nomes já são os do outro lado. */
  chord(codes: readonly string[]) {
    this.release();
    for (const code of codes) this.emit({ do: 'key', code, down: true });
    for (const code of [...codes].reverse()) this.emit({ do: 'key', code, down: false });
  }
}

export function chordsFor(platform: Platform): { label: string; codes: readonly string[] }[] {
  return platform === 'macos' ? [
    { label: '⌘ Tab · trocar de aplicativo', codes: ['MetaLeft', 'Tab'] },
    { label: '⌘ Espaço · busca', codes: ['MetaLeft', 'Space'] },
    { label: '⌘ Q · fechar aplicativo', codes: ['MetaLeft', 'KeyQ'] },
    { label: '⌥ ⌘ Esc · forçar encerrar', codes: ['AltLeft', 'MetaLeft', 'Escape'] },
  ] : [
    { label: 'Alt + Tab · trocar de janela', codes: ['AltLeft', 'Tab'] },
    { label: 'Windows · menu Iniciar', codes: ['MetaLeft'] },
    { label: 'Alt + F4 · fechar janela', codes: ['AltLeft', 'F4'] },
    { label: 'Ctrl + Shift + Esc · gerenciador', codes: ['ControlLeft', 'ShiftLeft', 'Escape'] },
  ];
}
