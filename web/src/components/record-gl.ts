/**
 * The spinning record of the logo in 3D, in plain WebGL: one triangle over the
 * canvas, and a fragment shader that traces a ray per sample to a thin disc.
 * Taken from "Logo 8, draaiend" in the design canvas, made cheaper: 2×2
 * instead of 3×3 samples per pixel, as many pixels as the canvas has on the
 * screen, a face texture of 1024 instead of 2048, and no drawing while still.
 */

/** What the record shows; the renderer moves towards it smoothly. */
export type RecordView = {
  /** On the label: the number of hops, a question mark, or nothing (the name goes round). */
  sign: string
  /** Turns like a turntable; stopping and starting run out and up. */
  spinning: boolean
  /** Leans towards the mouse. */
  following: boolean
  /** Out of view or put away: stop drawing at once. */
  hidden: boolean
}

export type RecordRenderer = {
  show(view: RecordView): void
  /** Stops drawing and listening, and frees what it holds in WebGL. */
  stop(): void
}

const VERTEX = 'attribute vec2 p; void main(){ gl_Position = vec4(p, 0.0, 1.0); }'

const FRAGMENT = `precision highp float;
uniform float uSize, uSpin, uSign;
uniform mat3 uTurn;
uniform sampler2D uFace, uSignFace;
const float R = 49.0;
const float H = 1.5; // half the thickness of the record
vec4 trace(vec2 px){
  vec3 rd = normalize(vec3((px / uSize - .5) * 108.0, -340.0));
  vec3 o = vec3(0.0, 0.0, 340.0) * uTurn, d = rd * uTurn; // the ray, in the space of the record
  vec3 p = o + d * ((H - o.z) / d.z);
  float c = cos(uSpin), s = sin(uSpin), r = length(p.xy);
  vec3 col = texture2D(uFace, vec2(c * p.x - s * p.y, s * p.x + c * p.y) / (2.0 * R) + .5).rgb;
  // A sign on the label does not turn with it and stands upright.
  if (r < 12.8 && uSign > 0.0) col = mix(col, texture2D(uSignFace, vec2(.9397 * p.x + .342 * p.y, .9397 * p.y - .342 * p.x) / 26.0 + .5).rgb, uSign);
  if (r < R) {
    float m = max(col.r, max(col.g, col.b));
    // Only the vinyl shines; label, circles and arrows stay matte.
    float w = (1.0 - smoothstep(.18, .3, m)) * mix(.5, 1.0, smoothstep(.06, .16, m)) * smoothstep(13.0, 22.0, r);
    vec3 L = normalize(vec3(-.45, .75, .9));
    vec3 N = uTurn * vec3(0.0, 0.0, 1.0);
    vec3 T = uTurn * vec3(normalize(vec2(-p.y, p.x) + 1e-5), 0.0);
    float th = dot(T, normalize(L - rd)); // the shine runs across the grooves
    float shine = pow(max(1.0 - th * th, 0.0), 90.0);
    return vec4(col * (.93 + .09 * max(dot(N, L), 0.0)) + w * shine * .13, 1.0);
  }
  float a = dot(d.xy, d.xy), b = dot(o.xy, d.xy), q = b * b - a * (dot(o.xy, o.xy) - R * R);
  if (q > 0.0) {
    vec3 e = o + d * ((-b - sqrt(q)) / a);
    if (abs(e.z) <= H) {
      vec3 N = uTurn * vec3(e.xy / R, 0.0);
      return vec4(vec3(.25, .242, .23) + .16 * max(dot(N, normalize(vec3(.2, -.5, .9))), 0.0), 1.0);
    }
  }
  return vec4(0.0);
}
void main(){
  vec4 sum = vec4(0.0);
  for (int i = 0; i < 2; i++) for (int j = 0; j < 2; j++)
    sum += trace(gl_FragCoord.xy + (vec2(float(i), float(j)) + .5) / 2.0 - .5);
  gl_FragColor = sum / 4.0;
}`

