/**
 * Builds the beck app icon SVGs and renders all macOS Tauri icon assets.
 *
 * Shared family language with kip, hark, gaze, zoet, and quiet:
 *   - macOS body: 824x824 superellipse (n=5) on a 1024 canvas, 100 px safe margin
 *   - one monochrome glyph on obsidian #141416, nothing else on the plate
 *   - golden-ratio (phi) proportions, -8 deg counter-clockwise cant, top-left lighting
 *   - machined warm-silver metal variant for > 32 px, flat #FAF9F6 at 32 px, simplified upright at 16 px
 *
 * Glyph: a horizontal command bar (4:3, mirroring quiet's 3:4 page) cleanly cleaved
 * by a right-pointing prompt chevron (>) at the golden-ratio area split into two
 * interlocking machined slabs (leading trigger wedge + command body).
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
const PLATE_FILL = "#141416";
const PAPER = "#FAF9F6";
const PHI = (1 + Math.sqrt(5)) / 2;

const BAR_W = 516; // horizontal command bar width (4:3 counterpart to quiet's 3:4 page)
const BAR_H = 388; // horizontal command bar height
const SPLIT_FRAC = 1 - 1 / PHI; // golden-ratio area split (0.382 : 0.618)
const NOTCH_DEPTH = 162; // chevron horizontal reach from top/bottom cut to apex
const GAP_LARGE = 48; // crisp obsidian prompt chevron slit for > 32 px metal icon
const GAP_FLAT = 58; // wider slit for 24/32 px flat icon so the chevron stays sharp
const TILT_DEG = -8; // counter-clockwise cant, matching hark, gaze, zoet, and quiet

const FILLET_OUTER = 28; // outer command bar corners
const FILLET_CUT = 20; // convex shoulders along the chevron cut
const FILLET_TIP = 22; // leading chevron tip of the trigger wedge
const FILLET_INNER = 16; // concave V-pocket inside the command body

// 16 px variant: upright, slightly bolder scale and wider chevron slit for pixel-grid clarity
const SMALL_SCALE = 1.06;
const SMALL_GAP = 82;
const SMALL_FILLET_OUTER = 24;
const SMALL_FILLET_CUT = 16;
const SMALL_FILLET_TIP = 18;
const SMALL_FILLET_INNER = 14;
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

/** Rotates polygon vertices clockwise in SVG Y-down coordinates around (cx, cy). */
function rotatePoints(pts, deg, cx = C, cy = C) {
  if (deg === 0) return pts;
  const rad = (deg * Math.PI) / 180;
  const cs = Math.cos(rad);
  const sn = Math.sin(rad);
  return pts.map(([x, y]) => [
    cx + (x - cx) * cs - (y - cy) * sn,
    cy + (x - cx) * sn + (y - cy) * cs,
  ]);
}

/**
 * Rounds every corner (convex or concave) of a clockwise polygon with true
 * circular SVG elliptical arcs using per-vertex radii, clamping safely on short edges.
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
    // In SVG Y-down coordinates for a clockwise polygon, cross < 0 is convex and cross > 0 is concave.
    const cross = u1x * u2y - u1y * u2x;
    const maxTangent = Math.min(d1, d2) * 0.44;
    const tangent = Math.min(radii[i] / tanHalf, maxTangent);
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

function buildCommandBar({ w, h, notchDepth, gap, tilt, rOuter, rCut, rTip, rInner }) {
  const x0 = C - w / 2;
  const x1 = C + w / 2;
  const y0 = C - h / 2;
  const y1 = C + h / 2;

  // Mean X of the V-cut sits at SPLIT_FRAC so slab areas divide cleanly by phi.
  const xMean = x0 + w * SPLIT_FRAC;
  const xEdge = xMean - notchDepth / 2;
  const xTip = xMean + notchDepth / 2;

  // Horizontal half-shift yielding exact perpendicular slit width `gap`.
  const dx = xTip - xEdge;
  const dy = C - y0;
  const shiftX = (gap / 2) / (dy / Math.hypot(dx, dy));

  const triggerPts = rotatePoints(
    [
      [x0, y0],
      [xEdge - shiftX, y0],
      [xTip - shiftX, C],
      [xEdge - shiftX, y1],
      [x0, y1],
    ],
    tilt,
  );

  const bodyPts = rotatePoints(
    [
      [xEdge + shiftX, y0],
      [x1, y0],
      [x1, y1],
      [xEdge + shiftX, y1],
      [xTip + shiftX, C],
    ],
    tilt,
  );

  return {
    trigger: filletedPolygon(triggerPts, [rOuter, rCut, rTip, rCut, rOuter]),
    body: filletedPolygon(bodyPts, [rCut, rOuter, rOuter, rCut, rInner]),
  };
}

const SQ = squircle(720, 2);
const wrapSvg = (body) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <!-- Generated by assets/icon/generate.mjs; edit the script, not this file. -->
  <path d="${SQ}" fill="${PLATE_FILL}"/>
${body}
</svg>
`;

const large = buildCommandBar({
  w: BAR_W,
  h: BAR_H,
  notchDepth: NOTCH_DEPTH,
  gap: GAP_LARGE,
  tilt: TILT_DEG,
  rOuter: FILLET_OUTER,
  rCut: FILLET_CUT,
  rTip: FILLET_TIP,
  rInner: FILLET_INNER,
});

const flat = buildCommandBar({
  w: BAR_W,
  h: BAR_H,
  notchDepth: NOTCH_DEPTH,
  gap: GAP_FLAT,
  tilt: TILT_DEG,
  rOuter: FILLET_OUTER,
  rCut: FILLET_CUT,
  rTip: FILLET_TIP,
  rInner: FILLET_INNER,
});

const small = buildCommandBar({
  w: Math.round(BAR_W * SMALL_SCALE),
  h: Math.round(BAR_H * SMALL_SCALE),
  notchDepth: Math.round(NOTCH_DEPTH * SMALL_SCALE),
  gap: SMALL_GAP,
  tilt: 0,
  rOuter: SMALL_FILLET_OUTER,
  rCut: SMALL_FILLET_CUT,
  rTip: SMALL_FILLET_TIP,
  rInner: SMALL_FILLET_INNER,
});

const metalSvg = wrapSvg(`  <defs>
    <linearGradient id="slab-0" x1="0.15" y1="0" x2="0.85" y2="1"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#B0ABA1"/></linearGradient>
    <linearGradient id="slab-1" x1="0.15" y1="0" x2="0.85" y2="1"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#EFECE5"/></linearGradient>
    <filter id="lift" x="-25%" y="-25%" width="150%" height="160%">
      <feDropShadow dx="0" dy="18" stdDeviation="22" flood-color="#000" flood-opacity="0.65"/>
    </filter>
  </defs>
  <g filter="url(#lift)">
    <path d="${large.trigger}" fill="url(#slab-1)"/>
    <path d="${large.body}" fill="url(#slab-0)"/>
  </g>`);

const flatSvg = wrapSvg(`  <path d="${flat.trigger}" fill="${PAPER}"/>
  <path d="${flat.body}" fill="${PAPER}"/>`);

const smallSvg = wrapSvg(`  <path d="${small.trigger}" fill="${PAPER}"/>
  <path d="${small.body}" fill="${PAPER}"/>`);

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
