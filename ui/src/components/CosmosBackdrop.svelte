<script lang="ts">
  import { onMount } from 'svelte';
  import { oklchToSrgb } from '../lib/format';
  import type { ConnectionStatus } from '../lib/types';

  interface Props {
    accentHue: number;
    status: ConnectionStatus;
    animate: boolean;
    isLight: boolean;
    isOled: boolean;
    proMode: boolean;
  }

  let { accentHue, status, animate, isLight, isOled, proMode }: Props = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);

  let targetHue = 290;
  let targetConnected = 0;
  let targetAnimate = true;
  let targetLight = 0;
  let targetOled = 0;
  let targetPro = 0;
  let prevStatus: ConnectionStatus = 'disconnected';
  let ignitionProgress = -1;
  let restartLoop: (() => void) | null = null;

  $effect(() => {
    targetHue = accentHue;
    targetConnected = status === 'connected' ? 1 : status === 'connecting' || status === 'reconnecting' ? 0.55 : 0;
    targetAnimate = animate;
    targetLight = isLight ? 1 : 0;
    targetOled = isOled ? 1 : 0;
    targetPro = proMode ? 1 : 0;

    if (
      (status === 'connecting' || status === 'connected') &&
      prevStatus !== 'connecting' &&
      prevStatus !== 'connected'
    ) {
      ignitionProgress = 0;
    } else if (status === 'connected' && prevStatus === 'disconnected') {
      ignitionProgress = 0;
    }
    prevStatus = status;
    restartLoop?.();
  });

  const VERT = `#version 300 es
  in vec2 a_pos;
  void main() {
    gl_Position = vec4(a_pos, 0.0, 1.0);
  }`;

  // Единый кинематографичный WebGL2 GLSL-шейдер глубинного космоса и светлой эфирной туманности:
  // - настоящая domain-warped fBM туманность
  // - субпиксельное 3-слойное звёздное поле (без крестиков и планет)
  // - световая волна пробуждения (ignition wave) сквозь волокна туманности при активации
  // - полноценный режим Daylight Pearl Nebula для светлой темы
  const FRAG = `#version 300 es
  precision highp float;
  out vec4 outColor;

  uniform vec2 u_res;
  uniform float u_phase;
  uniform float u_conn;
  uniform float u_light;
  uniform float u_oled;
  uniform float u_pro;
  uniform float u_ignition_phase;
  uniform float u_ignition_amp;
  uniform vec3 u_accent_rgb;
  uniform vec3 u_accent_deep_rgb;
  uniform vec3 u_accent_prism_rgb;

  float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
  }

  float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
  }

  float fbm(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    mat2 rot = mat2(0.80, 0.60, -0.60, 0.80);
    for (int i = 0; i < 4; i++) {
      v += a * noise(p);
      p = rot * p * 2.02 + vec2(1.7, 9.2);
      a *= 0.5;
    }
    return v;
  }

  // Чистое субпиксельное процедурное звёздное поле (мягкая оптика без нарисованных крестиков)
  float starLayer(vec2 uv, float scale, float seed, float time, float density) {
    vec2 gv = fract(uv * scale) - 0.5;
    vec2 id = floor(uv * scale) + seed;
    float n = hash21(id);
    if (n < density) return 0.0;

    vec2 offset = vec2(fract(n * 31.7) - 0.5, fract(n * 67.3) - 0.5) * 0.72;
    float d = length(gv - offset);
    float size = mix(0.018, 0.058, fract(n * 113.1));
    float twinkle = 0.68 + 0.32 * sin(time * (0.9 + fract(n * 17.9) * 1.4) + n * 41.0);
    float core = smoothstep(size, 0.0, d);
    float halo = exp(-d * 24.0) * 0.35;
    return (core * core + halo) * twinkle * mix(0.45, 1.0, fract(n * 19.3));
  }

  void main() {
    vec2 uv = gl_FragCoord.xy / max(u_res, vec2(1.0));
    float aspect = u_res.x / max(u_res.y, 1.0);

    // Точный центр сферы (совпадает с левой зоной в Pro и центром в Compact)
    float originX = mix(0.5, min(0.42, 175.0 / max(u_res.x, 1.0)), u_pro);
    vec2 origin = vec2(originX, 0.52);

    vec2 p = (uv - origin) * vec2(aspect, 1.0);
    float dist = length(p);
    vec2 dir = dist > 0.001 ? p / dist : vec2(0.0);

    // Мягкая волна пробуждения в самой туманности при активации кнопки
    float waveFront = u_ignition_phase * 1.25;
    float wave = exp(-pow((dist - waveFront) * 3.8, 2.0)) * u_ignition_amp;
    float starWarp = wave * 0.018;

    // 1. Domain-warped глубокая космическая туманность
    vec2 np = p * 1.55 + vec2(sin(u_phase * 0.06), cos(u_phase * 0.05)) * 0.18;
    vec2 q = vec2(
      fbm(np + vec2(0.0, u_phase * 0.045)),
      fbm(np + vec2(5.2, 1.3 - u_phase * 0.038))
    );
    vec2 r = vec2(
      fbm(np + 2.6 * q + vec2(1.7, 9.2) + u_phase * 0.025),
      fbm(np + 2.6 * q + vec2(8.3, 2.8) - u_phase * 0.022)
    );
    float nebField = fbm(np + 2.1 * r);
    float nebWisp = smoothstep(0.32, 0.88, nebField);
    float nebCore = smoothstep(0.46, 0.96, length(r) * 0.72 + nebField * 0.42);
    float sphereHalo = exp(-dist * mix(2.8, 1.65, u_conn));
    float diagonalBand = exp(-pow((uv.y - (0.36 + uv.x * 0.34)) * 2.1, 2.0));

    // Богатая многослойная газовая туманность с подсветкой волокон волной активации
    vec3 nebDarkTint = mix(u_accent_deep_rgb * 0.46, u_accent_rgb * 0.72, q.x);
    vec3 nebBrightTint = mix(u_accent_rgb, vec3(0.95, 0.93, 1.0), 0.24 * nebCore);
    float nebMask = clamp(nebWisp * (0.45 + 0.55 * diagonalBand) + sphereHalo * 0.38, 0.0, 1.0);
    float connBoost = mix(0.26, 0.92, u_conn);
    float oledScale = mix(0.74, 0.18, u_oled);

    vec3 darkBase = mix(vec3(0.010, 0.010, 0.020), vec3(0.0), u_oled);
    vec3 darkCol = darkBase;
    darkCol += mix(nebDarkTint, nebBrightTint, nebCore) * nebMask * connBoost * 0.58 * oledScale;
    darkCol += u_accent_rgb * sphereHalo * mix(0.06, 0.28, u_conn) * oledScale;
    // Проходящая волна подсвечивает газовые волокна туманности изнутри
    darkCol += mix(u_accent_rgb, vec3(1.0), 0.36) * wave * (0.22 + 0.85 * nebWisp);

    // 2. Субпиксельное 3-слойное звёздное поле (глубина + лёгкий радиальный параллакс на волне)
    vec2 sUv = (uv - origin) * vec2(aspect, 1.0) - dir * starWarp;
    vec2 driftFar = vec2(u_phase * 0.0025, -u_phase * 0.0012);
    vec2 driftMid = vec2(u_phase * 0.0055, -u_phase * 0.0028);
    vec2 driftNear = vec2(u_phase * 0.009, -u_phase * 0.0045);

    float sFar = starLayer(sUv + driftFar, 56.0, 11.3, u_phase, 0.928);
    float sMid = starLayer(sUv + driftMid, 33.0, 29.7, u_phase * 1.15, 0.952);
    float sNear = starLayer(sUv + driftNear, 18.0, 71.1, u_phase * 1.35, 0.974);

    float starVis = mix(0.58, 1.0, u_conn) * (1.0 - nebWisp * 0.28);
    vec3 starCol = vec3(0.90, 0.92, 1.0) * sFar * 0.55;
    starCol += mix(vec3(0.84, 0.90, 1.0), vec3(1.0, 0.96, 0.92), 0.45) * sMid * 0.78;
    starCol += mix(vec3(1.0), u_accent_rgb, 0.26) * sNear * 0.95;
    darkCol += starCol * starVis * (1.0 + wave * 1.35);

    // Деликатное виньетирование краёв (в OLED — абсолютный #000000 по краям)
    float vig = 1.0 - smoothstep(0.65, 1.55, length((uv - 0.5) * vec2(aspect * 0.85, 1.05)));
    darkCol *= mix(mix(0.65, 0.0, u_oled), 1.0, vig);

    // 3. Prismatic Daylight Aurora & Caustics (собственный выразительный стиль светлой темы)
    vec3 lightBase = vec3(0.955, 0.948, 0.985);
    float causticRidge = pow(clamp(1.0 - abs(nebField * 2.0 - 1.05), 0.0, 1.0), 3.2);
    float ridgeMask = causticRidge * (0.45 + 0.55 * diagonalBand);

    vec3 lightCol = lightBase;
    // Акварельно-опаловые облака акцента и призматического полутона
    vec3 flowAccent = mix(u_accent_rgb, u_accent_deep_rgb, nebCore * 0.48);
    lightCol = mix(lightCol, flowAccent, nebWisp * mix(0.16, 0.42, u_conn) * (0.58 + 0.42 * diagonalBand));
    lightCol = mix(lightCol, u_accent_prism_rgb, nebCore * mix(0.10, 0.30, u_conn) * (0.45 + 0.55 * q.y));

    // Глубокое цветное свечение за самой сферой
    lightCol = mix(lightCol, mix(u_accent_rgb, u_accent_prism_rgb, 0.35), sphereHalo * mix(0.12, 0.38, u_conn));

    // Солнечные каустические гребни (как блики сквозь хрусталь / воду)
    vec3 sunGlint = mix(vec3(1.0), u_accent_prism_rgb, 0.14);
    lightCol = mix(lightCol, sunGlint, clamp(ridgeMask * mix(0.32, 0.78, u_conn), 0.0, 0.85));

    // Призматическая волна пробуждения при активации кнопки
    vec3 waveTint = mix(u_accent_rgb, u_accent_prism_rgb, 0.5 + 0.5 * sin(dist * 7.0 - u_ignition_phase * 5.0));
    lightCol = mix(lightCol, waveTint, clamp(wave * (0.28 + 0.58 * nebWisp), 0.0, 0.62));
    lightCol = mix(lightCol, vec3(1.0), clamp(wave * 0.42 * (0.35 + 0.65 * ridgeMask), 0.0, 0.60));

    // Цветные световые пылинки (Sun Motes) — отлично читаются на светлом жемчуге
    float moteStrength = mix(0.32, 0.92, u_conn);
    vec3 moteTintA = mix(u_accent_deep_rgb, u_accent_rgb, 0.42);
    vec3 moteTintB = mix(u_accent_prism_rgb, u_accent_deep_rgb, 0.50);
    lightCol = mix(lightCol, moteTintA, clamp(sNear * 0.62 * moteStrength, 0.0, 0.68));
    lightCol = mix(lightCol, moteTintB, clamp(sMid * 0.44 * moteStrength, 0.0, 0.48));
    lightCol = mix(lightCol, u_accent_rgb, clamp(sFar * 0.22 * moteStrength, 0.0, 0.26));

    // Деликатное светло-лавандовое виньетирование по углам для глубины объёма
    float lightVig = smoothstep(0.58, 1.52, length((uv - 0.5) * vec2(aspect * 0.88, 1.05)));
    vec3 cornerTint = mix(vec3(0.90, 0.89, 0.96), u_accent_deep_rgb, 0.10);
    lightCol = mix(lightCol, cornerTint, lightVig * 0.36);

    vec3 col = mix(darkCol, lightCol, u_light);
    outColor = vec4(col, 1.0);
  }`;

  onMount(() => {
    const canvas = canvasEl;
    if (!canvas) return;

    targetHue = accentHue;
    targetConnected = status === 'connected' ? 1 : status === 'connecting' || status === 'reconnecting' ? 0.55 : 0;
    targetAnimate = animate;
    targetLight = isLight ? 1 : 0;
    targetOled = isOled ? 1 : 0;
    targetPro = proMode ? 1 : 0;
    prevStatus = status;

    let hueSmooth = targetHue;
    let connSmooth = targetConnected;
    let lightSmooth = targetLight;
    let oledSmooth = targetOled;
    let proSmooth = targetPro;
    let phase = 0;
    let lastNow = 0;
    let rafId = 0;
    let destroyed = false;

    const gl = canvas.getContext('webgl2', {
      alpha: false,
      antialias: false,
      depth: false,
      stencil: false,
      powerPreference: 'low-power',
    });

    const resize = () => {
      const parent = canvas.parentElement;
      const w = parent ? parent.clientWidth : window.innerWidth;
      const h = parent ? parent.clientHeight : window.innerHeight;
      if (w <= 0 || h <= 0) return;
      // scale = 1.0 даёт идеальную гладкость туманности при минимальной нагрузке на GPU
      canvas.width = Math.max(1, Math.round(w));
      canvas.height = Math.max(1, Math.round(h));
      if (gl) gl.viewport(0, 0, canvas.width, canvas.height);
    };

    let cleanupGl: (() => void) | null = null;
    let renderFrame: (dt: number) => void;

    const advance = (dt: number) => {
      const k = 1 - Math.exp(-dt * 2.4);
      const kFast = 1 - Math.exp(-dt * 4.5);
      const hueDiff = ((targetHue - hueSmooth + 540) % 360) - 180;
      hueSmooth = ((hueSmooth + hueDiff * kFast) % 360 + 360) % 360;
      connSmooth += (targetConnected - connSmooth) * k;
      lightSmooth += (targetLight - lightSmooth) * kFast;
      oledSmooth += (targetOled - oledSmooth) * kFast;
      proSmooth += (targetPro - proSmooth) * kFast;
      phase += dt * (0.65 + connSmooth * 0.55);

      if (ignitionProgress >= 0) {
        ignitionProgress += dt * 0.72;
        if (ignitionProgress >= 1.5) ignitionProgress = -1;
      }
    };

    const makeFallback2d = () => {
      const ctx = canvas.getContext('2d');
      renderFrame = (dt: number) => {
        advance(dt);
        if (!ctx) return;
        const w = canvas.width;
        const h = canvas.height;
        const c1 = oklchToSrgb(0.62, 0.16, hueSmooth).map((v) => Math.round(v * 255));
        ctx.fillStyle = lightSmooth > 0.5 ? '#f6f4fd' : oledSmooth > 0.5 ? '#000000' : '#06060b';
        ctx.fillRect(0, 0, w, h);
        const grad = ctx.createRadialGradient(w * (proSmooth > 0.5 ? 0.22 : 0.5), h * 0.48, 0, w * 0.5, h * 0.5, Math.max(w, h) * 0.75);
        grad.addColorStop(0, `rgba(${c1[0]}, ${c1[1]}, ${c1[2]}, ${(0.12 + connSmooth * 0.22).toFixed(3)})`);
        grad.addColorStop(1, 'rgba(0,0,0,0)');
        ctx.fillStyle = grad;
        ctx.fillRect(0, 0, w, h);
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

          const uRes = gl.getUniformLocation(prog, 'u_res');
          const uPhase = gl.getUniformLocation(prog, 'u_phase');
          const uConn = gl.getUniformLocation(prog, 'u_conn');
          const uLight = gl.getUniformLocation(prog, 'u_light');
          const uOled = gl.getUniformLocation(prog, 'u_oled');
          const uPro = gl.getUniformLocation(prog, 'u_pro');
          const uIgnPhase = gl.getUniformLocation(prog, 'u_ignition_phase');
          const uIgnAmp = gl.getUniformLocation(prog, 'u_ignition_amp');
          const uAccentRgb = gl.getUniformLocation(prog, 'u_accent_rgb');
          const uAccentDeepRgb = gl.getUniformLocation(prog, 'u_accent_deep_rgb');
          const uAccentPrismRgb = gl.getUniformLocation(prog, 'u_accent_prism_rgb');

          gl.useProgram(prog);

          renderFrame = (dt: number) => {
            advance(dt);
            const c1 = oklchToSrgb(0.68 - lightSmooth * 0.08, 0.17, hueSmooth);
            const c2 = oklchToSrgb(0.52 - lightSmooth * 0.04, 0.15, (hueSmooth - 32 + 360) % 360);
            const cPrism = oklchToSrgb(0.74, 0.16, (hueSmooth + 44) % 360);
            const ignP = ignitionProgress >= 0 ? ignitionProgress : 0;
            const ignAmp =
              ignitionProgress >= 0 && ignitionProgress < 1.5
                ? Math.sin((ignitionProgress / 1.5) * Math.PI)
                : 0;

            gl.uniform2f(uRes, canvas.width, canvas.height);
            gl.uniform1f(uPhase, phase);
            gl.uniform1f(uConn, connSmooth);
            gl.uniform1f(uLight, lightSmooth);
            gl.uniform1f(uOled, oledSmooth);
            gl.uniform1f(uPro, proSmooth);
            gl.uniform1f(uIgnPhase, ignP);
            gl.uniform1f(uIgnAmp, ignAmp);
            gl.uniform3f(uAccentRgb, c1[0], c1[1], c1[2]);
            gl.uniform3f(uAccentDeepRgb, c2[0], c2[1], c2[2]);
            gl.uniform3f(uAccentPrismRgb, cPrism[0], cPrism[1], cPrism[2]);
            gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
          };

          cleanupGl = () => {
            gl.deleteBuffer(buf);
            gl.deleteProgram(prog);
            gl.deleteShader(vs);
            gl.deleteShader(fs);
          };
        } else {
          makeFallback2d();
        }
      } else {
        makeFallback2d();
      }
    } else {
      makeFallback2d();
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

    const ro = new ResizeObserver(() => {
      resize();
      if (!targetAnimate) renderFrame(0.016);
    });
    if (canvas.parentElement) ro.observe(canvas.parentElement);

    const handleVis = () => {
      if (!document.hidden && targetAnimate && !rafId) {
        lastNow = 0;
        rafId = requestAnimationFrame(loop);
      }
    };
    document.addEventListener('visibilitychange', handleVis);

    resize();
    renderFrame(0.016);
    if (targetAnimate) {
      rafId = requestAnimationFrame(loop);
    }

    return () => {
      destroyed = true;
      restartLoop = null;
      if (rafId) cancelAnimationFrame(rafId);
      ro.disconnect();
      document.removeEventListener('visibilitychange', handleVis);
      cleanupGl?.();
    };
  });
</script>

<canvas
  bind:this={canvasEl}
  class="pointer-events-none absolute inset-0 z-0 h-full w-full"
  aria-hidden="true"
></canvas>
