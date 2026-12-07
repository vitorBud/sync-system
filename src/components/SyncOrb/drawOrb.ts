type Vector = { x: number; y: number; z: number };

type Particle = Vector & {
  phase: number;
  radius: number;
  light: number;
  px: number;
  py: number;
  prevX: number;
  prevY: number;
  depth: number;
};

type Filament = {
  from: Particle;
  to: Particle;
  phase: number;
  curl: number;
  wide: boolean;
  echo: boolean;
};

type StrokeLayer = { color: string; width: number; coordinates: number[] };

export type OrbDetail = 'full' | 'balanced' | 'economy';

type OrbGeometry = {
  particles: Particle[];
  dust: Particle[];
  filaments: Filament[];
};

export type OrbScene = {
  geometry: Record<OrbDetail, OrbGeometry>;
  glow: HTMLCanvasElement;
  layers: StrokeLayer[];
  painted: boolean;
};

const goldenAngle = Math.PI * (3 - Math.sqrt(5));
const colors = ['168,186,235', '235,239,255', '140,172,255', '185,157,255'];
const opacitySteps = 8;
const opacityDelta = 0.06;

function particle(direction: Vector, phase: number, radius: number, light: number): Particle {
  return { ...direction, phase, radius, light, px: 0, py: 0, prevX: 0, prevY: 0, depth: 0 };
}

function distanceBetween(a: Vector, b: Vector) {
  return (a.x - b.x) ** 2 + (a.y - b.y) ** 2 + (a.z - b.z) ** 2;
}

export function createOrbScene(): OrbScene {
  let seed = 18521;
  const random = () => {
    seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
    return seed / 4294967296;
  };

  const particles = Array.from({ length: 132 }, (_, index) => {
    const y = 1 - 2 * ((index + 0.5) / 132);
    const angle = index * goldenAngle + (random() - 0.5) * 0.53;
    const horizontal = Math.sqrt(1 - y * y);
    return particle({ x: Math.cos(angle) * horizontal, y, z: Math.sin(angle) * horizontal },
      random() * Math.PI * 2, 0.73 + random() * 0.25, 0.3 + random() * 0.7);
  });

  // Uneven clusters break up the underlying sphere and leave gaps between knots.
  for (const index of [6, 24, 43, 75, 103, 113]) {
    const base = particles[index];
    for (let i = 0; i < 5; i++) {
      const offset = { x: base.x + (random() - 0.5) * 0.43, y: base.y + (random() - 0.5) * 0.43, z: base.z + (random() - 0.5) * 0.46 };
      const norm = Math.hypot(offset.x, offset.y, offset.z);
      particles.push(particle({ x: offset.x / norm, y: offset.y / norm, z: offset.z / norm },
        random() * Math.PI * 2, 0.74 + random() * 0.25, 0.3 + random() * 0.7));
    }
  }

  for (const index of [8, 16, 28, 41, 49, 57, 64, 72, 79, 90, 96, 106, 118, 127]) {
    particles.push(particle(particles[index], random() * Math.PI * 2, 0.37 + random() * 0.33, 0.4 + random() * 0.55));
  }

  const filaments: Filament[] = [];
  particles.forEach((from, index) => {
    const nearby = particles.map((to, other) => ({
      to, other, distance: distanceBetween(from, to) + (from.radius - to.radius) ** 2,
    }))
      .filter(neighbor => neighbor.other > index && neighbor.distance > 0.025 && neighbor.distance < 0.67)
      .sort((a, b) => a.distance - b.distance);
    for (const { to } of nearby.slice(0, 2 + Math.floor(random() * 3))) {
      filaments.push({ from, to, phase: random() * Math.PI * 2, curl: (random() - 0.5) * 1.9,
        wide: random() > 0.62, echo: random() > 0.7 });
    }
  });

  const dust = Array.from({ length: 100 }, () => {
    const y = random() * 2 - 1;
    const angle = random() * Math.PI * 2;
    const horizontal = Math.sqrt(1 - y * y);
    return particle({ x: Math.cos(angle) * horizontal, y, z: Math.sin(angle) * horizontal },
      random() * Math.PI * 2, 0.5 + random() * 0.63, 0.15 + random() * 0.42);
  });

  const glow = document.createElement('canvas');
  glow.width = glow.height = 24;
  const halo = glow.getContext('2d');
  if (halo) {
    const gradient = halo.createRadialGradient(12, 12, 0, 12, 12, 12);
    gradient.addColorStop(0, 'rgba(243,245,255,.96)');
    gradient.addColorStop(0.19, 'rgba(205,216,255,.45)');
    gradient.addColorStop(0.49, 'rgba(152,128,255,.18)');
    gradient.addColorStop(1, 'rgba(153,140,250,0)');
    halo.fillStyle = gradient;
    halo.fillRect(0, 0, 24, 24);
  }

  const layers = colors.flatMap(color => [0.56, 1.15].flatMap(width =>
    Array.from({ length: opacitySteps }, (_, step) => ({
      color: `rgba(${color},${(step + 0.5) * opacityDelta * (width > 1 ? 1.58 : 1)})`, width, coordinates: [],
    }))));

  function subset(mask: (index: number) => boolean, dustCount: number): OrbGeometry {
    const points = particles.filter((_, index) => mask(index));
    const kept = new Set(points);
    return {
      particles: points,
      dust: dust.slice(0, dustCount),
      filaments: filaments.filter(edge => kept.has(edge.from) && kept.has(edge.to)),
    };
  }

  return {
    geometry: {
      full: { particles, dust, filaments },
      balanced: subset(index => index % 5 !== 1, 65),
      economy: subset(index => index % 3 !== 1, 38),
    },
    glow,
    layers,
    painted: false,
  };
}

