// Esfera da Visão Geral, reproduzindo o GIF de referência: uma casca translúcida feita de fios verticais
// de luz (meridianos), vista quase de frente. Os fios se acumulam nas bordas e formam o anel, convergem
// nos polos e criam os pontos quentes, e as metades da frente e de trás aparecem juntas, por transparência.
// Tudo é pintado por um único shader WebGL sobre um quadrado que cobre o canvas.
import { fieldState, SHELL_ASPECT, SYNC_BEAT, type FieldState } from './fieldMotion';

export type OrbDetail = 'full' | 'balanced' | 'economy';

/** Camadas de fios por perfil. Menos camadas deixam a textura mais simples e o desenho mais leve. */
export const fieldLayers: Record<OrbDetail, number> = { full: 3, balanced: 2, economy: 1 };

const vertexSource = `
attribute vec2 aPosition;
void main() { gl_Position = vec4(aPosition, 0.0, 1.0); }
`;

const fragmentSource = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform vec2 uRes;
uniform float uTime;
uniform vec3 uBody;
uniform float uBeat;
uniform float uSpin;
uniform float uLayers;
uniform float uGrain;
uniform float uWidth;

// Inclinação da câmera: os polos aparecem um pouco para dentro do anel, como no GIF.
const float TILT = 0.3;

float hash2(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

float hash3(vec3 p) {
  p = fract(p * 0.3183099 + 0.1);
  p *= 17.0;
  return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}

float noise3(vec3 x) {
  vec3 i = floor(x);
  vec3 f = fract(x);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(hash3(i), hash3(i + vec3(1.0, 0.0, 0.0)), f.x),
                 mix(hash3(i + vec3(0.0, 1.0, 0.0)), hash3(i + vec3(1.0, 1.0, 0.0)), f.x), f.y),
             mix(mix(hash3(i + vec3(0.0, 0.0, 1.0)), hash3(i + vec3(1.0, 0.0, 1.0)), f.x),
                 mix(hash3(i + vec3(0.0, 1.0, 1.0)), hash3(i + vec3(1.0, 1.0, 1.0)), f.x), f.y), f.z);
}

float patches(vec3 P);

// Brilho da superfície num ponto da esfera unitária. Os fios seguem os meridianos: variam rápido ao longo
// da longitude e devagar ao longo da latitude. A longitude é amostrada num círculo, sem costura.
float surface(vec3 P, float lon, float lat) {
  lon += uSpin;
  vec2 around = vec2(cos(lon), sin(lon));
  // Perto dos polos os fios se juntam: a textura vira um brilho contínuo, sem cintilar.
  float polar = smoothstep(0.97, 0.72, abs(lat));

  float threads = 0.0;
  float weight = 0.0;
  float scale = 4.6;
  float amplitude = 1.0;
  for (int i = 0; i < 3; i++) {
    if (float(i) >= uLayers) break;
    float n = noise3(vec3(around * scale, lat * (0.8 + float(i) * 0.7) + float(i) * 7.3 - uTime * 0.05));
    threads += amplitude * pow(n, 1.5);
    weight += amplitude;
    scale *= 2.1;
    amplitude *= 0.5;
  }
  threads /= weight;
  threads = mix(0.8, 0.3 + threads * 1.35, polar);
  return threads * patches(P);
}

// Manchas largas de luz que migram com a rotação: um lado acende enquanto o outro quase apaga.
// Amostradas no espaço 3D da esfera girada, sem a singularidade da longitude nos polos.
float patches(vec3 P) {
  float c = cos(uSpin);
  float s = sin(uSpin);
  vec3 turned = vec3(P.x * c + P.z * s, P.y, P.z * c - P.x * s);
  float n = noise3(turned * 1.35 + vec3(3.1, uTime * 0.045, 7.7));
  return 0.2 + 1.15 * smoothstep(0.3, 0.8, n);
}

