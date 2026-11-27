/**
 * Builds the Beck app icon SVGs and renders all macOS Tauri icon assets.
 *
 * Fuses the precision-machined slab geometry of kip/hark/gaze/zoet/quiet with
 * Beck's beckoning flick + fingertip dot motif on a radiant Raycast-inspired coral plate:
 *   - macOS body: 824x824 superellipse (n=5) on a 1024 canvas, 100 px safe margin
 *   - Plate: radiant Brighter Raycast Coral radial gradient (#FF786E -> #FA4A52 -> #D62439)
 *     with crisp inner top-light rim highlight
 *   - Glyph: two interlocking precision-milled blades cleaved by a crisp diagonal crease
 *     forming a poised beckon flick (一撇 ⌄ 上挑), crowned by a luminous fingertip dot
 *     aligned on the rising blade's axis
 *   - Optical 3-tier sizing: machined warm-pearl metal (>32 px), crisp flat white (32 px),
 *     and widened-slit flat white (16 px)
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

// Radiant Raycast-style bright coral-crimson plate
const PLATE_TOP = "#FF786E";
const PLATE_MID = "#FA4A52";
const PLATE_BOT = "#D62439";
const PLATE_FLAT = "#F44650";
const SHADOW_COLOR = "#6B0B19";

// Optical geometry for the cleaved machined beckon (一撇 ⌄ 上挑 + 指尖圆点)
const LARGE_SPEC = {
  apex: [460, 756],
  thick: 108,
  gap: 42,
  lLen: 334,
  rLen: 406,
  dotOffset: 112,
  dotR: 54,
  rOuter: 24,
  rCut: 20,
  rElbow: 28,
};

const FLAT_SPEC = {
  apex: [460, 756],
  thick: 112,
  gap: 54,
  lLen: 336,
  rLen: 404,
  dotOffset: 118,
  dotR: 58,
  rOuter: 24,
  rCut: 20,
  rElbow: 28,
};

const SMALL_SPEC = {
  apex: [460, 760],
  thick: 118,
  gap: 70,
  lLen: 344,
  rLen: 396,
  dotOffset: 132,
  dotR: 64,
  rOuter: 20,
  rCut: 16,
  rElbow: 24,
};
// ---------------------------------------------------------------------------

const iconDir = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(iconDir, "..", "..");
const tauriIconsDir = join(repoRoot, "src-tauri", "icons");
const svgOnly = process.argv.includes("--svg-only");

const fmt = (n) => n.toFixed(2);
const pt = ([x, y]) => `${fmt(x)} ${fmt(y)}`;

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

function intersect(p, dp, q, dq) {
  const det = dp[0] * dq[1] - dp[1] * dq[0];
  const t = ((q[0] - p[0]) * dq[1] - (q[1] - p[1]) * dq[0]) / det;
  return [p[0] + t * dp[0], p[1] + t * dp[1]];
}

/**
 * Rounds every corner of a clockwise polygon with true circular SVG elliptical arcs,
 * supporting per-vertex radii and safe clamping on short edges.
 */
function filletedPolygon(pts, radii) {
  const n = pts.length;
  const dist = (a, b) => Math.hypot(b[0] - a[0], b[1] - a[1]);
  const unit = (from, to) => {
    const d = dist(from, to);
    return [(to[0] - from[0]) / d, (to[1] - from[1]) / d, d];
  };

  const corners = [];
  for (let i = 0; i < n; i++) {
    const prev = pts[(i + n - 1) % n];
    const curr = pts[i];
    const next = pts[(i + 1) % n];
    const [u1x, u1y, d1] = unit(curr, prev);
    const [u2x, u2y, d2] = unit(curr, next);
    const cosTheta = Math.max(-1, Math.min(1, u1x * u2x + u1y * u2y));
    const halfTheta = Math.acos(cosTheta) / 2;
    const tanHalf = Math.tan(halfTheta);
    const cross = u1x * u2y - u1y * u2x;
    const targetR = Array.isArray(radii) ? radii[i] : radii;
    const maxTangent = Math.min(d1, d2) * 0.44;
    const tangent = Math.min(targetR / tanHalf, maxTangent);
    const actualR = tangent * tanHalf;
    const sweep = cross < 0 ? 1 : 0;
    corners.push({
      p1: [curr[0] + u1x * tangent, curr[1] + u1y * tangent],
      p2: [curr[0] + u2x * tangent, curr[1] + u2y * tangent],
      r: actualR,
      sweep,
    });
  }

  let d = `M${pt(corners[0].p1)}`;
  for (let i = 0; i < n; i++) {
    const c = corners[i];
    const next = corners[(i + 1) % n];
    d += `A${fmt(c.r)} ${fmt(c.r)} 0 0 ${c.sweep} ${pt(c.p2)}L${pt(next.p1)}`;
  }
  return `${d}Z`;
}

