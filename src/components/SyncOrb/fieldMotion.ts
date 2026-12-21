// Ritmo da esfera da Visão Geral. Funções puras: o shader e os cabos do mapa usam o mesmo estado.
// Unidades do shader: origem no centro do canvas, y para cima, altura do canvas = 1.

/** Intervalo entre duas batidas de sincronização, em segundos. */
export const SYNC_BEAT = 6;
/** Primeira batida logo depois de a tela abrir. */
const FIRST_BEAT = 2.5;
/** Raio vertical da esfera em repouso. */
export const BASE_RADIUS = 0.27;
/** Largura ÷ altura da casca, medida no GIF de referência. */
export const SHELL_ASPECT = 0.9;

export type Body = { x: number; y: number; r: number };
export type FieldState = {
  bodies: Body[];
  count: number;
  /** Fase da batida: 0 no instante em que os pacotes se encontram nos polos, subindo até 1. */
  beat: number;
  /** Agitação da superfície, alta logo após a batida. */
  energy: number;
  /** Rotação dos anéis orbitais em torno do eixo vertical, em radianos. */
  spin: number;
};

/** Fase da batida em [0, 1). */
export function beatPhase(time: number) {
  const value = (time - FIRST_BEAT) / SYNC_BEAT;
  return value - Math.floor(value);
}

/**
 * Respiração da esfera: contrai um pouco antes da batida, como quem prende o ar,
 * e expande no instante da sincronização, voltando devagar ao repouso.
 */
export function breath(beat: number) {
  const release = Math.exp(-beat * 5);
  const hold = Math.exp(-(((1 - beat) / 0.07) ** 2));
  return 1 + 0.035 * release - 0.025 * hold;
}

export function fieldState(time: number): FieldState {
  const beat = beatPhase(time);
  return {
    bodies: [{ x: 0.006 * Math.sin(time * 0.5), y: 0.008 * Math.sin(time * 0.37), r: BASE_RADIUS * breath(beat) }],
    count: 1,
    beat,
    energy: 0.12 + 0.5 * Math.exp(-beat * 5),
    spin: time * 0.22,
  };
}
