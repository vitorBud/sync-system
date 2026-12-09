const tau = Math.PI * 2;
type Vec3 = readonly [number, number, number];
type Region = 0 | 1 | 2 | 3;
type Coordinate = { position: Vec3; folds: number };

function hash(x: number, y: number) {
  const value = Math.sin(x * 127.1 + y * 311.7) * 43758.5453;
  return value - Math.floor(value);
}

function foldPattern(x: number, y: number) {
  // Domain warping turns the cell boundaries into irregular, meandering sulci.
  const u = x + .56 * Math.sin(y * 1.31 + x * .73) + .28 * Math.sin(y * 2.97 - x * 1.06);
  const v = y + .72 * Math.sin(x * 1.22 - y * .52) + .23 * Math.sin(x * 3.16 + y * .98);
  const ix = Math.floor(u);
  const iy = Math.floor(v);
  let nearest = 9;
  let second = 9;
  for (let a = -1; a <= 1; a++) {
    for (let b = -1; b <= 1; b++) {
      const cx = ix + a;
      const cy = iy + b;
      const dx = cx + .2 + .6 * hash(cx, cy) - u;
      const dy = cy + .2 + .6 * hash(cy + 13, cx - 5) - v;
      const distance = dx * dx + dy * dy;
      if (distance < nearest) {
        second = nearest;
        nearest = distance;
      } else {
        second = Math.min(second, distance);
      }
    }
  }
  const ridge = Math.min(1, (Math.sqrt(second) - Math.sqrt(nearest)) * 4.6);
  return ridge * ridge * (3 - 2 * ridge);
}

function sample(region: Region, u: number, v: number): Coordinate {
  const x = -Math.cos(u * Math.PI);
  const radius = Math.sin(u * Math.PI);
  const theta = (v - .5) * tau;
  const vertical = Math.cos(theta);
  const lateral = Math.sin(theta);
  if (region < 2) {
    // The medial wall is narrow and steep. Most of the cortical volume sits laterally.
    const side = region === 0 ? 1 : -1;
    const width = lateral > 0 ? .68 : .42;
    const frontal = Math.exp(-((x + .45) ** 2) * 8);
    const temporal = Math.exp(-((x + .20) ** 2) * 5) * Math.max(0, -vertical);
    const upper = .84 + .13 * frontal - .16 * Math.max(0, x);
    const folds = foldPattern(x * 6.1 + 9 + region * .73, v * 12.8 + 3.5);
    const gyri = radius * ((folds - .59) * .095 + .022 * Math.sin(x * 18 + theta * 5));
    // Give the front and rear lobes distinct profiles and make room for the cerebellum.
    const axisY = .12 + .14 * x - .10 * x * x;
    const ridge = .11 * radius * Math.max(0, -lateral) * Math.max(0, vertical);
    return { folds, position: [
      1.48 * x + .08 * radius * vertical - .07 * Math.max(0, -x),
      axisY + radius * vertical * (vertical > 0 ? upper : .59) - temporal * .15 + gyri * vertical + ridge,
      side * (.42 + radius * lateral * width * (1 - .13 * x) + gyri * lateral),
    ] };
  }
  if (region === 2) {
    const folds = .5 + .5 * Math.sin(theta * 14 + x * 4.7 + Math.sin(x * 9) * .7);
    const swell = 1 + .055 * radius * (folds - .5);
    return { folds, position: [
      .67 + x * .57,
      -.58 - x * .06 + vertical * radius * .31 * swell,
      .08 + lateral * radius * .68 * swell * (1 - .13 * Math.exp(-(lateral ** 2) * 18)),
    ] };
  }
  return { folds: .5, position: [
    .32 + x * .26 + vertical * radius * .16,
    -.64 + x * .47,
    lateral * radius * .24,
  ] };
}

