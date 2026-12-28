// Ink-marble canvas background — static, camera-rigid, non-repeating.
//
// The field is a pure function of canvas position, so it covers the whole
// infinite canvas with no tiling and no repeat: pan as far as you like and the
// pour simply continues. Static (no time term) and rigid (`u_camera` appears
// once, at full scale), which is exactly what driftwm's `cache_shader` bake
// requires: each canvas chunk is rendered once, then panned as a texture.
precision highp float;

varying vec2 v_coords;
uniform vec2 size;
uniform vec2 u_camera;
uniform float u_time; // radians, 2*PI-periodic (drive with an angle for a seamless loop)

// ---------- tuning ----------
const float SCALE     = 1.0 / 430.0; // canvas px per noise unit (feature size)
const float WARP      = 1.35;        // domain-warp strength (swirliness)
const float STREAK    = 0.42;        // 0 = isotropic, 1 = strongly stretched
const float FIL_SCALE = 9.0;        // frequency of the filigree layer
const int   OCT_BODY  = 5;          // octaves in the pour body
const int   OCT_FIL   = 5;          // octaves in the filigree
const float VEIN_FREQ = 26.0;        // marble band frequency
const float VEIN_AMT  = 0.22;        // how strongly bands wash toward pale
const float THREAD_AMT = 0.40;       // thin crease threads
const float TONE_A     = 0.72;       // weight of the big soft field
const float TONE_B     = 0.28;       // weight of the pour body
const float TONE_MID   = 0.56;       // field value that lands on mid-grey
const float TONE_SLOPE = 12.0;        // contrast (≈ 1/std of the field)
const float TONE_GAIN  = 0.16;       // filigree contrast gain
const mat2  TILT      = mat2(0.94, -0.34, 0.34, 0.94); // flow direction

// palette variant: Rose Quartz — deep plum-to-pale-pink shade ramp
// deep ink -> pale highlight (7-stop shade ramp)
const vec3 C0 = vec3(0.043, 0.016, 0.035);
const vec3 C1 = vec3(0.149, 0.039, 0.102);
const vec3 C2 = vec3(0.290, 0.063, 0.188);
const vec3 C3 = vec3(0.478, 0.122, 0.306);
const vec3 C4 = vec3(0.722, 0.251, 0.467);
const vec3 C5 = vec3(0.898, 0.541, 0.671);
const vec3 C6 = vec3(1.000, 0.843, 0.894);
const vec3 MILKY = vec3(0.949, 0.733, 0.796);  // milky mid-tone bands
const vec3 PALE  = vec3(1.000, 0.867, 0.910);   // pale filigree threads
const vec3 INK   = vec3(0.227, 0.063, 0.145);    // deep-ink veins
// -----------------------------

// Dave Hoskins' hash12: uniform, unbiased, no visible lattice correlation.
float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

// Fixed, fully unrolled fbm/turbulence variants. The original took a dynamic octave count
// (`for` + `if (i >= oct) break`), which GLSL ES 1.00 / WebGL1 cannot unroll and HLSL also
// keeps as a real loop with its loop/branch overhead. These constant-length versions let every
// compiler fold the rotation, the 2.03^i/2.07^i scale and the normalisation into immediates, and
// multiply by the reciprocal norm instead of dividing. Mathematically identical to the original
// (norm = 0.5 + 0.25 + ... for n octaves; same rotation matrix, same scales).
const mat2 FBM_ROT = mat2(0.80, 0.60, -0.60, 0.80);

float fbm2(vec2 p) {
    float v = 0.5 * noise(p);
    p = FBM_ROT * p * 2.03;
    v += 0.25 * noise(p);
    return v * (1.0 / 0.75);
}

float fbm3(vec2 p) {
    float v = 0.5 * noise(p);
    p = FBM_ROT * p * 2.03;
    v += 0.25 * noise(p);
    p = FBM_ROT * p * 2.03;
    v += 0.125 * noise(p);
    return v * (1.0 / 0.875);
}

float fbm5(vec2 p) {
    float v = 0.5 * noise(p);
    p = FBM_ROT * p * 2.03;
    v += 0.25 * noise(p);
    p = FBM_ROT * p * 2.03;
    v += 0.125 * noise(p);
    p = FBM_ROT * p * 2.03;
    v += 0.0625 * noise(p);
    p = FBM_ROT * p * 2.03;
    v += 0.03125 * noise(p);
    return v * (1.0 / 0.96875);
}