void main() {
  vec2 p = (gl_FragCoord.xy - 0.5 * uRes) / uRes.y;
  vec2 q = (p - uBody.xy) / uBody.z;
  q.x /= uWidth;
  float r = length(q);

  // Pontos da casca sob este pixel: frente e trás. Fora do disco, usa a borda mais próxima.
  vec2 edge = q / max(r, 1.0);
  float z = sqrt(max(1.0 - dot(edge, edge), 0.0));
  float c = cos(TILT);
  float s = sin(TILT);
  vec3 front = vec3(edge.x, edge.y * c - z * s, edge.y * s + z * c);
  vec3 back = vec3(edge.x, edge.y * c + z * s, edge.y * s - z * c);
  // Os fios dependem só da posição horizontal: ficam retos e verticais, como no GIF, e se
  // comprimem perto das bordas como numa esfera girando.
  float yy = clamp(edge.y, -0.995, 0.995);
  float screenLon = asin(clamp(edge.x, -1.0, 1.0));
  float shell = surface(front, screenLon, yy) + 0.42 * surface(back, 3.14159 - screenLon, yy);
  // Perto da borda lateral os fios se misturam num anel contínuo, sem barras verticais.
  shell = mix(shell, 0.35 + 0.5 * patches(front), smoothstep(0.62, 0.98, abs(edge.x)));
  // Faixa escura no meio, onde os fios da frente e de trás se afastam.
  shell *= 1.0 - 0.25 * exp(-edge.x * edge.x / 0.035) * smoothstep(0.95, 0.4, abs(edge.y));
  // Fora do disco vale só a mancha larga da borda: sem fios, para o brilho se espalhar liso.
  float rimPatch = patches(front);
  shell = mix(shell, 0.32 + rimPatch * 0.42, smoothstep(0.97, 1.08, r));

  // Casca fina vista de lado: o caminho da luz cresce perto da borda (1/z). Fora, o brilho se espalha.
  // Borda larga e borrada, como no GIF: o pico fica um pouco para dentro e o brilho vaza para fora.
  float limb = 1.0 / sqrt(1.0 - min(r * r, 1.0) + 0.42);
  float spread = exp(-pow(max(r - 0.96, 0.0) / 0.22, 2.0));
  // O miolo fica escuro e os fios aparecem sobretudo perto da borda.
  float interior = mix(0.78, 1.0, smoothstep(0.45, 0.9, r));
  float light = shell * limb * spread * interior * 0.34;
  // Névoa fraca dentro do vidro.
  light += 0.07 * (0.6 + 0.4 * rimPatch) * smoothstep(1.08, 0.55, r);
  // Luz difusa em volta, como o desfoque forte do GIF.
  light += (0.3 + 0.7 * rimPatch) * exp(-pow((r - 0.9) / 0.4, 2.0)) * 0.08;
  // Arco mais claro no alto à esquerda, lado direito mais apagado, como no GIF.
  light *= 0.82 + 0.4 * smoothstep(-0.6, 0.9, dot(normalize(edge + 1e-4), vec2(-0.55, 0.83))) * smoothstep(0.55, 0.95, r);

  // Polos: onde os meridianos se encontram. Alternam de força devagar, como no GIF.
  float sway = sin(uTime * 1.09);
  vec2 north = vec2(0.03 * sin(uTime * 0.7), c * 0.97);
  vec2 south = vec2(-0.03 * sin(uTime * 0.6), -c * 0.97);
  vec2 dn = q - north;
  vec2 ds = q - south;
  float streakN = 0.35 + 1.1 * noise3(vec3(q.x * 16.0, uTime * 0.35, 1.0));
  float streakS = 0.35 + 1.1 * noise3(vec3(q.x * 16.0, uTime * 0.35, 5.0));
  light += exp(-(dn.x * dn.x / 0.04 + dn.y * dn.y / 0.06)) * (0.7 + 0.25 * sway) * streakN;
  light += exp(-(ds.x * ds.x / 0.028 + ds.y * ds.y / 0.05)) * (0.6 - 0.25 * sway) * streakS;
  // Filetes verticais que escorrem dos polos para dentro.
  float drip = exp(-q.x * q.x / 0.07) * pow(noise3(vec3(q.x * 14.0, q.y * 1.2, uTime * 0.2)), 2.5);
  light += drip * smoothstep(0.2, 0.85, abs(q.y)) * smoothstep(1.05, 0.8, r) * 0.7;

  // Respiração lenta do brilho, mais forte logo depois de cada batida.
  light *= 0.86 + 0.14 * sin(uTime * 1.09 + 1.3) + 0.22 * exp(-uBeat * 3.5);

  // Nada encosta na borda do canvas.
  float aspect = uRes.x / uRes.y;
  light *= smoothstep(0.5, 0.44, abs(p.y)) * smoothstep(aspect * 0.5, aspect * 0.5 - 0.06, abs(p.x));

  // Cores medidas no GIF, do fundo aos pontos quentes.
  float I = 1.0 - exp(-light * 1.1);
  vec3 col = mix(vec3(0.063, 0.133, 0.216), vec3(0.153, 0.255, 0.357), smoothstep(0.08, 0.3, I));
  col = mix(col, vec3(0.337, 0.506, 0.612), smoothstep(0.3, 0.55, I));
  col = mix(col, vec3(0.545, 0.722, 0.784), smoothstep(0.55, 0.75, I));
  col = mix(col, vec3(0.757, 0.875, 0.914), smoothstep(0.75, 0.95, I));
  // Reflexo verde-água no alto à esquerda.
  col += vec3(-0.015, 0.03, 0.005) * smoothstep(0.2, 0.9, q.y - q.x * 0.6) * smoothstep(0.2, 0.6, I);
  // Azul-aço: menos verde nos tons médios, pontos quentes quase brancos.
  col = mix(col, vec3(dot(col, vec3(0.3, 0.55, 0.15))), 0.18) * vec3(1.0, 0.97, 1.02);
  float alpha = clamp(I * 2.4, 0.0, 1.0);
  col += (hash2(gl_FragCoord.xy + fract(uTime * 7.31) * 91.0) - 0.5) * uGrain;
  // Em volta da esfera o fundo escurece suavemente, como o preto do GIF.
  float shade = 0.85 * exp(-pow(length(q * vec2(uWidth, 1.0)) / 1.5, 2.0))
    * smoothstep(0.5, 0.4, abs(p.y)) * smoothstep(aspect * 0.5, aspect * 0.5 - 0.1, abs(p.x));
  gl_FragColor = vec4(col * alpha, alpha + shade * (1.0 - alpha));
}
`;

export type FieldRenderer = {
  /** Pinta a esfera e devolve o estado usado, para os cabos da Visão Geral acompanharem a respiração. */
  paint: (width: number, height: number, time: number, detail: OrbDetail, grain: boolean) => FieldState;
  dispose: () => void;
};

function compile(gl: WebGLRenderingContext, type: number, source: string) {
  const shader = gl.createShader(type);
  if (!shader) throw new Error('shader');
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS) && !gl.isContextLost()) {
    const log = gl.getShaderInfoLog(shader);
    gl.deleteShader(shader);
    throw new Error(log ?? 'shader');
  }
  return shader;
}

/** Prepara o programa no contexto dado. Lança erro se o WebView não conseguir compilar o shader. */
export function createFieldRenderer(gl: WebGLRenderingContext): FieldRenderer {
  const program = gl.createProgram();
  if (!program) throw new Error('program');
  const vertex = compile(gl, gl.VERTEX_SHADER, vertexSource);
  const fragment = compile(gl, gl.FRAGMENT_SHADER, fragmentSource);
  gl.attachShader(program, vertex);
  gl.attachShader(program, fragment);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error(gl.getProgramInfoLog(program) ?? 'link');

  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
  const position = gl.getAttribLocation(program, 'aPosition');
  const uniform = (name: string) => gl.getUniformLocation(program, name);
  const u = {
    res: uniform('uRes'), time: uniform('uTime'), body: uniform('uBody'), beat: uniform('uBeat'),
    spin: uniform('uSpin'), layers: uniform('uLayers'), grain: uniform('uGrain'), width: uniform('uWidth'),
  };

  return {
    paint(width, height, time, detail, grain) {
      const state = fieldState(time);
      const [body] = state.bodies;
      gl.viewport(0, 0, width, height);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.useProgram(program);
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.enableVertexAttribArray(position);
      gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);
      gl.uniform2f(u.res, width, height);
      // O tempo volta a zero a cada 600 batidas: mantém a precisão do ruído em GPUs com float médio.
      gl.uniform1f(u.time, time % (SYNC_BEAT * 600));
      gl.uniform3f(u.body, body.x, body.y, body.r);
      gl.uniform1f(u.beat, state.beat);
      gl.uniform1f(u.spin, state.spin % (Math.PI * 2));
      gl.uniform1f(u.layers, fieldLayers[detail]);
      gl.uniform1f(u.grain, grain ? 0.07 : 0.05);
      gl.uniform1f(u.width, SHELL_ASPECT);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      return state;
    },
    dispose() {
      if (gl.isContextLost()) return;
      gl.deleteBuffer(buffer);
      gl.deleteProgram(program);
      gl.deleteShader(vertex);
      gl.deleteShader(fragment);
    },
  };
}
