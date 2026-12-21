import { buildMindGeometry } from './syncMindGeometry';

const cameraShader = `
  uniform vec2 uRotation;
  uniform vec2 uScale;
  uniform float uTime;

  vec3 rotateMind(vec3 p) {
    float cy = cos(uRotation.x), sy = sin(uRotation.x);
    float cx = cos(uRotation.y), sx = sin(uRotation.y);
    vec3 q = vec3(cy * p.x + sy * p.z, p.y, cy * p.z - sy * p.x);
    vec3 p2 = vec3(q.x, cx * q.y - sx * q.z, sx * q.y + cx * q.z);
    return vec3(.997 * p2.x + .077 * p2.y, .997 * p2.y - .077 * p2.x, p2.z);
  }

  vec4 projectMind(vec3 p) {
    float distance = 5.4 - p.z;
    return vec4(p.xy * uScale + vec2(0., -.018) * distance, 1.143 * distance - 2.143, distance);
  }
`;

const cortexVertex = `precision highp float;
  ${cameraShader}
  attribute vec3 aPosition;
  attribute vec3 aNormal;
  attribute vec2 aDetail;
  varying vec3 vPosition;
  varying vec3 vNormal;
  varying vec3 vLocal;
  varying vec2 vDetail;
  void main() {
    vPosition = rotateMind(aPosition);
    vNormal = rotateMind(aNormal);
    vLocal = aPosition;
    vDetail = aDetail;
    gl_Position = projectMind(vPosition);
  }
`;

const cortexFragment = `precision mediump float;
  uniform float uTime;
  uniform float uRear;
  varying vec3 vPosition;
  varying vec3 vNormal;
  varying vec3 vLocal;
  varying vec2 vDetail;

  void main() {
    vec3 n = normalize(vNormal);
    vec3 view = normalize(vec3(0., 0., 5.4) - vPosition);
    vec3 light = normalize(vec3(-.54, .80, 1.0));
    float incidence = abs(dot(n, view));
    float rim = pow(1.0 - incidence, 2.3);
    float diffuse = max(0., dot(n, light));
    float specular = pow(max(0., dot(n, normalize(light + view))), 22.);
    float bounce = pow(max(0., dot(n, normalize(vec3(.72, -.33, .29)))), 2.);
    float gyri = smoothstep(.06, .82, vDetail.x);
    float crease = smoothstep(.19, .42, vDetail.x) * (1. - smoothstep(.46, .60, vDetail.x));
    float fineEdge = smoothstep(.37, .45, vDetail.x) * (1. - smoothstep(.47, .54, vDetail.x));
    float cloud = .5 + .5 * sin(vLocal.x * 6.1 + vLocal.y * 7.8 - vLocal.z * 4.3 + sin(vLocal.x * 7.8));
    float pulse = pow(.5 + .5 * sin(uTime * .64 - vPosition.x * 4.6 + cloud * 1.4), 4.);
    float violet = smoothstep(-.62, .83, vPosition.x + .43 * sin(vPosition.y * 6.));
    vec3 cool = mix(vec3(.22, .52, .80), vec3(.20, .70, .68), violet);
    vec3 opal = mix(vec3(.58, .86, .98), vec3(.66, .96, .90), violet);
    vec3 color = vec3(.025, .065, .10) + cool * (.10 + .36 * diffuse) * (.19 + .81 * gyri);
    color += opal * (.44 * rim + .23 * crease * diffuse + .70 * specular * (.43 + .57 * gyri));
    color += vec3(.16, .42, .52) * bounce * (.13 + .33 * cloud);
    color += opal * pulse * .12 * (.25 + .75 * crease);
    vec3 core = (vLocal - vec3(-.29, .56, .68)) * vec3(.92, 1.1, 1.13);
    float bright = exp(-3.2 * dot(core, core)) * (.28 + .72 * max(0., n.y));
    color += vec3(.32, .52, .62) * bright * (.49 + .23 * pulse);
    color += opal * fineEdge * (.09 + .36 * bright + .15 * pulse);
    float lower = smoothstep(1.4, 2.2, vDetail.y);
    color *= mix(1., .68, lower);
    float alpha = (.29 + .31 * gyri + .22 * rim) * mix(1., .90, lower);
    alpha *= mix(1., .24, uRear);
    gl_FragColor = vec4(color * alpha, alpha);
  }
`;

