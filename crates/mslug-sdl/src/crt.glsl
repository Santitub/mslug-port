// Filters of `mslug_core::post` on the GPU (GLSL 1.20): the same computation as
// `post.rs`, per screen pixel. It is the twin of Android's `GameView.CRT_AGSL`;
// a change in one also goes in the other two.
#version 120
uniform sampler2D image; // the game's picture, not smoothed
uniform sampler2D glow;  // brightness map (post::glow_argb), not smoothed
uniform vec2 origin;     // bottom left corner of the picture (GL pixels)
uniform vec2 dsize;      // size of the picture in the window
uniform vec2 src;        // size of the game
uniform vec2 gsize;      // size of the brightness map
uniform float cell;      // window pixels per mask pixel
uniform vec4 p0;         // lines, min. beam, max. beam, sharpness
uniform vec4 p1;         // mask, strength, curvature, vignette
uniform vec4 p2;         // glow, gain, mean of the mask
uniform vec4 p3;         // bezel: on, brightness, reflection, glass
uniform vec2 cab;        // bezel thickness and corner radius (fraction of the height)

vec3 px(float x, float y) {
  return texture2D(image, (clamp(vec2(x, y), vec2(0.0), src - 1.0) + 0.5) / src).rgb;
}

vec3 beam(vec3 a, float d) {
  vec3 c = pow(a, vec3(2.4));
  vec3 w = p0.y + (p0.z - p0.y) * sqrt(c);
  vec3 r = d / w;
  vec3 g = exp(-0.5 * r * r);
  float nearLine = d < 0.5 ? 1.0 : 0.0;
  return c * (nearLine * (1.0 - p0.x) + g * p0.x + p2.x * (1.0 - d));
}

float vig(float t) {
  return p1.w > 0.0 ? pow(max(4.0 * t * (1.0 - t), 0.0), p1.w * 0.6) : 1.0;
}

// Barrel distortion; outside [-1, 1] there is no picture.
vec2 warp(vec2 n) {
  if (p1.z <= 0.0) return n;
  float k = p1.z * 4.0;
  float s = 1.0 / (1.0 + k * 0.25);
  return vec2(n.x * (1.0 + n.y * n.y * k * 0.5 + n.x * n.x * k * 0.25),
              n.y * (1.0 + n.x * n.x * k * 0.5 + n.y * n.y * k * 0.25)) * s;
}

// Tube at the game's point `n` (-1..1), linear. `p`: pixel of the picture.
vec3 crt(vec2 n, vec2 p) {
  vec2 q = p / dsize;
  float fu = (n.x + 1.0) * 0.5 * src.x - 0.5;
  float x0 = floor(fu);
  float t = clamp((fu - x0 - 0.5) * p0.w + 0.5, 0.0, 1.0);
  float fv = (n.y + 1.0) * 0.5 * src.y - 0.5;
  float y0 = floor(fv);
  float d = fv - y0;
  vec3 a = mix(px(x0, y0), px(x0 + 1.0, y0), t);
  vec3 b = mix(px(x0, y0 + 1.0), px(x0 + 1.0, y0 + 1.0), t);
  vec3 v = beam(a, d) + beam(b, 1.0 - d);
  vec3 m = vec3(1.0);
  if (p1.x > 0.0) {
    vec2 mp = floor(p / cell);
    float ix = mod(mp.x, 6.0);
    float row = mod(mp.y, 2.0);
    float ch = p1.x > 2.5 ? mod(ix + row * 2.0, 3.0) : mod(ix, 3.0);
    float lo = 1.0 - p1.y;
    m = vec3(ch < 0.5 ? 1.0 : lo, (ch > 0.5 && ch < 1.5) ? 1.0 : lo, ch > 1.5 ? 1.0 : lo);
    if (p1.x > 1.5 && p1.x < 2.5 && row > 0.5 && ix < 2.5) m *= 1.0 - p1.y * 0.5;
  }
  return v * m / p2.z * p2.y * vig(q.x) * vig(q.y);
}

vec3 glowPx(vec2 c) {
  return pow(texture2D(glow, (clamp(c, vec2(0.0), gsize - 1.0) + 0.5) / gsize).rgb, vec3(2.2));
}

