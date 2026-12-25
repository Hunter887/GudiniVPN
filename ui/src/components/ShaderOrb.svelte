<script lang="ts">
  import { onMount } from 'svelte';
  import { oklchToSrgb } from '../lib/format';
  import type { ConnectionStatus } from '../lib/types';

  interface Props {
    status: ConnectionStatus;
    accentHue: number;
    trafficIntensity: number;
    animate: boolean;
    busy: boolean;
    isLight?: boolean;
    onClick: () => void;
  }

  let {
    status,
    accentHue,
    trafficIntensity,
    animate,
    busy,
    isLight = false,
    onClick,
  }: Props = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);

  let targetMouse = { x: 0, y: 0 };
  let smoothMouse = { x: 0, y: 0 };
  let targetState = 0;
  let targetTraffic = 0;
  let targetHue = 290;
  let targetAnimate = true;
  let targetLight = false;
  let targetHover = 0;

  let clickPulse = 0;
  let restartLoop: (() => void) | null = null;

  function stateValue(s: ConnectionStatus): number {
    if (s === 'connected') return 1.0;
    if (s === 'connecting' || s === 'reconnecting' || s === 'disconnecting') return 0.52;
    return 0.0;
  }

  $effect(() => {
    targetState = stateValue(status);
    targetTraffic = trafficIntensity;
    targetHue = accentHue;
    targetAnimate = animate;
    targetLight = isLight;
    restartLoop?.();
  });

  function handlePointerMove(e: PointerEvent) {
    targetHover = 1;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    targetMouse.x = ((e.clientX - rect.left) / rect.width - 0.5) * 2;
    targetMouse.y = -((e.clientY - rect.top) / rect.height - 0.5) * 2;
  }

  function handlePointerLeave() {
    targetHover = 0;
    targetMouse.x = 0;
    targetMouse.y = 0;
  }

  function handleClick() {
    clickPulse = 1.0;
    onClick();
  }

  const VERT = `#version 300 es
  in vec2 a_pos;
  out vec2 v_uv;
  void main() {
    v_uv = a_pos * 0.5 + 0.5;
    gl_Position = vec4(a_pos, 0.0, 1.0);
  }`;

  // Объёмная космическая плазменная сфера (4-октавный fBM + Fresnel rim)
  // с точным OKLCH -> sRGB цветом и непрерывной монотонной фазой без рывков.
  const FRAG = `#version 300 es
  precision highp float;
  in vec2 v_uv;
  out vec4 outColor;

  uniform float u_phase;
  uniform float u_click_phase;
  uniform vec2 u_mouse;
  uniform float u_hover;
  uniform float u_click;
  uniform float u_state;
  uniform float u_traffic;
  uniform float u_light;
  uniform vec3 u_accent_rgb;
  uniform vec3 u_accent_deep_rgb;

  float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453123);
  }

  float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(
      mix(hash(i + vec2(0.0, 0.0)), hash(i + vec2(1.0, 0.0)), u.x),
      mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x),
      u.y
    );
  }

  float fbm(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    mat2 rot = mat2(0.8, 0.6, -0.6, 0.8);
    for (int i = 0; i < 4; i++) {
      v += a * noise(p);
      p = rot * p * 2.04 + vec2(1.7, 9.2);
      a *= 0.5;
    }
    return v;
  }

  void main() {
    vec2 uv = (v_uv - 0.5) * 2.0;
    float rRaw = length(uv);
    if (rRaw >= 0.995) {
      outColor = vec4(0.0);
      return;
    }

    float ang = atan(uv.y, uv.x);
    float wobble = sin(ang * 3.0 + u_phase * 1.1) * 0.011 + sin(ang * 5.0 - u_phase * 0.72) * 0.006;
    float energy = 0.18 + u_state * 0.82 + u_traffic * 0.55;
    float clickWave = u_click * 0.048 * sin(rRaw * 16.0 - u_click_phase);
    float radius = 0.495 + (wobble + clickWave) * energy;

    // Широкий мягкий космический ореол (в светлой теме — мягкая цветная тень под сферой)
    float edgeFade = smoothstep(0.96, radius + 0.025, rRaw);
    float halo = exp(-max(rRaw - radius, 0.0) * (4.6 - u_state * 1.3)) * edgeFade;
    float haloStrength = mix(mix(0.11, 0.58, u_state), mix(0.22, 0.44, u_state), u_light)
      + u_hover * 0.08 + u_traffic * 0.12;
    vec3 idleHaloTint = mix(vec3(0.46, 0.48, 0.60), mix(u_accent_deep_rgb, vec3(0.36, 0.34, 0.54), 0.45), u_light);
    vec3 activeHaloTint = mix(u_accent_rgb, u_accent_deep_rgb, 0.30 + 0.30 * sin(ang + u_phase * 0.42));
    vec3 haloCol = mix(idleHaloTint, activeHaloTint, smoothstep(0.05, 0.88, u_state));
    float haloAlpha = clamp(halo * haloStrength, 0.0, 0.82);

    float sphereMask = 1.0 - smoothstep(radius - 0.014, radius + 0.008, rRaw);
    if (sphereMask <= 0.001) {
      outColor = vec4(haloCol * haloAlpha, haloAlpha);
      return;
    }

    vec2 sp = uv / max(radius, 0.001);
    float spLen = length(sp);
    float z = sqrt(max(0.0, 1.0 - dot(sp, sp)));
    vec3 n = normalize(vec3(sp, z));
    vec3 lightDir = normalize(vec3(-0.34 + u_mouse.x * 0.42, 0.48 + u_mouse.y * 0.42, 0.88));
    vec3 viewDir = vec3(0.0, 0.0, 1.0);

    vec2 drift1 = vec2(sin(u_phase * 0.22), cos(u_phase * 0.18)) * 1.42;
    vec2 drift2 = vec2(cos(u_phase * 0.16), -sin(u_phase * 0.20)) * 1.32;
    vec2 q = sp * (1.72 + u_state * 0.52) + drift1 + u_mouse * 0.22;
    vec2 warp = vec2(fbm(q + drift2), fbm(q + vec2(4.2, -2.7) - drift2 * 0.8));
    float flow = fbm(q + warp * (1.15 + u_state * 0.65 + u_traffic * 0.52));
    float filaments = smoothstep(0.28, 0.84, flow);
    float centerDim = mix(0.68, 1.0, smoothstep(0.06, 0.64, spLen));

    // Спящий обсидианово-космический шар в Idle
    vec3 idleDark = vec3(0.068, 0.072, 0.098);
    vec3 idleLight = vec3(0.84, 0.85, 0.90);
    vec3 idleBase = mix(idleDark, idleLight, u_light);
    vec3 idleSmoke = mix(vec3(0.18, 0.19, 0.25), vec3(0.64, 0.65, 0.74), u_light);
    vec3 idleCore = mix(idleBase, idleSmoke, filaments * 0.56);

    // Живые акцентные нити туманности внутри глубокого ядра в Connected
    vec3 activeDark = mix(vec3(0.032, 0.028, 0.056), u_accent_deep_rgb * 0.28, 0.70);
    vec3 activeLight = mix(vec3(0.88, 0.87, 0.94), u_accent_rgb * 0.82, 0.42);
    vec3 activeBase = mix(activeDark, activeLight, u_light);
    vec3 plasma = mix(u_accent_deep_rgb, u_accent_rgb, clamp(warp.x * 1.15, 0.0, 1.0));
    vec3 activeCore = mix(activeBase, plasma, clamp(filaments * centerDim * 0.92, 0.0, 0.96));
    activeCore += u_accent_rgb * pow(filaments, 2.2) * centerDim * mix(0.48 + u_traffic * 0.34, 0.20 + u_traffic * 0.18, u_light);

    vec3 coreCol = mix(idleCore, activeCore, smoothstep(0.02, 0.95, u_state));

    // Мягкий Fresnel rim light + стеклянный блик (усиленный контур и тень в светлой теме)
    float fresnel = pow(1.0 - max(dot(n, viewDir), 0.0), 2.65);
    float lightRimEdge = smoothstep(0.66, 0.99, spLen);
    vec3 idleRim = mix(
      vec3(0.66, 0.68, 0.80),
      mix(u_accent_deep_rgb, vec3(0.32, 0.30, 0.48), 0.45),
      u_light
    ) * fresnel * mix(0.44, 0.78, u_light);
    vec3 activeRimTint = mix(mix(u_accent_rgb, vec3(1.0), 0.34), mix(u_accent_deep_rgb, vec3(0.28, 0.24, 0.44), 0.22), u_light);
    vec3 activeRim = activeRimTint * fresnel * mix(1.18, 0.86, u_light);
    vec3 rimCol = mix(idleRim, activeRim, u_state);

    vec3 halfVec = normalize(lightDir + viewDir);
    float spec = pow(max(dot(n, halfVec), 0.0), 20.0) * mix(0.24, 0.34, u_light);
    float softSpec = pow(max(dot(n, lightDir), 0.0), 3.0) * mix(0.08, 0.12, u_light);
    float hoverGlow = u_hover * (0.045 + 0.03 * u_state);

    float lightShade = mix(1.0, 0.82 + 0.18 * z - lightRimEdge * 0.14 * (1.0 - u_state), u_light);
    vec3 sphereCol = coreCol * lightShade + rimCol * (1.0 + hoverGlow) + vec3(1.0) * (spec + softSpec);
    float sphereAlpha = mix(0.95, 0.96, u_light);
    float outAlpha = mix(haloAlpha, sphereAlpha, sphereMask);
    vec3 outCol = mix(haloCol * haloAlpha, sphereCol * sphereAlpha, sphereMask);
    outColor = vec4(outCol, clamp(outAlpha, 0.0, 1.0));
  }`;

  onMount(() => {
    const canvas = canvasEl;
    if (!canvas) return;

    targetState = stateValue(status);
    targetTraffic = trafficIntensity;
    targetHue = accentHue;
    targetAnimate = animate;
    targetLight = isLight;

    let stateSmooth = targetState;
    let trafficSmooth = targetTraffic;
    let hueSmooth = targetHue;
    let lightSmooth = targetLight ? 1 : 0;
    let hoverSmooth = 0;
    let phase = 0;
    let clickPhase = 0;
    let lastNow = 0;
    let rafId = 0;
    let destroyed = false;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const size = 276;
    canvas.width = size * dpr;
    canvas.height = size * dpr;

    const gl = canvas.getContext('webgl2', {
      alpha: true,
      premultipliedAlpha: true,
      antialias: true,
    });

    let cleanupGl: (() => void) | null = null;
    let renderFrame: (dt: number) => void;

    const advance = (dt: number) => {
      const kMouse = 1 - Math.exp(-dt * 5.6);
      const kState = 1 - Math.exp(-dt * 2.8);
      const kFast = 1 - Math.exp(-dt * 4.0);

      smoothMouse.x += (targetMouse.x - smoothMouse.x) * kMouse;
      smoothMouse.y += (targetMouse.y - smoothMouse.y) * kMouse;
      hoverSmooth += (targetHover - hoverSmooth) * kMouse;
      stateSmooth += (targetState - stateSmooth) * kState;
      trafficSmooth += (targetTraffic - trafficSmooth) * kFast;
      lightSmooth += ((targetLight ? 1 : 0) - lightSmooth) * kFast;

      const hueDiff = ((targetHue - hueSmooth + 540) % 360) - 180;
      hueSmooth = ((hueSmooth + hueDiff * kFast) % 360 + 360) % 360;

      clickPulse *= Math.exp(-dt * 4.4);

      const connectingBoost = targetState > 0.25 && targetState < 0.75 ? 0.9 : 0;
      const speed = 0.16 + stateSmooth * 0.54 + trafficSmooth * 0.50 + connectingBoost;
      phase += dt * speed;
      clickPhase += dt * 7.5;
    };

    const drawFallback2d = (ctx: CanvasRenderingContext2D, w: number, h: number) => {
      ctx.clearRect(0, 0, w, h);
      const cx = w / 2;
      const cy = h / 2;
      const r = w * 0.25;
      const L = 0.74 - lightSmooth * 0.20;
      const C = 0.17 + lightSmooth * 0.03;
      const [ar, ag, ab] = oklchToSrgb(L, C, hueSmooth).map((v) => Math.round(v * 255));
      const glow = ctx.createRadialGradient(cx, cy, r * 0.4, cx, cy, w * 0.47);
      glow.addColorStop(0, `rgba(${ar}, ${ag}, ${ab}, ${0.08 + stateSmooth * 0.36})`);
      glow.addColorStop(1, 'rgba(0,0,0,0)');
      ctx.fillStyle = glow;
      ctx.fillRect(0, 0, w, h);

      const sphere = ctx.createRadialGradient(
        cx - r * 0.25 + smoothMouse.x * 14,
        cy - r * 0.25 - smoothMouse.y * 14,
        r * 0.1,
        cx,
        cy,
        r,
      );
      sphere.addColorStop(0, lightSmooth > 0.5 ? 'rgba(255,255,255,0.9)' : 'rgba(255,255,255,0.18)');
      sphere.addColorStop(0.58, stateSmooth > 0.1 ? `rgba(${ar}, ${ag}, ${ab}, ${0.3 + stateSmooth * 0.55})` : 'rgba(90,94,112,0.5)');
      sphere.addColorStop(1, lightSmooth > 0.5 ? 'rgba(180,180,198,0.8)' : 'rgba(16,16,24,0.95)');
      ctx.beginPath();
      ctx.arc(cx, cy, r, 0, Math.PI * 2);
      ctx.fillStyle = sphere;
      ctx.fill();
    };

    const makeFallbackRenderer = () => {
      const ctx = canvas.getContext('2d');
      renderFrame = (dt: number) => {
        advance(dt);
        if (ctx) drawFallback2d(ctx, canvas.width, canvas.height);
      };
    };

    if (gl) {
      const compile = (type: number, src: string) => {
        const s = gl.createShader(type);
        if (!s) return null;
        gl.shaderSource(s, src);
        gl.compileShader(s);
        if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
          gl.deleteShader(s);
          return null;
        }
        return s;
      };

      const vs = compile(gl.VERTEX_SHADER, VERT);
      const fs = compile(gl.FRAGMENT_SHADER, FRAG);
      const prog = gl.createProgram();
      if (vs && fs && prog) {
        gl.attachShader(prog, vs);
        gl.attachShader(prog, fs);
        gl.linkProgram(prog);
        if (gl.getProgramParameter(prog, gl.LINK_STATUS)) {
          const buf = gl.createBuffer();
          gl.bindBuffer(gl.ARRAY_BUFFER, buf);
          gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
          const posLoc = gl.getAttribLocation(prog, 'a_pos');
          gl.enableVertexAttribArray(posLoc);
          gl.vertexAttribPointer(posLoc, 2, gl.FLOAT, false, 0, 0);

          const uPhase = gl.getUniformLocation(prog, 'u_phase');
          const uClickPhase = gl.getUniformLocation(prog, 'u_click_phase');
          const uMouse = gl.getUniformLocation(prog, 'u_mouse');
          const uHover = gl.getUniformLocation(prog, 'u_hover');
          const uClick = gl.getUniformLocation(prog, 'u_click');
          const uState = gl.getUniformLocation(prog, 'u_state');
          const uTraffic = gl.getUniformLocation(prog, 'u_traffic');
          const uLight = gl.getUniformLocation(prog, 'u_light');
          const uAccentRgb = gl.getUniformLocation(prog, 'u_accent_rgb');
          const uAccentDeepRgb = gl.getUniformLocation(prog, 'u_accent_deep_rgb');

          gl.viewport(0, 0, canvas.width, canvas.height);
          gl.useProgram(prog);

          renderFrame = (dt: number) => {
            advance(dt);
            const L = 0.74 - lightSmooth * 0.20;
            const C = 0.17 + lightSmooth * 0.03;
            const c1 = oklchToSrgb(L, C, hueSmooth);
            const c2 = oklchToSrgb(Math.max(0.28, L - 0.16), C * 0.92, (hueSmooth + 20) % 360);

            gl.clearColor(0, 0, 0, 0);
            gl.clear(gl.COLOR_BUFFER_BIT);
            gl.uniform1f(uPhase, phase);
            gl.uniform1f(uClickPhase, clickPhase);
            gl.uniform2f(uMouse, smoothMouse.x, smoothMouse.y);
            gl.uniform1f(uHover, hoverSmooth);
            gl.uniform1f(uClick, clickPulse);
            gl.uniform1f(uState, stateSmooth);
            gl.uniform1f(uTraffic, trafficSmooth);
            gl.uniform1f(uLight, lightSmooth);
            gl.uniform3f(uAccentRgb, c1[0], c1[1], c1[2]);
            gl.uniform3f(uAccentDeepRgb, c2[0], c2[1], c2[2]);
            gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
          };

          cleanupGl = () => {
            gl.deleteBuffer(buf);
            gl.deleteProgram(prog);
            gl.deleteShader(vs);
            gl.deleteShader(fs);
          };
        } else {
          makeFallbackRenderer();
        }
      } else {
        makeFallbackRenderer();
      }
    } else {
      makeFallbackRenderer();
    }

    const loop = (now: number) => {
      rafId = 0;
      if (destroyed || document.hidden) {
        lastNow = 0;
        return;
      }
      const dt = lastNow ? Math.min(Math.max((now - lastNow) * 0.001, 0), 0.05) : 0.016;
      lastNow = now;
      renderFrame(dt);
      if (targetAnimate) {
        rafId = requestAnimationFrame(loop);
      }
    };

    restartLoop = () => {
      if (destroyed || document.hidden) return;
      if (targetAnimate && !rafId) {
        lastNow = 0;
        rafId = requestAnimationFrame(loop);
      } else if (!targetAnimate) {
        renderFrame(0.016);
      }
    };

    const handleVis = () => {
      if (!document.hidden && targetAnimate && !rafId) {
        lastNow = 0;
        rafId = requestAnimationFrame(loop);
      }
    };
    document.addEventListener('visibilitychange', handleVis);

    renderFrame(0.016);
    if (targetAnimate) {
      rafId = requestAnimationFrame(loop);
    }

    return () => {
      destroyed = true;
      restartLoop = null;
      if (rafId) cancelAnimationFrame(rafId);
      document.removeEventListener('visibilitychange', handleVis);
      cleanupGl?.();
    };
  });

  let isConnected = $derived(status === 'connected');
  let isConnecting = $derived(
    status === 'connecting' || status === 'reconnecting' || status === 'disconnecting',
  );

  let labelText = $derived(
    isConnected
      ? 'Защищено'
      : isConnecting
        ? status === 'disconnecting'
          ? 'Отключаем'
          : 'Соединяем'
        : 'Подключить',
  );
</script>

<button
  type="button"
  disabled={busy}
  onclick={handleClick}
  onpointermove={handlePointerMove}
  onpointerleave={handlePointerLeave}
  class="relative flex h-[276px] w-[276px] cursor-pointer items-center justify-center rounded-full bg-transparent transition-transform duration-300 ease-out hover:scale-[1.03] active:scale-[0.97] disabled:cursor-wait focus-visible:outline-none"
  aria-label={labelText}
  title={labelText}
>
  <canvas bind:this={canvasEl} class="pointer-events-none h-[276px] w-[276px] bg-transparent"></canvas>
</button>
