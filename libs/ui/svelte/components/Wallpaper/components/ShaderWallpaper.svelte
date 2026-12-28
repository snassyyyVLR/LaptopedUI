<script lang="ts">
  import { invoke, SeelenCommand, SeelenEvent, subscribe } from "@seelen-ui/lib";
  import type { DefinedWallProps } from "../types";
  import { getWallpaperStyles } from "../utils";

  // Animated ink-marble shader wallpaper.
  //
  // The GLSL is a pure function of (canvas, u_time) with u_time 2*PI-periodic. To stay almost
  // free, the shell bakes the expensive field only PHASES times per loop, each bake rendered
  // once, and plays the loop by crossfading two stacked canvases with a Web Animations opacity
  // animation (compositor-only, no per-frame shader work, no rAF). While one canvas is fading
  // in the other one is re-baked with the following phase. Keep the two shader files
  // (laptoped-midnight-violet, laptoped-rose-quartz) in sync with these constants.
  const PHASES = 16;
  const PHASE_MS = 3000; // 48 s loop, one bake every 3 s
  // the bake is rendered at native-ish resolution, but capped to avoid huge backing stores
  // (VRAM) on multi-monitor / high-DPI setups
  const MAX_PIXELS = 3840 * 2160;
  const MAX_DPR = 2;

  const VERTEX_SHADER = `attribute vec2 a_pos;
varying vec2 v_coords;
void main() {
  v_coords = a_pos * 0.5 + 0.5;
  gl_Position = vec4(a_pos, 0.0, 1.0);
}`;

  let { definition, config, onLoad, paused }: DefinedWallProps = $props();

  let canvasA: HTMLCanvasElement | undefined = $state();
  let canvasB: HTMLCanvasElement | undefined = $state();

  // Mutable mirror of `paused` so the animator loop can poll it without re-running the effect.
  const pausedState = { value: false };
  $effect(() => {
    pausedState.value = !!paused;
    debugLog(`paused=${pausedState.value} (${definition.id})`);
  });

  // One renderer per shader: LaptopedWM can render the same shader as its desktop canvas
  // background. While it reports doing so for this wallpaper, yield completely (no WebGL, no
  // animation) so the shader never runs on both surfaces at once.
  let wmBackgroundId = $state<string | null>(null);

  function backgroundIdOf(data: unknown): string | null {
    if (!data || typeof data !== "object") {
      return null;
    }
    const background = (data as { background?: { id?: unknown } | null }).background;
    return background && typeof background.id === "string" ? background.id : null;
  }

  subscribe(SeelenEvent.LaptopedWmMessage, ({ payload }) => {
    const data = payload.data as Record<string, unknown> | null;
    if (payload.event === "desktop.background") {
      wmBackgroundId = typeof data?.id === "string" ? data.id : null;
    } else if (payload.event === "overview.opened") {
      wmBackgroundId = backgroundIdOf(data);
    } else if (payload.event === "overview.closed") {
      wmBackgroundId = null;
    }
  });

  /** The bridge may connect after LaptopedWM opened its canvas: ask for the current state. */
  async function refreshBackground() {
    try {
      const status = await invoke(SeelenCommand.LaptopedWmSendCommand, {
        command: "status",
        payload: null,
      });
      wmBackgroundId = backgroundIdOf(status);
    } catch {
      wmBackgroundId = null;
    }
  }

  subscribe(SeelenEvent.LaptopedWmStatusChanged, ({ payload }) => {
    if (payload.connected) {
      void refreshBackground();
    } else {
      wmBackgroundId = null;
    }
  });

  void refreshBackground();

  const yielded = $derived(wmBackgroundId === definition.id);

  function debugLog(message: string) {
    invoke(SeelenCommand.LogFromWebview, { level: 3, message, location: "shader-wp" }).catch(() => {});
  }

  $effect(() => {
    if (yielded) {
      onLoad?.();
      return;
    }
    const a = canvasA;
    const b = canvasB;
    const source = definition.shader?.trim() ?? "";
    debugLog(`effect run id=${definition.id} a=${!!a} b=${!!b} src=${source.length} paused=${paused}`);
    if (!a || !b || !source) {
      return;
    }
    const animator = createShaderAnimator(a, b, source, () => onLoad?.(), () => pausedState.value);
    return () => {
      debugLog(`effect cleanup id=${definition.id}`);
      animator.dispose();
    };
  });

  function resolveScale(width: number, height: number): number {
    const dpr = Math.min(window.devicePixelRatio || 1, MAX_DPR);
    const area = width * height;
    if (area * dpr * dpr > MAX_PIXELS) {
      return Math.sqrt(MAX_PIXELS / area);
    }
    return dpr;
  }

  function compileShader(gl: WebGLRenderingContext, type: number, source: string): WebGLShader | null {
    const shader = gl.createShader(type);
    if (!shader) {
      return null;
    }
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      console.error("Shader wallpaper failed to compile:", gl.getShaderInfoLog(shader));
      gl.deleteShader(shader);
      return null;
    }
    return shader;
  }

  interface PhaseRenderer {
    el: HTMLCanvasElement;
    draw: (angle: number) => boolean;
    dispose: () => void;
  }

  function createPhaseRenderer(el: HTMLCanvasElement, fragmentSource: string): PhaseRenderer | null {
    const gl = el.getContext("webgl", {
      alpha: false,
      antialias: false,
      depth: false,
      stencil: false,
      premultipliedAlpha: false,
      preserveDrawingBuffer: false,
      powerPreference: "low-power",
    });
    if (!gl) {
      return null;
    }

    const vs = compileShader(gl, gl.VERTEX_SHADER, VERTEX_SHADER);
    const withPrecision = /precision\s+(low|medium|high)p/.test(fragmentSource)
      ? fragmentSource
      : `precision highp float;\n${fragmentSource}`;
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, withPrecision);
    if (!vs || !fs) {
      return null;
    }

    const program = gl.createProgram();
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      console.error("Shader wallpaper failed to link:", gl.getProgramInfoLog(program));
      gl.deleteProgram(program);
      return null;
    }

    const buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    const position = gl.getAttribLocation(program, "a_pos");
    gl.enableVertexAttribArray(position);
    gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);
    const sizeLocation = gl.getUniformLocation(program, "size");
    const cameraLocation = gl.getUniformLocation(program, "u_camera");
    const timeLocation = gl.getUniformLocation(program, "u_time");

    let lost = false;
    const onLost = (event: Event) => {
      event.preventDefault();
      lost = true;
    };
    el.addEventListener("webglcontextlost", onLost);

    return {
      el,
      draw(angle: number): boolean {
        if (lost) {
          return false;
        }
        const cssWidth = el.clientWidth;
        const cssHeight = el.clientHeight;
        if (cssWidth < 1 || cssHeight < 1) {
          return false;
        }
        const scale = resolveScale(cssWidth, cssHeight);
        const width = Math.max(1, Math.round(cssWidth * scale));
        const height = Math.max(1, Math.round(cssHeight * scale));
        if (el.width !== width || el.height !== height) {
          el.width = width;
          el.height = height;
        }
        gl.viewport(0, 0, width, height);
        gl.useProgram(program);
        gl.uniform2f(sizeLocation, width, height);
        gl.uniform2f(cameraLocation, 0, 0);
        gl.uniform1f(timeLocation, angle);
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        gl.flush();
        return true;
      },
      dispose() {
        el.removeEventListener("webglcontextlost", onLost);
        gl.deleteProgram(program);
        gl.deleteBuffer(buffer);
        gl.getExtension("WEBGL_lose_context")?.loseContext();
      },
    };
  }

  function createShaderAnimator(
    elA: HTMLCanvasElement,
    elB: HTMLCanvasElement,
    fragmentSource: string,
    onFirstDraw: () => void,
    isPaused: () => boolean,
  ) {
    const TWO_PI = Math.PI * 2;
    const renderA = createPhaseRenderer(elA, fragmentSource);
    const renderB = createPhaseRenderer(elB, fragmentSource);
    if (!renderA || !renderB) {
      console.error("Shader wallpapers require WebGL");
      onFirstDraw();
      return { dispose() {} };
    }

    const angleOf = (index: number) => TWO_PI * ((((index % PHASES) + PHASES) % PHASES) / PHASES);

    let stopped = false;
    let currentAnim: Animation | null = null;
    let visible = renderA;
    let hidden = renderB;
    let phase = 0;

    elA.style.opacity = "1";
    elB.style.opacity = "0";
    renderA.draw(angleOf(0));
    renderB.draw(angleOf(1));
    onFirstDraw();

    let resizeTimer: ReturnType<typeof setTimeout> | undefined;
    const observer = new ResizeObserver(() => {
      clearTimeout(resizeTimer);
      resizeTimer = setTimeout(() => {
        visible.draw(angleOf(phase));
        hidden.draw(angleOf(phase + 1));
      }, 150);
    });
    observer.observe(elA);

    const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

    debugLog(`animator created paused=${isPaused()}`);
    (async () => {
      let waitingLogged = false;
      while (!stopped) {
        if (isPaused()) {
          if (!waitingLogged) {
            waitingLogged = true;
            debugLog("loop waiting (paused)");
          }
          await sleep(250);
          continue;
        }
        if (waitingLogged) {
          waitingLogged = false;
          debugLog("loop resumed");
        }
        // the hidden canvas already holds the next phase; fade it in over the compositor
        const anim = hidden.el.animate([{ opacity: 0 }, { opacity: 1 }], {
          duration: PHASE_MS,
          easing: "linear",
          fill: "forwards",
        });
        currentAnim = anim;
        try {
          await anim.finished;
        } catch {
          debugLog("anim.finished rejected");
        }
        currentAnim = null;
        if (stopped) {
          break;
        }
        hidden.el.style.opacity = "1";
        anim.cancel();
        visible.el.style.opacity = "0";
        const swap = visible;
        visible = hidden;
        hidden = swap;
        phase = (phase + 1) % PHASES;
        debugLog(`phase=${phase}`);
        hidden.draw(angleOf(phase + 1));
      }
      debugLog("loop exited");
    })();

    return {
      dispose() {
        stopped = true;
        currentAnim?.cancel();
        observer.disconnect();
        clearTimeout(resizeTimer);
        renderA.dispose();
        renderB.dispose();
      },
    };
  }
</script>

{#if !yielded}
  <canvas bind:this={canvasA} id={definition.id} class="wallpaper" style={getWallpaperStyles(config)}></canvas>
  <canvas bind:this={canvasB} class="wallpaper" style={getWallpaperStyles(config)}></canvas>
{/if}

<style>
  .wallpaper {
    position: absolute;
    inset: 0;
    display: block;
    width: 100%;
    height: 100%;
    will-change: opacity;
  }
</style>