/** Degrees: how far the record leans back at rest, and how that lean is turned. */
const REST = 26
const TURN = -20
/** Degrees the record leans towards the mouse at most. */
const FOLLOW = 9
/** Seconds for one turn. */
const ROUND = 8
const FACE_SIZE = 1024
const SIGN_SIZE = 512

type Matrix = number[][]
const rad = (a: number) => (a * Math.PI) / 180
const mul = (a: Matrix, b: Matrix) =>
  [0, 1, 2].map((i) => [0, 1, 2].map((j) => a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j]))
const rotX = (a: number) => [[1, 0, 0], [0, Math.cos(a), -Math.sin(a)], [0, Math.sin(a), Math.cos(a)]]
const rotY = (a: number) => [[Math.cos(a), 0, Math.sin(a)], [0, 1, 0], [-Math.sin(a), 0, Math.cos(a)]]
const rotZ = (a: number) => [[Math.cos(a), -Math.sin(a), 0], [Math.sin(a), Math.cos(a), 0], [0, 0, 1]]

/** The top of the record, with the name going round the label. Sizes run from -49 to 49. */
function paintFace() {
  const c = document.createElement('canvas')
  c.width = c.height = FACE_SIZE
  const g = c.getContext('2d')
  if (!g) return c
  g.scale(FACE_SIZE / 98, FACE_SIZE / 98)
  g.translate(49, 49)
  const dot = (x: number, y: number, r: number, color: string) => {
    g.fillStyle = color
    g.beginPath()
    g.arc(x, y, r, 0, 7)
    g.fill()
  }
  g.fillStyle = '#2b2a28'
  g.fillRect(-49, -49, 98, 98)
  g.strokeStyle = '#0d0d0d'
  g.lineWidth = 0.9
  for (const r of [45.5, 42, 38.5, 35, 27.5, 24, 20.5]) {
    g.beginPath()
    g.arc(0, 0, r, 0, 7)
    g.stroke()
  }
  dot(0, -29.5, 15.5, '#2b2a28')
  dot(0, 29.5, 15.5, '#2b2a28')
  g.strokeStyle = '#e8e7e4'
  g.lineWidth = 1.5
  g.lineCap = g.lineJoin = 'round'
  for (const turn of [0, Math.PI]) {
    g.save()
    g.rotate(turn)
    const end = rad(53)
    const x = 31.25 * Math.cos(end)
    const y = 31.25 * Math.sin(end)
    g.beginPath()
    g.arc(0, 0, 31.25, rad(-60), end)
    g.stroke()
    const tip = (t: number) => [x + 4.6 * Math.cos(end + rad(266 + t)), y + 4.6 * Math.sin(end + rad(266 + t))] as const
    g.beginPath()
    g.moveTo(...tip(-42))
    g.lineTo(x, y)
    g.lineTo(...tip(42))
    g.stroke()
    g.restore()
  }
  dot(0, -29.5, 13, '#ffb224')
  dot(0, 29.5, 13, '#ff4632')
  dot(0, 0, 13, '#e8e7e4')
  // The name goes round the hole twice; the space between the letters fills the circle exactly.
  g.fillStyle = '#0d0d0d'
  g.textAlign = 'center'
  g.textBaseline = 'alphabetic'
  g.font = '500 4.4px Geist, "Helvetica Neue", Arial, sans-serif'
  const ring = 7.7
  const text = [...'HOP COUNT·HOP COUNT·']
  const wide = text.map((t) => (t === '·' ? 3 : g.measureText(t).width))
  const space = (2 * Math.PI * ring - wide.reduce((a, b) => a + b, 0)) / text.length
  let along = -(wide.slice(0, 9).reduce((a, b) => a + b, 0) + 8 * space) / 2
  text.forEach((t, i) => {
    g.save()
    g.rotate((along + wide[i] / 2) / ring)
    if (t === '·') dot(0, -ring - 1.55, 0.5, '#0d0d0d')
    else g.fillText(t, 0, -ring)
    g.restore()
    along += wide[i] + space
  })
  dot(0, 0, 1.6, '#0d0d0d')
  return c
}

