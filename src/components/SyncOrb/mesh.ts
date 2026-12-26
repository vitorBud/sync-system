// Esfera da Visão Geral: uma malha geodésica que gira devagar e se desfaz no alto.
// Só geometria e tempo, sem desenho. O mesmo instante produz sempre os mesmos pontos.

export type Mesh = {
  /** x, y e z de cada vértice, na esfera de raio 1. */
  points: Float32Array;
  /** Pares de vértices. */
  edges: Uint16Array;
  /** Fios soltos do alto: pares de vértices que não são vizinhos. */
  strands: Uint16Array;
};

/** Nenhum ponto passa deste raio, então nada é cortado na borda do canvas. */
export const REACH = 1.36;
const TILT = -0.3;
const TURN = 0.075;

function hash(value: number) {
  const x = Math.sin(value * 127.1 + 311.7) * 43758.5453;
  return x - Math.floor(x);
}

function smooth(from: number, to: number, value: number) {
  const x = Math.min(1, Math.max(0, (value - from) / (to - from)));
  return x * x * (3 - 2 * x);
}

/** Icosaedro com cada face dividida em `frequency`² triângulos. */
export function createMesh(frequency: number): Mesh {
  const g = (1 + Math.sqrt(5)) / 2;
  const corners = [[-1, g, 0], [1, g, 0], [-1, -g, 0], [1, -g, 0], [0, -1, g], [0, 1, g], [0, -1, -g], [0, 1, -g],
    [g, 0, -1], [g, 0, 1], [-g, 0, -1], [-g, 0, 1]];
  const faces = [[0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6],
    [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1]];
  const points: number[] = [];
  const known = new Map<string, number>();
  const edges = new Map<number, [number, number]>();
  const vertex = (x: number, y: number, z: number) => {
    const length = Math.hypot(x, y, z);
    const at = [x / length, y / length, z / length];
    const key = at.map(value => Math.round(value * 1e4)).join();
    let index = known.get(key);
    if (index === undefined) {
      index = points.length / 3;
      known.set(key, index);
      points.push(...at);
    }
    return index;
  };
  const edge = (a: number, b: number) => edges.set(Math.min(a, b) * 65536 + Math.max(a, b), [a, b]);
  for (const face of faces) {
    const [a, b, c] = face.map(index => corners[index]);
    const row = (i: number, j: number) => {
      const k = frequency - i - j;
      return vertex(a[0] * k + b[0] * i + c[0] * j, a[1] * k + b[1] * i + c[1] * j, a[2] * k + b[2] * i + c[2] * j);
    };
    for (let i = 0; i < frequency; i++) for (let j = 0; j < frequency - i; j++) {
      const [p, q, r] = [row(i, j), row(i + 1, j), row(i, j + 1)];
      edge(p, q); edge(q, r); edge(r, p);
    }
  }
  const count = points.length / 3;
  const strands: number[] = [];
  for (let index = 0; index < count * 3; index++) {
    const a = index % count;
    const b = Math.floor(hash(index + 0.5) * count);
    const gap = Math.hypot(points[a * 3] - points[b * 3], points[a * 3 + 1] - points[b * 3 + 1], points[a * 3 + 2] - points[b * 3 + 2]);
    if (a !== b && gap < 0.95) strands.push(a, b);
  }
  return { points: Float32Array.from(points), edges: Uint16Array.from([...edges.values()].flat()), strands: Uint16Array.from(strands) };
}

/** Posições na tela em `seconds`: x e y em raios, y para baixo, z para perto e o quanto cada ponto já se soltou. */
export function placeMesh(mesh: Mesh, seconds: number, out: Float32Array) {
  const turn = seconds * TURN;
  const [ct, st, cx, sx] = [Math.cos(turn), Math.sin(turn), Math.cos(TILT), Math.sin(TILT)];
  for (let index = 0; index < mesh.points.length / 3; index++) {
    const px = mesh.points[index * 3];
    const py = mesh.points[index * 3 + 1];
    const pz = mesh.points[index * 3 + 2];
    const x = px * ct + pz * st;
    const depth = pz * ct - px * st;
    const y = py * cx - depth * sx;
    const z = py * sx + depth * cx;
    const loose = smooth(0.38, 0.95, y);
    const drift = Math.sin(seconds * (0.35 + 0.4 * hash(index)) + hash(index + 9) * 6.283);
    const lift = 1 + loose * (0.05 + 0.15 * hash(index + 3) + 0.05 * drift);
    const side = loose * 0.2 * (hash(index + 5) - 0.5 + 0.35 * drift);
    out[index * 4] = x * lift + side;
    out[index * 4 + 1] = -y * lift;
    out[index * 4 + 2] = z;
    out[index * 4 + 3] = loose;
  }
  return out;
}
