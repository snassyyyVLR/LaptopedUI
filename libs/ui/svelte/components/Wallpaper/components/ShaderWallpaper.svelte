<script lang="ts">
  import { invoke, SeelenCommand, SeelenEvent, subscribe } from "@seelen-ui/lib";
  import type { DefinedWallProps } from "../types";
  import { getWallpaperStyles } from "../utils";

  // GLSL ES 1.00 (WebGL1). The wallpaper shader is a pure function of canvas position
  // (`v_coords`, `size`, `u_camera`): there is no time uniform, so the canvas is rendered once
  // per resize and costs nothing afterwards. The slow drift animation is a compositor-only CSS
  // transform over the baked canvas (overscanned 3%), so it never re-runs the shader. Keep it
  // that way — never add a rAF loop or a per-frame WebGL pass here.
  const RESIZE_DEBOUNCE_MS = 150;
  // the bake is static, so it is rendered at native-ish resolution, but capped to avoid huge
  // backing stores (VRAM) on multi-monitor / high-DPI setups
  const MAX_PIXELS = 3840 * 2160;
  const MAX_DPR = 2;

  let { definition, config, onLoad, paused }: DefinedWallProps = $props();

  let canvas: HTMLCanvasElement | undefined = $state();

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

  // Slow drift via the Web Animations API (compositor-only transform over the baked canvas,
  // same cost class as a CSS animation). Not a CSS animation on purpose: Seelen's performance
  // styles disable CSS animations when the system reports reduced motion. Wall-clock phase keeps
  // pause/resume continuous. Keep these numbers in sync with LaptopedWM's canvas drift.
  const DRIFT_MS = 36000;
  const DRIFT_KEYFRAMES: Keyframe[] = [
    { transform: "translate3d(-2.6%, -1.6%, 0) scale(1)" },
    { transform: "translate3d(2.6%, 1.6%, 0) scale(1.05)" },
  ];

  $effect(() => {
    const el = canvas;
    const frozen = !!paused;
    if (!el || yielded) {
      return;
    }
    const animation = el.animate(DRIFT_KEYFRAMES, {
      duration: DRIFT_MS,
      direction: "alternate",
      iterations: Infinity,
      easing: "ease-in-out",
    });
    animation.currentTime = Date.now();
    if (frozen) {
      animation.pause();
    }
    return () => animation.cancel();
  });

  $effect(() => {
    if (yielded) {
      onLoad?.();
      return;
    }
    const el = canvas;
    const source = definition.shader?.trim() ?? "";
    if (!el || !source) {
      return;
    }
    const renderer = createShaderRenderer(el, source, () => onLoad?.());
    return () => renderer.dispose();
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

  function createShaderRenderer(el: HTMLCanvasElement, fragmentSource: string, onFirstDraw: () => void) {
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
      console.error("Shader wallpapers require WebGL");
      onFirstDraw();
      return { dispose() {} };
    }

    let program: WebGLProgram | null = null;
    let buffer: WebGLBuffer | null = null;
    let sizeLocation: WebGLUniformLocation | null = null;
    let cameraLocation: WebGLUniformLocation | null = null;
    let lost = false;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const build = () => {
      const vs = compileShader(
        gl,
        gl.VERTEX_SHADER,
        `attribute vec2 a_pos;
varying vec2 v_coords;
void main() {
  v_coords = a_pos * 0.5 + 0.5;
  gl_Position = vec4(a_pos, 0.0, 1.0);
}`,
      );
      // the fragment source declares its own precision when it wants highp; add a default otherwise
      const withPrecision = /precision\s+(low|medium|high)p/.test(fragmentSource)
        ? fragmentSource
        : `precision highp float;\n${fragmentSource}`;
      const fs = compileShader(gl, gl.FRAGMENT_SHADER, withPrecision);
      if (!vs || !fs) {
        return false;
      }
      program = gl.createProgram();
      gl.attachShader(program, vs);
      gl.attachShader(program, fs);
      gl.linkProgram(program);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
        console.error("Shader wallpaper failed to link:", gl.getProgramInfoLog(program));
        gl.deleteProgram(program);
        program = null;
        return false;
      }

      buffer = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
      const position = gl.getAttribLocation(program, "a_pos");
      gl.enableVertexAttribArray(position);
      gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);

      sizeLocation = gl.getUniformLocation(program, "size");
      cameraLocation = gl.getUniformLocation(program, "u_camera");
      return true;
    };

    const draw = () => {
      if (lost || disposed || !program) {
        return;
      }
      // clientWidth/Height are the unscaled layout box: the monitor wrapper applies the DPI
      // scale as a CSS transform, and the Enter animation adds another one, so
      // getBoundingClientRect() would bake both into the backing store size.
      const cssWidth = el.clientWidth;
      const cssHeight = el.clientHeight;
      if (cssWidth < 1 || cssHeight < 1) {
        return;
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
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      gl.flush();
    };

    const schedule = () => {
      if (timer) {
        clearTimeout(timer);
      }
      timer = setTimeout(() => {
        timer = null;
        draw();
      }, RESIZE_DEBOUNCE_MS);
    };

    const onLost = (event: Event) => {
      event.preventDefault();
      lost = true;
    };

    const onRestored = () => {
      lost = false;
      program = null;
      buffer = null;
      if (build()) {
        requestAnimationFrame(() => draw());
      }
    };

    el.addEventListener("webglcontextlost", onLost);
    el.addEventListener("webglcontextrestored", onRestored);

    const observer = new ResizeObserver(schedule);
    observer.observe(el);

    // The wallpaper container is `display: none` until the wallpaper reports `onLoad`, so the
    // canvas has no layout box before that: report loaded first (which reveals the container),
    // then render once layout exists. Later size changes go through the ResizeObserver.
    onFirstDraw();
    if (build()) {
      requestAnimationFrame(() => draw());
    }

    return {
      dispose() {
        disposed = true;
        if (timer) {
          clearTimeout(timer);
        }
        observer.disconnect();
        el.removeEventListener("webglcontextlost", onLost);
        el.removeEventListener("webglcontextrestored", onRestored);
        if (program) {
          gl.deleteProgram(program);
        }
        if (buffer) {
          gl.deleteBuffer(buffer);
        }
        gl.getExtension("WEBGL_lose_context")?.loseContext();
      },
    };
  }
</script>

{#if !yielded}
  <canvas
    bind:this={canvas}
    id={definition.id}
    class="wallpaper"
    style={getWallpaperStyles(config)}
  ></canvas>
{/if}

<style>
  .wallpaper {
    position: absolute;
    /* 6% overscan on every side so the drift never uncovers an edge */
    inset: -6%;
    display: block;
    width: 112%;
    height: 112%;
    will-change: transform;
  }
</style>
