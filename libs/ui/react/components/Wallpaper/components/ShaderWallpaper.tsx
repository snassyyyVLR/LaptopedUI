import { useEffect, useRef } from "preact/hooks";
import { cx } from "libs/ui/react/utils/styling.ts";

import type { DefinedWallProps } from "../types";
import { getWallpaperStyles } from "../utils.ts";
import cs from "../index.module.css";

const VERTEX_SHADER = `attribute vec2 a_pos;
varying vec2 v_coords;
void main() {
  v_coords = a_pos * 0.5 + 0.5;
  gl_Position = vec4(a_pos, 0.0, 1.0);
}`;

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

/** Same static GLSL wallpaper as the desktop layer, used by the settings picker and previews. */
export function ShaderWallpaper({ definition, config, onLoad }: DefinedWallProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const source = definition.shader?.trim() ?? "";

  useEffect(() => {
    const el = canvasRef.current;
    if (!el || !source) {
      return;
    }
    onLoad?.();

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
      return;
    }

    const vs = compileShader(gl, gl.VERTEX_SHADER, VERTEX_SHADER);
    const fragment = /precision\s+(low|medium|high)p/.test(source) ? source : `precision highp float;\n${source}`;
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, fragment);
    if (!vs || !fs) {
      return;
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
      return;
    }

    const buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    const position = gl.getAttribLocation(program, "a_pos");
    gl.enableVertexAttribArray(position);
    gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);
    const sizeLocation = gl.getUniformLocation(program, "size");
    const cameraLocation = gl.getUniformLocation(program, "u_camera");

    let frame = 0;
    let disposed = false;
    const draw = () => {
      frame = 0;
      if (disposed) {
        return;
      }
      const cssWidth = el.clientWidth;
      const cssHeight = el.clientHeight;
      if (cssWidth < 1 || cssHeight < 1) {
        return;
      }
      const scale = Math.min(window.devicePixelRatio || 1, 2);
      const area = cssWidth * cssHeight;
      const maxPixels = 1920 * 1080;
      const usedScale = area * scale * scale > maxPixels ? Math.sqrt(maxPixels / area) : scale;
      const width = Math.max(1, Math.round(cssWidth * usedScale));
      const height = Math.max(1, Math.round(cssHeight * usedScale));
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
      if (!frame) {
        frame = requestAnimationFrame(draw);
      }
    };

    const observer = new ResizeObserver(schedule);
    observer.observe(el);
    schedule();

    return () => {
      disposed = true;
      if (frame) {
        cancelAnimationFrame(frame);
      }
      observer.disconnect();
      gl.deleteProgram(program);
      gl.deleteBuffer(buffer);
      gl.getExtension("WEBGL_lose_context")?.loseContext();
    };
  }, [source]);

  return (
    <canvas
      ref={canvasRef}
      id={definition.id}
      className={cx(cs.wallpaper, "wallpaper")}
      style={getWallpaperStyles(config)}
    />
  );
}