const lightVertex = `precision highp float;
  ${cameraShader}
  attribute vec3 aPosition;
  attribute vec2 aDetail;
  uniform float uPointScale;
  uniform float uSpace;
  varying vec3 vTint;
  varying float vEnergy;
  void main() {
    vec3 p = aPosition;
    p.y += uSpace * .07 * sin(uTime * .39 + aDetail.y * 27.);
    vec3 view = rotateMind(p);
    gl_Position = projectMind(view);
    float pulse = .58 + .42 * pow(.5 + .5 * sin(uTime * .94 + p.x * 4.5 + aDetail.y * 18.), 3.);
    float depth = smoothstep(-1.5, 1.5, view.z);
    vEnergy = aDetail.x * pulse * mix(.76, .68 + depth * .40, uSpace);
    vTint = mix(vec3(.58, .86, 1.), vec3(.62, .96, .88), smoothstep(-1.4, 1.7, view.x));
    gl_PointSize = uPointScale * mix(2.6, 8.3, aDetail.x) * (.82 + .40 * depth);
  }
`;

const lightFragment = `precision mediump float;
  uniform float uPoints;
  varying vec3 vTint;
  varying float vEnergy;
  void main() {
    float energy = vEnergy;
    if (uPoints > .5) {
      float radius = distance(gl_PointCoord, vec2(.5)) * 2.;
      energy *= .60 * exp(-radius * radius * 15.) + .31 * (1. - smoothstep(.19, 1., radius));
    }
    gl_FragColor = vec4(vTint * energy, energy);
  }
`;

type Pipeline = ReturnType<typeof createPipeline>;
type Geometry = ReturnType<typeof buildMindGeometry>;

// The CPU geometry survives tab changes. GPU buffers belong to the current canvas context.
let detailed: Geometry | undefined;
let economical: Geometry | undefined;

function createPipeline(gl: WebGLRenderingContext, vertexSource: string, fragmentSource: string) {
  const program = gl.createProgram();
  if (!program) throw new Error('SyncMind could not create a WebGL program');
  try {
    for (const [kind, source] of [[gl.VERTEX_SHADER, vertexSource], [gl.FRAGMENT_SHADER, fragmentSource]] as const) {
      const shader = gl.createShader(kind);
      if (!shader) throw new Error('SyncMind could not create a shader');
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      gl.deleteShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? 'SyncMind shader compilation failed');
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? 'SyncMind shader linking failed');
    return {
      program,
      rotation: gl.getUniformLocation(program, 'uRotation'),
      scale: gl.getUniformLocation(program, 'uScale'),
      time: gl.getUniformLocation(program, 'uTime'),
      position: gl.getAttribLocation(program, 'aPosition'),
      detail: gl.getAttribLocation(program, 'aDetail'),
    };
  } catch (error) {
    gl.deleteProgram(program);
    throw error;
  }
}