/** The label with a sign on it: the number of hops, or a question mark. */
function paintSign(sign: string) {
  const c = document.createElement('canvas')
  c.width = c.height = SIGN_SIZE
  const g = c.getContext('2d')
  if (!g) return c
  const middle = SIGN_SIZE / 2
  g.fillStyle = '#e8e7e4'
  g.fillRect(0, 0, SIGN_SIZE, SIGN_SIZE)
  g.fillStyle = '#0d0d0d'
  g.textAlign = 'center'
  const face = (px: number) => {
    g.font = `${px}px "Archivo Black", Geist, Arial, sans-serif`
    return g.measureText(sign)
  }
  const wide = face(440).width
  // Two digits fit as well.
  const m = face(sign === '?' ? 400 : Math.min(440, (440 * 400) / wide))
  g.fillText(sign, middle, middle + (m.actualBoundingBoxAscent - m.actualBoundingBoxDescent) / 2)
  return c
}

function compile(gl: WebGLRenderingContext) {
  const program = gl.createProgram()
  const shaders = (
    [
      [gl.VERTEX_SHADER, VERTEX],
      [gl.FRAGMENT_SHADER, FRAGMENT],
    ] as const
  ).map(([type, source]) => {
    const shader = gl.createShader(type)!
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    gl.attachShader(program, shader)
    return shader
  })
  gl.bindAttribLocation(program, 0, 'p')
  gl.linkProgram(program)
  shaders.forEach((shader) => gl.deleteShader(shader))
  if (gl.getProgramParameter(program, gl.LINK_STATUS)) return program
  gl.deleteProgram(program)
  return null
}

/**
 * Starts the 3D record on the canvas. Null when the browser has no WebGL:
 * then the flat record stays. `onLost` is called when the browser takes
 * WebGL away later.
 */
