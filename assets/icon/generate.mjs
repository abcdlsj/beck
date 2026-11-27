/**
 * Builds the beck app icon SVGs and renders all macOS Tauri icon assets.
 *
 * Shared family language with kip, hark, gaze, zoet, and quiet:
 *   - macOS body: 824x824 superellipse (n=5) on a 1024 canvas, 100 px safe margin
 *   - one monochrome luminous glyph, nothing else on the plate
 *   - top-left studio lighting, soft lift shadow, and optical 3-tier sizing (>32, 32, 16 px)
 *
 * Distinct beck identity:
 *   - Plate: brighter anodized Horizon Slate (#566E8C -> #3E526A -> #2D3D52) with whisper rim highlight
 *   - Glyph: a single ultra-slender calligraphic beckoning arc (一撇 ⌄ 上挑) flowing
 *     effortlessly into a suspended fingertip dot — embodying "at one's beck and call".
 *
 * Usage:
 *   node assets/icon/generate.mjs             # generate SVGs + render src-tauri/icons assets
 *   node assets/icon/generate.mjs --svg-only  # regenerate source SVGs only
 */
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// ---- Tunables -------------------------------------------------------------
const C = 512; // canvas center
const PLATE_A = 412; // superellipse half-size => 100 px safe margin
const PLATE_N = 5;

// Brighter anodized Horizon Slate plate (lifted from family obsidian #141416)
const PLATE_TOP = "#566E8C";
const PLATE_MID = "#3E526A";
const PLATE_BOT = "#2D3D52";
const GLYPH_FLAT = "#FAF9F6";

// Optical centering offset for the beckoning arc + fingertip dot
const OPTICAL_X = 8;
const OPTICAL_Y = 34;

// Sculpted calligraphic stroke widths at 1024 canvas (poised entry -> fuller nadir -> clean lifted tip)
const STROKE_BASE = 46;
const STROKE_SWELL = 24;
const STROKE_TIP_BIAS = 6;
const DOT_RADIUS = 42;
const DOT_PUSH = 14; // breathing room along the upward flick tangent for the thicker stroke

// Small-size optical tuning so the arc and fingertip dot stay crisp on 32 px and 16 px grids
const FLAT_SCALE_W = 1.14;
const FLAT_DOT_PUSH = 20;
const SMALL_SCALE_W = 1.26;
const SMALL_DOT_PUSH = 28; // extra tangent air gap at 16 px so the dot never kisses the flick tip
// ---------------------------------------------------------------------------

const iconDir = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(iconDir, "..", "..");
const tauriIconsDir = join(repoRoot, "src-tauri", "icons");
const svgOnly = process.argv.includes("--svg-only");

const fmt = (n) => n.toFixed(2);

/** macOS body: 824x824 superellipse (n=5) centered on the canvas, 100 px safe margin. */
function squircle(steps = 720, digits = 2) {
  const pts = [];
  for (let i = 0; i < steps; i++) {
    const t = (i / steps) * 2 * Math.PI;
    const ct = Math.cos(t);
    const st = Math.sin(t);
    const x = C + PLATE_A * Math.sign(ct) * Math.abs(ct) ** (2 / PLATE_N);
    const y = C + PLATE_A * Math.sign(st) * Math.abs(st) ** (2 / PLATE_N);
    pts.push(`${x.toFixed(digits)} ${y.toFixed(digits)}`);
  }
  return `M${pts.join("L")}Z`;
}

function cubicPt(p0, p1, p2, p3, t) {
  const u = 1 - t;
  return [
    u ** 3 * p0[0] + 3 * u ** 2 * t * p1[0] + 3 * u * t ** 2 * p2[0] + t ** 3 * p3[0],
    u ** 3 * p0[1] + 3 * u ** 2 * t * p1[1] + 3 * u * t ** 2 * p2[1] + t ** 3 * p3[1],
  ];
}

function cubicDeriv(p0, p1, p2, p3, t) {
  const u = 1 - t;
  return [
    3 * u ** 2 * (p1[0] - p0[0]) + 6 * u * t * (p2[0] - p1[0]) + 3 * t ** 2 * (p3[0] - p2[0]),
    3 * u ** 2 * (p1[1] - p0[1]) + 6 * u * t * (p2[1] - p1[1]) + 3 * t ** 2 * (p3[1] - p2[1]),
  ];
}

/**
 * Expands a multi-segment cubic Bezier centerline into a smooth closed polygon
 * with subtle calligraphic taper and explicit outward semicircular end caps.
 */