function normal(before: Vec3, after: Vec3, left: Vec3, right: Vec3): Vec3 {
  const ux = after[0] - before[0];
  const uy = after[1] - before[1];
  const uz = after[2] - before[2];
  const vx = right[0] - left[0];
  const vy = right[1] - left[1];
  const vz = right[2] - left[2];
  const x = uy * vz - uz * vy;
  const y = uz * vx - ux * vz;
  const z = ux * vy - uy * vx;
  const length = Math.hypot(x, y, z) || 1;
  return [x / length, y / length, z / length];
}

export function buildMindGeometry(rows: number, columns: number, filaments: number, stars: number) {
  const vertices: number[] = [];
  const indices: number[] = [];
  const fibers: number[] = [];
  const nodes: number[] = [];
  const regions: Region[] = [0, 1, 2, 3];

  for (const region of regions) {
    const rings = region < 2 ? rows : Math.round(rows * .53);
    const segments = region < 2 ? columns : Math.round(columns * .57);
    const base = vertices.length / 8;
    const points = Array.from({ length: rings + 1 }, (_, j) =>
      Array.from({ length: segments + 1 }, (_, i) => sample(region, j / rings, i / segments)));
    // Mirroring a hemisphere, or traversing the stem's vertical axis, reverses winding.
    const reversed = region === 0 || region === 2;
    const normals = points.map((ring, j) => ring.map((_, i) => {
      const adjacent = Math.max(1, Math.min(rings - 1, j));
      const n = normal(points[adjacent - 1][i].position, points[adjacent + 1][i].position,
        points[adjacent][(i + segments - 1) % segments].position, points[adjacent][(i + 1) % segments].position);
      return reversed ? [-n[0], -n[1], -n[2]] as const : n;
    }));
    for (let j = 0; j <= rings; j++) {
      for (let i = 0; i <= segments; i++) {
        const { position, folds } = points[j][i];
        vertices.push(...position, ...normals[j][i], folds, region);
        if (j === rings || i === segments) continue;
        const a = base + j * (segments + 1) + i;
        const b = a + segments + 1;
        if (reversed) indices.push(a, a + 1, b, b, a + 1, b + 1);
        else indices.push(a, b, a + 1, b, b + 1, a + 1);
      }
    }
    if (region === 3) continue;

    // Trace short emissive filaments directly on the lobes so they move and occlude with the mesh.
    const count = region < 2 ? filaments : Math.round(filaments * .29);
    for (let k = 0; k < count; k++) {
      const row = Math.round((.08 + .78 * hash(k, region + 4)) * rings);
      const column = Math.round(hash(region + 7, k) * (segments - 1));
      const length = 3 + Math.round(hash(k, region + 17) * 5);
      const phase = hash(k, region + 31);
      const direction = k % 2 ? -1 : 1;
      let previous: number[] | undefined;
      for (let step = 0; step <= length; step++) {
        const j = Math.max(1, Math.min(rings - 1, row + Math.round(step * .62) * direction));
        const bend = Math.round(step * .8 + 1.4 * Math.sin(step * .63 + phase * tau));
        const i = (column + bend + segments) % segments;
        const { position, folds } = points[j][i];
        const n = normals[j][i];
        const strength = (.17 + folds * .55) * Math.sin(Math.PI * (step + .6) / (length + 1.2));
        const point = [position[0] + n[0] * .013, position[1] + n[1] * .013, position[2] + n[2] * .013, strength, phase];
        if (previous) fibers.push(...previous, ...point);
        previous = point;
        if (step === Math.floor(length / 2) && k % 3 === 0) nodes.push(...point);
      }
    }
  }

  const particles: number[] = [];
  for (let i = 0; i < stars; i++) {
    const angle = hash(i, 28) * tau;
    const radius = .16 + Math.sqrt(hash(i, 49)) * 1.64;
    particles.push(
      Math.cos(angle) * radius * 1.32, (hash(i, 63) - .5) * 2.52,
      Math.sin(angle) * radius, .15 + hash(i, 84) * .63, hash(i, 99),
    );
  }
  return {
    vertices: new Float32Array(vertices), indices: new Uint16Array(indices),
    fibers: new Float32Array(fibers), nodes: new Float32Array(nodes), particles: new Float32Array(particles),
  };
}