export function createMindRenderer(canvas: HTMLCanvasElement) {
  let gl: WebGLRenderingContext | null;
  try {
    gl = canvas.getContext('webgl', {
      alpha: true, antialias: true, premultipliedAlpha: true, depth: true, powerPreference: 'low-power',
    });
  } catch {
    return null;
  }
  if (!gl) return null;

  const programs: WebGLProgram[] = [];
  const buffers: WebGLBuffer[] = [];
  const release = () => {
    for (const buffer of buffers) gl.deleteBuffer(buffer);
    for (const program of programs) gl.deleteProgram(program);
  };
  function pipeline(vertex: string, fragment: string) {
    const result = createPipeline(gl!, vertex, fragment);
    programs.push(result.program);
    return result;
  }
  function buffer(target: number, data: Float32Array<ArrayBuffer> | Uint16Array<ArrayBuffer>) {
    const result = gl!.createBuffer();
    if (!result) throw new Error('SyncMind could not allocate a WebGL buffer');
    buffers.push(result);
    gl!.bindBuffer(target, result);
    gl!.bufferData(target, data, gl!.STATIC_DRAW);
    return result;
  }
  function upload(geometry: Geometry) {
    return {
      surface: buffer(gl!.ARRAY_BUFFER, geometry.vertices),
      triangles: buffer(gl!.ELEMENT_ARRAY_BUFFER, geometry.indices),
      triangleCount: geometry.indices.length,
      fibers: buffer(gl!.ARRAY_BUFFER, geometry.fibers), fiberCount: geometry.fibers.length / 5,
      nodes: buffer(gl!.ARRAY_BUFFER, geometry.nodes), nodeCount: geometry.nodes.length / 5,
      particles: buffer(gl!.ARRAY_BUFFER, geometry.particles), particleCount: geometry.particles.length / 5,
    };
  }
  try {
    const cortex = pipeline(cortexVertex, cortexFragment);
    const light = pipeline(lightVertex, lightFragment);
    const normalAttribute = gl.getAttribLocation(cortex.program, 'aNormal');
    const rear = gl.getUniformLocation(cortex.program, 'uRear');
    const pointScale = gl.getUniformLocation(light.program, 'uPointScale');
    const points = gl.getUniformLocation(light.program, 'uPoints');
    const space = gl.getUniformLocation(light.program, 'uSpace');
    let low: ReturnType<typeof upload> | undefined;
    let high: ReturnType<typeof upload> | undefined;

    gl.clearColor(0, 0, 0, 0);
    gl.depthFunc(gl.LEQUAL);
    gl.enable(gl.BLEND);
    gl.frontFace(gl.CCW);

    return {
      draw(width: number, height: number, elapsed: number, useEconomy: boolean) {
        const quality = useEconomy
          ? low ??= upload(economical ??= buildMindGeometry(64, 72, 95, 123))
          : high ??= upload(detailed ??= buildMindGeometry(110, 126, 255, 250));
        const shortSide = Math.min(width, height * 1.78);
        const scale = shortSide * 2.66;
        const yaw = .36 + .16 * Math.sin(elapsed * .29);
        const pitch = .35 + .070 * Math.sin(elapsed * .36 + .5);

        function use(program: Pipeline) {
          gl!.useProgram(program.program);
          gl!.uniform2f(program.rotation, yaw, pitch);
          gl!.uniform2f(program.scale, scale / width, scale / height);
          gl!.uniform1f(program.time, elapsed);
          gl!.enableVertexAttribArray(program.position);
          gl!.enableVertexAttribArray(program.detail);
        }
        function drawLight(source: WebGLBuffer, count: number, primitive: number, ambient: boolean) {
          gl!.bindBuffer(gl!.ARRAY_BUFFER, source);
          gl!.vertexAttribPointer(light.position, 3, gl!.FLOAT, false, 20, 0);
          gl!.vertexAttribPointer(light.detail, 2, gl!.FLOAT, false, 20, 12);
          gl!.uniform1f(space, Number(ambient));
          gl!.uniform1f(points, Number(primitive === gl!.POINTS));
          gl!.drawArrays(primitive, 0, count);
        }

        gl.viewport(0, 0, width, height);
        gl.depthMask(true);
        gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

        gl.disable(gl.DEPTH_TEST);
        gl.depthMask(false);
        gl.blendFunc(gl.ONE, gl.ONE);
        use(light);
        gl.uniform1f(pointScale, Math.max(.73, shortSide / 610));
        drawLight(quality.particles, quality.particleCount, gl.POINTS, true);

        gl.enable(gl.DEPTH_TEST);
        gl.enable(gl.CULL_FACE);
        gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        use(cortex);
        gl.bindBuffer(gl.ARRAY_BUFFER, quality.surface);
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, quality.triangles);
        gl.enableVertexAttribArray(normalAttribute);
        gl.vertexAttribPointer(cortex.position, 3, gl.FLOAT, false, 32, 0);
        gl.vertexAttribPointer(normalAttribute, 3, gl.FLOAT, false, 32, 12);
        gl.vertexAttribPointer(cortex.detail, 2, gl.FLOAT, false, 32, 24);
        gl.uniform1f(rear, 1);
        gl.cullFace(gl.FRONT);
        gl.drawElements(gl.TRIANGLES, quality.triangleCount, gl.UNSIGNED_SHORT, 0);
        gl.depthMask(true);
        gl.uniform1f(rear, 0);
        gl.cullFace(gl.BACK);
        gl.drawElements(gl.TRIANGLES, quality.triangleCount, gl.UNSIGNED_SHORT, 0);
        gl.disableVertexAttribArray(normalAttribute);

        gl.disable(gl.CULL_FACE);
        gl.depthMask(false);
        gl.blendFunc(gl.ONE, gl.ONE);
        use(light);
        drawLight(quality.fibers, quality.fiberCount, gl.LINES, false);
        drawLight(quality.nodes, quality.nodeCount, gl.POINTS, false);
      },
      dispose: release,
    };
  } catch {
    release();
    return null;
  }
}