// Diffuse brightness at point `uv` (0..1) of the picture, bilinear in linear
// space.
vec3 glowAt(vec2 uv) {
  vec2 f = uv * src / 4.0 - 0.5; // 4 = post::GLOW_DIV
  vec2 i = floor(f);
  vec2 t = f - i;
  return mix(mix(glowPx(i), glowPx(i + vec2(1.0, 0.0)), t.x),
             mix(glowPx(i + vec2(0.0, 1.0)), glowPx(i + vec2(1.0, 1.0)), t.x), t.y);
}

vec3 linPx(float x, float y) {
  return pow(px(x, y), vec3(2.4));
}

// The game's picture at point `uv` (0..1), bilinear in linear space.
vec3 linAt(vec2 uv) {
  vec2 f = uv * src - 0.5;
  vec2 i = floor(f);
  vec2 t = f - i;
  return mix(mix(linPx(i.x, i.y), linPx(i.x + 1.0, i.y), t.x),
             mix(linPx(i.x, i.y + 1.0), linPx(i.x + 1.0, i.y + 1.0), t.x), t.y);
}

float hash(vec2 c) {
  return fract(sin(dot(c, vec2(12.9898, 78.233))) * 43758.5453);
}

// Tube with a frame: `cab_cell` of post.rs (its CAB_* constants are written out
// here).
vec3 cabinet(vec2 p) {
  float unit = dsize.y;
  float bz = cab.x * unit;
  float rc = cab.y * unit;
  vec2 h = dsize * 0.5;
  vec2 d = p - h;
  vec2 b = max(h - bz, vec2(1.0));
  vec2 n = warp(d / b);
  vec2 wp = n * b;
  vec2 e = abs(wp) - b + rc;
  float outside = length(max(e, vec2(0.0)));
  float sd = outside + min(max(e.x, e.y), 0.0) - rc;
  if (sd < 0.0) {
    n = clamp(n, -1.0, 1.0);
    float g = max(1.0 - length(d / b + vec2(0.55, 0.65)) / 0.8, 0.0);
    float edge = smoothstep(0.0, 0.006 * unit, -sd);
    vec3 c = crt(n, p) * edge + p3.w * 0.03 * g * g;
    float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
    vec3 v = max(mix(vec3(l), c, 0.88), 0.0);
    if (p3.y > 0.0) v += p3.y * glowAt((n + 1.0) * 0.5);
    return v;
  }
  vec2 sg = vec2(wp.x < 0.0 ? -1.0 : 1.0, wp.y < 0.0 ? -1.0 : 1.0);
  vec2 nn = (e.x > 0.0 && e.y > 0.0) ? e / outside * sg : (e.x > e.y ? vec2(sg.x, 0.0) : vec2(0.0, sg.y));
  float t = min(sd / bz, 1.0);
  float light = nn.y < -0.5 ? 0.55 : (nn.y > 0.5 ? 1.45 : 0.95);
  float level;
  if (t < 0.10) level = 0.003;
  else if (t < 0.78) level = 0.030 * light * (0.35 + 0.65 * (t - 0.10) / 0.68);
  else level = 0.030 * (1.0 + 1.2 * max(1.0 - (t - 0.78) / 0.05, 0.0));
  level *= 1.0 + 0.10 * (hash(floor(p / cell)) - 0.5);
  vec3 v = vec3(level, level, level * 1.08);
  // The inner walls reflect the picture like a mirror.
  if (p3.z > 0.0 && t < 0.78) {
    float k = max((t - 0.10) / 0.68, 0.0);
    float side = nn.y < -0.5 ? 0.6 : (nn.y > 0.5 ? 1.0 : 0.85);
    float w = p3.z * side * (1.0 - 0.5 * k);
    vec2 m = wp - 2.0 * nn * sd * 1.6;
    vec2 uv = clamp((m / b + 1.0) * 0.5, 0.0, 1.0);
    v += w * mix(linAt(uv), glowAt(uv), min(0.8 + 0.2 * k * 1.5, 1.0));
  }
  return v;
}

void main() {
  // In GL row 0 is the bottom one.
  vec2 p = gl_FragCoord.xy - origin;
  p.y = dsize.y - p.y;
  vec3 v = vec3(0.0);
  if (p3.x > 0.5) {
    v = cabinet(p);
  } else {
    vec2 n = warp(p / dsize * 2.0 - 1.0);
    if (abs(n.x) <= 1.0 && abs(n.y) <= 1.0) v = crt(n, p);
  }
  gl_FragColor = vec4(pow(clamp(v, 0.0, 1.0), vec3(1.0 / 2.2)), 1.0);
}
