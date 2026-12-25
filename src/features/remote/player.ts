import type { Notice } from './api';
import { codecOf, readPacket } from './stream';

/** Atraso que o som aceita para não falhar. */
const LEAD = 0.06;
const LATE = 0.35;

/** Transforma os pacotes da sessão em imagem e som. */
export class Player {
  private decoder?: VideoDecoder;
  /** Sem um quadro-chave, os próximos não têm em que se apoiar. */
  private waiting = true;
  private asked = 0;
  private sound?: { context: AudioContext; volume: GainNode; next: number };
  private context: CanvasRenderingContext2D | null;
  private canvas: HTMLCanvasElement;
  private on: { notice: (notice: Notice) => void; size: (width: number, height: number) => void; refresh: () => void };
  muted = false;

  constructor(canvas: HTMLCanvasElement, on: Player['on']) {
    this.canvas = canvas;
    this.on = on;
    this.context = canvas.getContext('2d', { alpha: false, desynchronized: true });
  }

  /** Precisa partir de um clique, senão o sistema não deixa tocar. */
  listen() {
    const context = new AudioContext({ sampleRate: 48_000, latencyHint: 'interactive' });
    const volume = context.createGain();
    volume.connect(context.destination);
    this.sound = { context, volume, next: 0 };
    void context.resume().catch(() => {});
  }

  mute(muted: boolean) {
    this.muted = muted;
    if (this.sound) this.sound.volume.gain.value = muted ? 0 : 1;
  }

  /** A imagem recomeça: outra tela, outro tamanho ou uma volta depois de cair. */
  restart() { this.waiting = true; }

  receive(buffer: ArrayBuffer) {
    const packet = readPacket(buffer);
    if (packet?.kind === 'notice') this.on.notice(packet.notice);
    if (packet?.kind === 'audio') this.play(packet.samples);
    if (packet?.kind === 'video') this.show(packet.key, packet.atUs, packet.data);
  }

  private lose() {
    this.waiting = true;
    const now = performance.now();
    if (now - this.asked < 400) return;
    this.asked = now;
    this.on.refresh();
  }

  private show(key: boolean, timestamp: number, data: Uint8Array<ArrayBuffer>) {
    if (this.waiting && !key) { this.lose(); return; }
    // Este computador não acompanha: melhor pular para o presente.
    if (!key && (this.decoder?.decodeQueueSize ?? 0) > 10) { this.lose(); return; }
    try {
      if (key) {
        const codec = codecOf(data);
        if (!codec) return;
        if (this.decoder?.state !== 'configured' || this.waiting) {
          if (this.decoder && this.decoder.state !== 'closed') this.decoder.close();
          this.decoder = new VideoDecoder({ output: frame => this.draw(frame), error: () => this.lose() });
        }
        this.decoder.configure({ codec, optimizeForLatency: true });
        this.waiting = false;
      }
      this.decoder?.decode(new EncodedVideoChunk({ type: key ? 'key' : 'delta', timestamp, data }));
    } catch { this.lose(); }
  }

  private draw(frame: VideoFrame) {
    const { displayWidth: width, displayHeight: height } = frame;
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
      this.on.size(width, height);
    }
    this.context?.drawImage(frame, 0, 0);
    frame.close();
  }

  private play(samples: DataView) {
    const sound = this.sound;
    const count = Math.floor(samples.byteLength / 4);
    if (!sound || !count || sound.context.state !== 'running') return;
    const buffer = sound.context.createBuffer(2, count, 48_000);
    for (const side of [0, 1]) {
      const data = buffer.getChannelData(side);
      for (let at = 0; at < count; at++) data[at] = samples.getInt16(at * 4 + side * 2, true) / 32768;
    }
    const now = sound.context.currentTime;
    // Atrasado demais ou depois de um silêncio, recomeça perto do presente.
    if (sound.next < now || sound.next > now + LATE) sound.next = now + LEAD;
    const source = sound.context.createBufferSource();
    source.buffer = buffer;
    source.connect(sound.volume);
    source.start(sound.next);
    sound.next += buffer.duration;
  }

  close() {
    if (this.decoder && this.decoder.state !== 'closed') this.decoder.close();
    void this.sound?.context.close().catch(() => {});
    this.sound = undefined;
  }
}
