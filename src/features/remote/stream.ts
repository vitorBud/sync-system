// Pacotes da sessão, sem React, para teste direto no Node.
import type { Message, Notice } from './api';

const HEADER = 10;

export type Packet =
  | { kind: 'video'; key: boolean; atUs: number; data: Uint8Array<ArrayBuffer> }
  | { kind: 'audio'; atUs: number; samples: DataView }
  | { kind: 'notice'; notice: Notice };

/** O backend já conferiu a origem. Um pacote que não dá para ler é ignorado. */
export function readPacket(buffer: ArrayBuffer): Packet | undefined {
  if (buffer.byteLength <= HEADER) return undefined;
  const head = new DataView(buffer);
  const atUs = Number(head.getBigUint64(2, true));
  switch (head.getUint8(0)) {
    case 1: return { kind: 'video', key: head.getUint8(1) === 1, atUs, data: new Uint8Array(buffer, HEADER) };
    case 2: return { kind: 'audio', atUs, samples: new DataView(buffer, HEADER) };
    case 3:
      try { return { kind: 'notice', notice: JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, HEADER))) as Notice }; }
      catch { return undefined; }
    default: return undefined;
  }
}

/** Nome do formato para o decodificador, tirado do SPS que abre cada quadro-chave. */
export function codecOf(data: Uint8Array) {
  for (let at = 0; at + 6 < Math.min(data.length, 512); at++) {
    if (data[at] === 0 && data[at + 1] === 0 && data[at + 2] === 1 && (data[at + 3] & 31) === 7) {
      return 'avc1.' + [...data.subarray(at + 4, at + 7)].map(value => value.toString(16).padStart(2, '0')).join('');
    }
  }
  return undefined;
}

type Area = { left: number; top: number; width: number; height: number };

/** Do ponteiro na janela para 0 a 65535 na imagem, que ocupa o centro da área sem deformar.
 * Fora da imagem, `null`, a não ser que um botão esteja apertado e o arrasto continue. */
export function placeOf(area: Area, image: { width: number; height: number }, x: number, y: number, dragging = false) {
  const scale = Math.min(area.width / image.width, area.height / image.height);
  if (!(scale > 0) || !Number.isFinite(scale)) return null;
  const [width, height] = [image.width * scale, image.height * scale];
  const across = (x - area.left - (area.width - width) / 2) / width;
  const down = (y - area.top - (area.height - height) / 2) / height;
  if (!dragging && (across < 0 || across > 1 || down < 0 || down > 1)) return null;
  const part = (value: number) => Math.round(Math.min(1, Math.max(0, value)) * 65535);
  return { x: part(across), y: part(down) };
}

/** Rolagem em pixels, qualquer que seja a unidade do aparelho. */
export function wheelOf(event: { deltaX: number; deltaY: number; deltaMode: number }) {
  const unit = event.deltaMode === 1 ? 33 : event.deltaMode === 2 ? 600 : 1;
  const step = (value: number) => Math.max(-3000, Math.min(3000, Math.round(value * unit)));
  return { x: step(event.deltaX), y: step(event.deltaY) };
}

const isMove = (message: Message) => message.type === 'gesture' && message.gesture.do === 'move';

/** Envia em ordem, um lote de cada vez. De movimentos seguidos, só o último segue. */
export class Outbox {
  private waiting: Message[] = [];
  private seen = 0;
  private sending = false;
  private send: (messages: Message[], seen: number) => Promise<void>;
  constructor(send: (messages: Message[], seen: number) => Promise<void>) { this.send = send; }

  push(...messages: Message[]) {
    for (const message of messages) {
      const last = this.waiting.at(-1);
      if (last && isMove(last) && isMove(message)) this.waiting.pop();
      this.waiting.push(message);
    }
    void this.pump();
  }

  /** Um pacote foi lido. O backend conta, para a rede não correr na frente da tela. */
  read() {
    if (++this.seen >= 12) void this.pump();
  }

  private async pump() {
    if (this.sending) return;
    this.sending = true;
    try {
      while (this.waiting.length || this.seen >= 12) {
        const messages = this.waiting.splice(0, 200);
        const seen = this.seen;
        this.seen = 0;
        // Durante uma queda, os gestos se perdem: aplicá-los depois seria pior.
        await this.send(messages, seen).catch(() => {});
      }
    } finally { this.sending = false; }
  }
}