function project(point: Particle, time: number, centerX: number, centerY: number, scale: number,
  sinYaw: number, cosYaw: number, sinPitch: number, cosPitch: number) {
  const radial = point.radius + Math.sin(time * 0.86 + point.y * 4 + point.phase) * 0.065;
  const x = point.x * radial + Math.sin(time * 0.76 + point.z * 4.9 + point.phase) * 0.087;
  const y = point.y * radial + Math.cos(time * 0.9 + point.x * 4.3 + point.phase) * 0.075;
  const z = point.z * radial + Math.sin(time * 0.68 + point.y * 4.7 - point.phase) * 0.091;
  const rotatedZ = z * cosYaw - x * sinYaw;
  const rotatedY = y * cosPitch - rotatedZ * sinPitch;
  const depth = rotatedZ * cosPitch + y * sinPitch;
  const perspective = scale / (1.1 - depth * 0.21);
  point.prevX = point.px;
  point.prevY = point.py;
  point.px = centerX + (x * cosYaw + z * sinYaw) * perspective;
  point.py = centerY + rotatedY * perspective;
  point.depth = (depth + 1) / 2;
}

export function paintOrb(
  ctx: CanvasRenderingContext2D, scene: OrbScene, width: number, height: number, time: number, detail: OrbDetail, trails: boolean,
) {
  const { particles, dust, filaments } = scene.geometry[detail];
  ctx.clearRect(0, 0, width, height);
  const scale = Math.min(width, height) * 0.465;
  const yaw = 0.34 + time * 0.123;
  const pitch = 0.21 + Math.sin(time * 0.45) * 0.13;
  const sinYaw = Math.sin(yaw);
  const cosYaw = Math.cos(yaw);
  const sinPitch = Math.sin(pitch);
  const cosPitch = Math.cos(pitch);
  for (const group of [dust, particles]) {
    for (const point of group) {
      project(point, time, width / 2, height / 2, scale, sinYaw, cosYaw, sinPitch, cosPitch);
    }
  }

  ctx.fillStyle = '#dce3f5';
  for (const point of dust) {
    ctx.globalAlpha = point.light * (0.08 + point.depth * 0.36);
    ctx.fillRect(point.px, point.py, 0.55 + point.depth * 0.45, 0.55 + point.depth * 0.45);
  }
  ctx.globalAlpha = 1;

  ctx.lineCap = 'round';
  for (const edge of filaments) {
    const { from, to, phase, curl } = edge;
    const dx = to.px - from.px;
    const dy = to.py - from.py;
    const depth = (from.depth + to.depth) / 2;
    const drift = Math.sin(time * 0.91 + phase);
    const tension = Math.hypot(dx, dy) / scale;
    const strength = Math.max(0, Math.min(1, (0.87 - tension) * 4)) * (0.49 + drift * 0.48);
    const foreground = edge.wide && depth > 0.5;
    const alpha = strength * (0.1 + depth * 0.31 + (foreground ? Math.max(from.light, to.light) * 0.19 : 0));
    if (alpha < 0.02) continue;
    const bend = curl + drift * 0.49;
    const c1x = from.px + dx * 0.25 - dy * bend;
    const c1y = from.py + dy * 0.25 + dx * bend;
    const c2x = to.px - dx * 0.24 + dy * (bend - curl * 0.66);
    const c2y = to.py - dy * 0.24 - dx * (bend - curl * 0.66);
    // Group filaments with similar tone and opacity into a single Canvas stroke.
    const tone = Math.min(colors.length - 1, Math.floor(phase * 0.63));
    const base = (tone * 2 + Number(foreground)) * opacitySteps;
    const step = Math.min(opacitySteps - 1, Math.floor(alpha / opacityDelta));
    scene.layers[base + step].coordinates.push(from.px, from.py, c1x, c1y, c2x, c2y, to.px, to.py);
    if (detail !== 'economy' && edge.echo && depth > 0.32) {
      const echoStep = Math.floor(alpha * 0.4 / opacityDelta);
      scene.layers[base + echoStep].coordinates.push(
        from.px, from.py, c1x + dy * 0.17, c1y - dx * 0.17, c2x + dy * 0.17, c2y - dx * 0.17, to.px, to.py,
      );
    }
  }

  for (const { color, width: strokeWidth, coordinates } of scene.layers) {
    if (!coordinates.length) continue;
    ctx.strokeStyle = color;
    ctx.lineWidth = strokeWidth;
    ctx.beginPath();
    for (let i = 0; i < coordinates.length; i += 8) {
      ctx.moveTo(coordinates[i], coordinates[i + 1]);
      ctx.bezierCurveTo(coordinates[i + 2], coordinates[i + 3], coordinates[i + 4], coordinates[i + 5],
        coordinates[i + 6], coordinates[i + 7]);
    }
    ctx.stroke();
    coordinates.length = 0;
  }

  for (const point of particles) {
    const light = point.light * (0.8 + Math.sin(time * 1.42 + point.phase) * 0.19);
    if (trails && scene.painted && light > 0.52 && point.depth > 0.37) {
      const dx = point.px - point.prevX;
      const dy = point.py - point.prevY;
      ctx.strokeStyle = `rgba(200,208,252,${light * 0.21})`;
      ctx.lineWidth = 0.75;
      ctx.beginPath();
      ctx.moveTo(point.px, point.py);
      ctx.quadraticCurveTo(point.px - dx * 2.6, point.py - dy * 2.6, point.px - dx * 6.4 + dy, point.py - dy * 6.4 - dx);
      ctx.stroke();
    }
    const highlight = light > 0.78 && point.depth > 0.55;
    if (light > 0.68 && point.depth > 0.45) {
      const radius = 6 + light * point.depth * 7;
      ctx.globalAlpha = light;
      ctx.drawImage(scene.glow, point.px - radius, point.py - radius, radius * 2, radius * 2);
    }
    ctx.globalAlpha = highlight ? 0.96 : light * (0.26 + point.depth * 0.74);
    ctx.fillStyle = '#f4f5ff';
    ctx.beginPath();
    ctx.arc(point.px, point.py, 0.57 + point.depth * light * (highlight ? 1.5 : 1.18), 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.globalAlpha = 1;
  scene.painted = true;
}