function buildCleavedBeckon({ apex, thick, gap, lLen, rLen, dotOffset, dotR, rOuter, rCut, rElbow }) {
  // Left descending heel blade (45 deg up-left from apex)
  const lux = -Math.SQRT1_2;
  const luy = -Math.SQRT1_2;
  const lnx = -luy;
  const lny = lux;

  // Right soaring flick blade (~55.5 deg up-right from apex)
  const rux = 0.566;
  const ruy = -0.824;
  const rnx = ruy;
  const rny = -rux;

  // Soaring leading blade (includes bottom elbow apex)
  const rTipOut = [apex[0] + rux * rLen, apex[1] + ruy * rLen];
  const rTipIn = [rTipOut[0] + rnx * thick, rTipOut[1] + rny * thick];
  const rInnerCorner = intersect(rTipIn, [-rux, -ruy], apex, [lux, luy]);
  const rightPoly = [rTipIn, rTipOut, apex, rInnerCorner];

  // Trailing descending heel blade separated by crisp parallel slit `gap`
  const cutOrigin = [rTipIn[0] + rnx * gap, rTipIn[1] + rny * gap];
  const lTipOut = [apex[0] + lux * lLen, apex[1] + luy * lLen];
  const lTipIn = [lTipOut[0] + lnx * thick, lTipOut[1] + lny * thick];
  const lCutOut = intersect(cutOrigin, [rux, ruy], apex, [lux, luy]);
  const lCutIn = intersect(cutOrigin, [rux, ruy], lTipIn, [lux, luy]);
  const leftPoly = [lTipOut, lTipIn, lCutIn, lCutOut];

  // Fingertip dot aligned cleanly along the centerline of the soaring flick blade
  const rMidTip = [(rTipOut[0] + rTipIn[0]) / 2, (rTipOut[1] + rTipIn[1]) / 2];
  const dot = [rMidTip[0] + rux * dotOffset, rMidTip[1] + ruy * dotOffset, dotR];

  return {
    left: filletedPolygon(leftPoly, [rOuter, rOuter, rCut, rCut]),
    right: filletedPolygon(rightPoly, [rOuter, rOuter, rElbow, rCut]),
    dot,
  };
}

const SQ = squircle(720, 2);
const large = buildCleavedBeckon(LARGE_SPEC);
const flat = buildCleavedBeckon(FLAT_SPEC);
const small = buildCleavedBeckon(SMALL_SPEC);

const metalSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <!-- Generated by assets/icon/generate.mjs; edit the script, not this file. -->
  <defs>
    <radialGradient id="plate" cx="0.28" cy="0.14" r="0.96">
      <stop offset="0%" stop-color="${PLATE_TOP}"/>
      <stop offset="48%" stop-color="${PLATE_MID}"/>
      <stop offset="100%" stop-color="${PLATE_BOT}"/>
    </radialGradient>
    <linearGradient id="slab-0" x1="0.15" y1="0" x2="0.85" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="1" stop-color="#EDD8D9"/>
    </linearGradient>
    <linearGradient id="slab-1" x1="0.15" y1="0" x2="0.85" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="1" stop-color="#FFF8F8"/>
    </linearGradient>
    <filter id="lift" x="-25%" y="-25%" width="150%" height="160%">
      <feDropShadow dx="0" dy="18" stdDeviation="22" flood-color="${SHADOW_COLOR}" flood-opacity="0.42"/>
    </filter>
    <clipPath id="plate-clip"><path d="${SQ}"/></clipPath>
  </defs>
  <path d="${SQ}" fill="url(#plate)"/>
  <path d="${SQ}" fill="none" stroke="#FFFFFF" stroke-opacity="0.30" stroke-width="3.5" clip-path="url(#plate-clip)"/>
  <g filter="url(#lift)">
    <path d="${large.left}" fill="url(#slab-0)"/>
    <path d="${large.right}" fill="url(#slab-1)"/>
    <circle cx="${fmt(large.dot[0])}" cy="${fmt(large.dot[1])}" r="${fmt(large.dot[2])}" fill="url(#slab-1)"/>
  </g>
</svg>
`;

const flatSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <!-- Generated by assets/icon/generate.mjs; edit the script, not this file. -->
  <path d="${SQ}" fill="${PLATE_FLAT}"/>
  <path d="${flat.left}" fill="#FFFFFF"/>
  <path d="${flat.right}" fill="#FFFFFF"/>
  <circle cx="${fmt(flat.dot[0])}" cy="${fmt(flat.dot[1])}" r="${fmt(flat.dot[2])}" fill="#FFFFFF"/>
</svg>
`;

const smallSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <!-- Generated by assets/icon/generate.mjs; edit the script, not this file. -->
  <path d="${SQ}" fill="${PLATE_FLAT}"/>
  <path d="${small.left}" fill="#FFFFFF"/>
  <path d="${small.right}" fill="#FFFFFF"/>
  <circle cx="${fmt(small.dot[0])}" cy="${fmt(small.dot[1])}" r="${fmt(small.dot[2])}" fill="#FFFFFF"/>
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