function taperedStrokePath(segments, widthFn, stepsPerSeg = 72) {
  const samples = [];
  const totalSegs = segments.length;
  for (let s = 0; s < totalSegs; s++) {
    const [p0, p1, p2, p3] = segments[s];
    const startI = s === 0 ? 0 : 1;
    for (let i = startI; i <= stepsPerSeg; i++) {
      const localT = i / stepsPerSeg;
      const globalT = (s + localT) / totalSegs;
      const p = cubicPt(p0, p1, p2, p3, localT);
      const d = cubicDeriv(p0, p1, p2, p3, localT);
      const len = Math.hypot(d[0], d[1]) || 1;
      const nx = -d[1] / len;
      const ny = d[0] / len;
      const r = widthFn(globalT) / 2;
      samples.push({ p, n: [nx, ny], r });
    }
  }

  const left = samples.map(({ p, n, r }) => [p[0] + n[0] * r, p[1] + n[1] * r]);
  const right = samples.map(({ p, n, r }) => [p[0] - n[0] * r, p[1] - n[1] * r]);

  const capArc = (center, startAngle, endAngle, r, steps = 18) => {
    const pts = [];
    for (let i = 1; i < steps; i++) {
      const a = startAngle + ((endAngle - startAngle) * i) / steps;
      pts.push([center[0] + Math.cos(a) * r, center[1] + Math.sin(a) * r]);
    }
    return pts;
  };

  const last = samples[samples.length - 1];
  const endLeftA = Math.atan2(last.n[1], last.n[0]);
  const endCap = capArc(last.p, endLeftA, endLeftA - Math.PI, last.r, 18);

  const first = samples[0];
  const startRightA = Math.atan2(-first.n[1], -first.n[0]);
  const startCap = capArc(first.p, startRightA, startRightA - Math.PI, first.r, 18);

  const ring = [...left, ...endCap, ...right.slice().reverse(), ...startCap];
  return `M${ring.map(([x, y]) => `${fmt(x)} ${fmt(y)}`).join("L")}Z`;
}

function buildBeckon({ scaleW = 1, dotPush = DOT_PUSH } = {}) {
  const shift = ([x, y]) => [x + OPTICAL_X, y + OPTICAL_Y];
  const segs = [
    [shift([254, 468]), shift([312, 530]), shift([366, 622]), shift([436, 632])],
    [shift([436, 632]), shift([514, 644]), shift([596, 522]), shift([664, 398])],
  ];
  const arc = taperedStrokePath(
    segs,
    (t) => (STROKE_BASE + STROKE_SWELL * Math.sin(Math.PI * t) + STROKE_TIP_BIAS * t) * scaleW,
  );

  // Align fingertip dot along the upward flick tangent
  const tip = shift([664, 398]);
  const baseDot = shift([718, 304]);
  const vx = baseDot[0] - tip[0];
  const vy = baseDot[1] - tip[1];
  const vLen = Math.hypot(vx, vy) || 1;
  const dot = [
    baseDot[0] + (vx / vLen) * dotPush,
    baseDot[1] + (vy / vLen) * dotPush,
    DOT_RADIUS * Math.sqrt(scaleW),
  ];

  return { arc, dot };
}

const SQ = squircle(720, 2);
const large = buildBeckon({ scaleW: 1, dotPush: DOT_PUSH });
const flat = buildBeckon({ scaleW: FLAT_SCALE_W, dotPush: FLAT_DOT_PUSH });
const small = buildBeckon({ scaleW: SMALL_SCALE_W, dotPush: SMALL_DOT_PUSH });

const metalSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <!-- Generated by assets/icon/generate.mjs; edit the script, not this file. -->
  <defs>
    <radialGradient id="plate" cx="0.30" cy="0.16" r="0.95">
      <stop offset="0%" stop-color="${PLATE_TOP}"/>
      <stop offset="52%" stop-color="${PLATE_MID}"/>
      <stop offset="100%" stop-color="${PLATE_BOT}"/>
    </radialGradient>
    <linearGradient id="arc-grad" x1="0.15" y1="0" x2="0.85" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="1" stop-color="#E8EDF4"/>
    </linearGradient>
    <linearGradient id="dot-grad" x1="0.15" y1="0" x2="0.85" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="1" stop-color="#FAFBFD"/>
    </linearGradient>
    <filter id="lift" x="-25%" y="-25%" width="150%" height="160%">
      <feDropShadow dx="0" dy="14" stdDeviation="18" flood-color="#000" flood-opacity="0.36"/>
    </filter>
    <clipPath id="plate-clip"><path d="${SQ}"/></clipPath>
  </defs>
  <path d="${SQ}" fill="url(#plate)"/>
  <path d="${SQ}" fill="none" stroke="#FFFFFF" stroke-opacity="0.18" stroke-width="3" clip-path="url(#plate-clip)"/>
  <g filter="url(#lift)">
    <path d="${large.arc}" fill="url(#arc-grad)"/>
    <circle cx="${fmt(large.dot[0])}" cy="${fmt(large.dot[1])}" r="${fmt(large.dot[2])}" fill="url(#dot-grad)"/>
  </g>