export function startRecord(canvas: HTMLCanvasElement, onLost: () => void): RecordRenderer | null {
  const gl = canvas.getContext('webgl', { alpha: true, premultipliedAlpha: true, antialias: false, depth: false })
  if (!gl) return null
  const program = compile(gl)
  if (!program) return null
  gl.useProgram(program)
  const buffer = gl.createBuffer()
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer)
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
  const at = (name: string) => gl.getUniformLocation(program, name)
  const uSize = at('uSize')
  const uTurn = at('uTurn')
  const uSpin = at('uSpin')
  const uSign = at('uSign')
  gl.uniform1i(at('uFace'), 0)
  gl.uniform1i(at('uSignFace'), 1)

  const textures = [0, 1].map((unit) => {
    const texture = gl.createTexture()
    gl.activeTexture(gl.TEXTURE0 + unit)
    gl.bindTexture(gl.TEXTURE_2D, texture)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
    return texture
  })
  const put = (unit: number, picture: HTMLCanvasElement) => {
    gl.activeTexture(gl.TEXTURE0 + unit)
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture)
    gl.generateMipmap(gl.TEXTURE_2D)
  }

  let view: RecordView = { sign: '', spinning: false, following: false, hidden: true }
  /** The sign painted on the sign texture. */
  let painted = ''
  const paint = () => {
    put(0, paintFace())
    painted = view.sign
    put(1, paintSign(painted))
  }
  paint()

  /** The lean towards the mouse now and where it goes, the speed of turning, the angle, and how much the sign shows. */
  const now = { x: 0, y: 0, speed: 0, spin: 0, sign: 0 }
  const goal = { x: 0, y: 0 }
  let frame = 0
  let last = 0
  let stopped = false
  let first = true

  /** As many pixels as the canvas has on the screen, at most twice as many as CSS pixels. */
  const fit = () => {
    const size = Math.max(1, Math.round(canvas.clientWidth * Math.min(2, window.devicePixelRatio || 1)))
    if (canvas.width === size && canvas.height === size) return
    canvas.width = canvas.height = size
    gl.viewport(0, 0, size, size)
    gl.uniform1f(uSize, size)
  }

  const draw = () => {
    const follow = rad(FOLLOW)
    const m = mul(mul(rotX(now.y * follow), rotY(now.x * follow)), mul(rotZ(rad(TURN)), rotX(rad(-REST))))
    gl.uniformMatrix3fv(uTurn, false, [0, 1, 2].flatMap((j) => [m[0][j], m[1][j], m[2][j]]))
    gl.uniform1f(uSpin, now.spin)
    gl.uniform1f(uSign, now.sign)
    gl.clearColor(0, 0, 0, 0)
    gl.clear(gl.COLOR_BUFFER_BIT)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }

  const step = (t: number) => {
    const dt = Math.min(50, t - last)
    last = t
    const run = view.spinning && !view.hidden ? 1 : 0
    const sign = view.sign ? 1 : 0
    if (sign && view.sign !== painted) {
      painted = view.sign
      put(1, paintSign(painted))
    }
    // The sign comes and goes in 0.1 s.
    now.sign += Math.max(-dt / 100, Math.min(dt / 100, sign - now.sign))
    const k = 1 - Math.exp(-dt / 110)
    now.x += (goal.x - now.x) * k
    now.y += (goal.y - now.y) * k
    // Runs out and up again, like a turntable.
    now.speed += (run - now.speed) * (1 - Math.exp(-dt / 260))
    if (!run && now.speed < 0.004) now.speed = 0
    now.spin = (now.spin + (((now.speed * dt) / 1000) * 2 * Math.PI) / ROUND) % (2 * Math.PI)
    draw()
    const busy = run || now.speed || now.sign !== sign || Math.abs(goal.x - now.x) + Math.abs(goal.y - now.y) > 0.0015
    frame = busy && !view.hidden ? requestAnimationFrame(step) : 0
  }

  const wake = () => {
    if (frame || stopped || view.hidden) return
    last = performance.now()
    frame = requestAnimationFrame(step)
  }

  const move = (event: PointerEvent) => {
    if (!view.following || view.hidden || event.pointerType === 'touch') return
    const box = canvas.getBoundingClientRect()
    if (!box.width) return
    goal.x = Math.tanh((event.clientX - box.left - box.width / 2) / box.width)
    goal.y = Math.tanh((event.clientY - box.top - box.height / 2) / box.height)
    wake()
  }
  const rest = () => {
    goal.x = goal.y = 0
    wake()
  }
  window.addEventListener('pointermove', move)
  document.documentElement.addEventListener('pointerleave', rest)

  const sizes =
    typeof ResizeObserver === 'function'
      ? new ResizeObserver(() => {
          fit()
          // Drawn at once, so a new size never shows an empty canvas.
          draw()
        })
      : null
  sizes?.observe(canvas)
  // Zooming or moving to another screen changes the pixels per CSS pixel.
  const refit = () => {
    fit()
    draw()
  }
  window.addEventListener('resize', refit)

  const stop = () => {
    if (stopped) return
    stopped = true
    cancelAnimationFrame(frame)
    frame = 0
    sizes?.disconnect()
    window.removeEventListener('resize', refit)
    window.removeEventListener('pointermove', move)
    document.documentElement.removeEventListener('pointerleave', rest)
    canvas.removeEventListener('webglcontextlost', lost)
  }
  const lost = () => {
    stop()
    onLost()
  }
  canvas.addEventListener('webglcontextlost', lost)

  // Once the fonts are in, the label is painted again with them.
  document.fonts
    ?.load('500 40px Geist', 'HOP COUNT·')
    .then(() => document.fonts.load('40px "Archivo Black"', '?0123456789'))
    .then(
      () => {
        if (stopped || gl.isContextLost()) return
        paint()
        draw()
      },
      () => {},
    )

  fit()
  draw()

  return {
    show(next) {
      if (stopped) return
      view = next
      // A record that should turn is turning already when it first shows.
      if (first) now.speed = view.spinning && !view.hidden ? 1 : 0
      first = false
      if (!view.following) rest()
      if (view.hidden) {
        // Out of view: stop at once, and start from rest when it comes back.
        cancelAnimationFrame(frame)
        frame = 0
        now.speed = 0
      } else wake()
    },
    stop() {
      stop()
      if (gl.isContextLost()) return
      textures.forEach((texture) => gl.deleteTexture(texture))
      gl.deleteBuffer(buffer)
      gl.deleteProgram(program)
    },
  }
}