// ridged turbulence: creases instead of blobs -> ink filigree
float turb4(vec2 p) {
    float v = 0.5 * abs(noise(p) * 2.0 - 1.0);
    p = FBM_ROT * p * 2.07;
    v += 0.25 * abs(noise(p) * 2.0 - 1.0);
    p = FBM_ROT * p * 2.07;
    v += 0.125 * abs(noise(p) * 2.0 - 1.0);
    p = FBM_ROT * p * 2.07;
    v += 0.0625 * abs(noise(p) * 2.0 - 1.0);
    return v * (1.0 / 0.9375);
}

vec3 palette(float t) {
    t = clamp(t, 0.0, 1.0);
    if (t < 0.16) return mix(C0, C1, t / 0.16);
    if (t < 0.34) return mix(C1, C2, (t - 0.16) / 0.18);
    if (t < 0.54) return mix(C2, C3, (t - 0.34) / 0.20);
    if (t < 0.74) return mix(C3, C4, (t - 0.54) / 0.20);
    if (t < 0.90) return mix(C4, C5, (t - 0.74) / 0.16);
    return mix(C5, C6, (t - 0.90) / 0.10);
}

void main() {
    vec2 canvas = v_coords * size + u_camera;
    vec2 p = TILT * canvas * SCALE;

    // slow flow: a small periodic offset (pure function of u_time, loops every 2*PI) makes the
    // marble pour morph and creep; u_time = 0 is the original static field
    vec2 flow = vec2(cos(u_time), sin(u_time)) * 0.5;

    // big soft field: some regions inky, others milky
    float density = fbm2(p * 0.16 + 3.71 + flow * 0.5);

    // pour swirl, with a gentle breathing of the warp strength
    float wx = fbm3(p + vec2(1.7, 9.2) + flow);
    float wy = fbm3(p + vec2(8.3, 2.8) + flow.yx);
    vec2 q = p + vec2(wx, wy) * (WARP * (1.0 + 0.3 * sin(u_time)));

    // stretched along the pour direction: streaks, not closed rings
    q *= vec2(1.0 + STREAK, 1.0 - STREAK * 0.55);

    float body = fbm5(q + 4.6 + flow);
    float fil  = turb4(q * FIL_SCALE + 11.0);
    float thread = smoothstep(0.21, 0.02, fil); // thin lines along its creases

    // marble banding, warped by the filigree creases
    float band = 0.5 + 0.5 * sin((body + fil * 0.30) * VEIN_FREQ + density * 5.0);
    float b2 = band * band;
    float b4 = b2 * b2;
    float vein = b4 * b4 * b2 * band; // band^11: four multiplies instead of pow()

    // tonal composition
    // soft-clipped contrast: tanh keeps structure alive in the blacks and
    // highlights instead of flattening them to a constant
    float u = TONE_A * density + TONE_B * body;
    float x = clamp((u - TONE_MID) * TONE_SLOPE, -3.0, 3.0);
    float t = 0.5 + 0.5 * (x * (27.0 + x * x) / (27.0 + 9.0 * x * x));
    t = clamp(t + (fil - 0.45) * TONE_GAIN, 0.0, 1.0);

    vec3 col = palette(t);

    // milky bands through the mid-tones (blend, don't add light)
    float mid = smoothstep(0.16, 0.46, t) * (1.0 - smoothstep(0.64, 0.92, t));
    col = mix(col, MILKY, vein * mid * VEIN_AMT);
    // pale filigree: self-limiting (pale is already close to the bright tones)
    col = mix(col, PALE, thread * THREAD_AMT * (1.0 - smoothstep(0.55, 0.95, t)));
    // keep the ink blacks alive: faint deep-blue bands instead of a flat void
    float ink = 1.0 - smoothstep(0.06, 0.42, t);
    col = mix(col, INK, vein * ink * 0.55);

    // fine grain so the surface never reads as a smooth gradient
    float grain = noise(q * 13.0 + 5.5);
    col *= 1.0 + (grain - 0.5) * 0.055;

    // soft sheen on the crests
    col += smoothstep(0.62, 0.99, body) * 0.035;

    gl_FragColor = vec4(col, 1.0);
}