</svg>
`;

const flatSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <!-- Generated by assets/icon/generate.mjs; edit the script, not this file. -->
  <path d="${SQ}" fill="${PLATE_MID}"/>
  <path d="${flat.arc}" fill="${GLYPH_FLAT}"/>
  <circle cx="${fmt(flat.dot[0])}" cy="${fmt(flat.dot[1])}" r="${fmt(flat.dot[2])}" fill="${GLYPH_FLAT}"/>
</svg>
`;

const smallSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <!-- Generated by assets/icon/generate.mjs; edit the script, not this file. -->
  <path d="${SQ}" fill="${PLATE_MID}"/>
  <path d="${small.arc}" fill="${GLYPH_FLAT}"/>
  <circle cx="${fmt(small.dot[0])}" cy="${fmt(small.dot[1])}" r="${fmt(small.dot[2])}" fill="${GLYPH_FLAT}"/>
</svg>
`;

mkdirSync(iconDir, { recursive: true });

const metalSvgPath = join(iconDir, "appicon.svg");
const flatSvgPath = join(iconDir, "appicon-flat.svg");
const smallSvgPath = join(iconDir, "appicon-small.svg");

writeFileSync(metalSvgPath, metalSvg);
writeFileSync(flatSvgPath, flatSvg);
writeFileSync(smallSvgPath, smallSvg);

console.log(
  "Generated SVGs: assets/icon/appicon.svg, assets/icon/appicon-flat.svg, assets/icon/appicon-small.svg",
);

if (svgOnly) {
  process.exit(0);
}

// ---- Tauri macOS icon rasterization ---------------------------------------
function svgForSize(size) {
  if (size <= 16) return smallSvgPath;
  if (size <= 32) return flatSvgPath;
  return metalSvgPath;
}

function renderPng(size) {
  const res = spawnSync("rsvg-convert", ["-w", String(size), "-h", String(size), svgForSize(size)], {
    maxBuffer: 32 * 1024 * 1024,
  });
  if (res.error) {
    throw new Error(
      `Failed to run rsvg-convert (${res.error.message}). Install librsvg (e.g. \`brew install librsvg\`).`,
    );
  }
  if (res.status !== 0) {
    throw new Error(`rsvg-convert failed for ${size}px: ${res.stderr.toString("utf8")}`);
  }
  return res.stdout;
}

mkdirSync(tauriIconsDir, { recursive: true });

const pngOutputs = [
  ["32x32.png", 32],
  ["128x128.png", 128],
  ["128x128@2x.png", 256],
  ["icon.png", 1024],
];

for (const [filename, size] of pngOutputs) {
  writeFileSync(join(tauriIconsDir, filename), renderPng(size));
}

// macOS ICNS via iconutil (optical variants: 16 small, 32 flat, 64-1024 metal)
const tmpRoot = mkdtempSync(join(tmpdir(), "beck-icon-"));
const iconsetDir = join(tmpRoot, "icon.iconset");
mkdirSync(iconsetDir, { recursive: true });
try {
  const icnsSlots = [
    ["icon_16x16.png", 16],
    ["icon_16x16@2x.png", 32],
    ["icon_32x32.png", 32],
    ["icon_32x32@2x.png", 64],
    ["icon_128x128.png", 128],
    ["icon_128x128@2x.png", 256],
    ["icon_256x256.png", 256],
    ["icon_256x256@2x.png", 512],
    ["icon_512x512.png", 512],
    ["icon_512x512@2x.png", 1024],
  ];
  for (const [name, size] of icnsSlots) {
    writeFileSync(join(iconsetDir, name), renderPng(size));
  }
  const icnsOut = join(tauriIconsDir, "icon.icns");
  const iconutil = spawnSync("iconutil", ["-c", "icns", iconsetDir, "-o", icnsOut]);
  if (iconutil.error || iconutil.status !== 0) {
    throw new Error(
      `Failed to generate icon.icns via iconutil (${iconutil.error?.message ?? iconutil.stderr.toString("utf8")}).`,
    );
  }
} finally {
  rmSync(tmpRoot, { recursive: true, force: true });
}

console.log("Rendered Tauri macOS icons into src-tauri/icons/");
