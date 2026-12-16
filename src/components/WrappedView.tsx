import { For, Show, createMemo } from 'solid-js';
import type { RankedStat, UsageStatsReport } from '../types/ipc';
import { assetUrl } from '../lib/tauri';
import { locale } from '../lib/i18n';
import {
  deriveArchetype,
  formatFirstUsedDate,
  formatHour12,
  formatNumber,
  getMonthName,
  getWeekdayKeycaps,
  getWeekdayName,
} from '../lib/wrapped';

interface WrappedViewProps {
  report: UsageStatsReport;
}

function appIconUrl(app?: RankedStat): string | null {
  if (!app) return null;
  if (app.icon_data_uri) return app.icon_data_uri;
  if (app.icon_path) return assetUrl(app.icon_path);
  return null;
}

function BeckEmblemSvg(props: { class?: string }) {
  return (
    <svg class={props.class} viewBox="0 0 64 64" fill="none" aria-hidden="true">
      <rect
        x="11"
        y="27"
        width="12.5"
        height="22"
        rx="4.5"
        transform="rotate(-42 17.25 38)"
        fill="currentColor"
      />
      <rect
        x="28"
        y="15"
        width="12.5"
        height="42"
        rx="4.5"
        transform="rotate(35 34.25 36)"
        fill="currentColor"
      />
      <circle cx="51" cy="14" r="6.8" fill="currentColor" />
    </svg>
  );
}

/** Sculpted 3D obsidian folder with warm crimson light leak + rising stardust particles. */
function ObsidianFolderArt() {
  const embers: Array<[number, number, number, number]> = [
    [98, 12, 1.0, 0.35], [116, 18, 1.3, 0.65], [134, 10, 0.9, 0.4], [152, 20, 1.1, 0.55],
    [88, 28, 1.2, 0.5], [108, 32, 1.5, 0.85], [126, 26, 1.0, 0.6], [146, 34, 1.4, 0.78],
    [164, 28, 0.9, 0.35], [96, 46, 1.4, 0.72], [118, 44, 1.1, 0.9], [136, 48, 1.6, 0.95],
    [154, 46, 1.2, 0.65], [170, 44, 1.0, 0.42], [104, 58, 1.2, 0.8], [124, 56, 1.5, 0.92],
    [144, 60, 1.1, 0.85], [160, 58, 1.3, 0.6], [82, 42, 0.9, 0.3], [176, 36, 0.8, 0.28],
    [112, 22, 0.8, 0.5], [140, 38, 0.9, 0.7], [130, 16, 1.1, 0.45], [100, 36, 1.0, 0.55],
  ];

  return (
    <svg class="wb-folder-svg" viewBox="0 0 260 176" fill="none" aria-hidden="true">
      <defs>
        <radialGradient id="folderBloom" cx="50%" cy="44%" r="48%">
          <stop offset="0%" stop-color="#FF4A4A" stop-opacity="0.34" />
          <stop offset="45%" stop-color="#B81620" stop-opacity="0.12" />
          <stop offset="100%" stop-color="#09090B" stop-opacity="0" />
        </radialGradient>
        <linearGradient id="folderBack" x1="60" y1="54" x2="200" y2="152" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#25252C" />
          <stop offset="100%" stop-color="#0D0D11" />
        </linearGradient>
        <linearGradient id="folderFront" x1="56" y1="74" x2="196" y2="162" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#292931" />
          <stop offset="14%" stop-color="#1A1A20" />
          <stop offset="68%" stop-color="#101014" />
          <stop offset="100%" stop-color="#08080A" />
        </linearGradient>
        <linearGradient id="folderRim" x1="64" y1="74" x2="196" y2="74" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.06" />
          <stop offset="32%" stop-color="#FF726B" stop-opacity="0.72" />
          <stop offset="52%" stop-color="#FFD4CE" stop-opacity="0.88" />
          <stop offset="72%" stop-color="#E53935" stop-opacity="0.58" />
          <stop offset="100%" stop-color="#FFFFFF" stop-opacity="0.06" />
        </linearGradient>
        <linearGradient id="folderPaper" x1="130" y1="62" x2="130" y2="82" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#FF625B" stop-opacity="0.45" />
          <stop offset="100%" stop-color="#191920" stop-opacity="0.9" />
        </linearGradient>
        <filter id="folderShadow" x="30" y="50" width="200" height="130" filterUnits="userSpaceOnUse">
          <feDropShadow dx="0" dy="14" stdDeviation="12" flood-color="#000000" flood-opacity="0.85" />
        </filter>
      </defs>

      {/* Ambient crimson glow behind folder opening */}
      <ellipse cx="130" cy="72" rx="92" ry="58" fill="url(#folderBloom)" />

      {/* Rising stardust / ember column */}
      <g>
        {embers.map(([cx, cy, r, op]) => (
          <circle cx={cx} cy={cy} r={r} fill="#FF8C82" opacity={op} />
        ))}
      </g>

      {/* Back folder leaf + tab */}
      <path
        d="M66 64C66 59.58 69.58 56 74 56H108C111.2 56 114.1 57.9 115.4 60.8L117.6 65.2C118.4 66.9 120.1 68 122 68H186C190.42 68 194 71.58 194 76V142C194 146.42 190.42 150 186 150H74C69.58 150 66 146.42 66 142V64Z"
        fill="url(#folderBack)"
        stroke="rgba(255,255,255,0.12)"
        stroke-width="1"
      />

      {/* Glowing inner rim / sheet inside folder */}
      <rect x="74" y="69" width="112" height="10" rx="3" fill="url(#folderPaper)" />

      {/* Front sculpted anodized leaf */}
      <g filter="url(#folderShadow)">
        <rect
          x="60"
          y="75"
          width="140"
          height="82"
          rx="11"
          fill="url(#folderFront)"
          stroke="rgba(255,255,255,0.10)"
          stroke-width="1"
        />
        {/* Luminous crimson specular edge along top lip */}
        <path d="M68 75.6H192" stroke="url(#folderRim)" stroke-width="1.6" stroke-linecap="round" />
        {/* Diagonal subtle studio sheen across front */}
        <path
          d="M62 84L138 75H189C195 75 200 80 200 86V110L62 138V84Z"
          fill="rgba(255,255,255,0.025)"
        />
      </g>

      {/* Debossed Beck emblem */}
      <g transform="translate(111 98) scale(0.58)" opacity="0.22">
        <rect x="11" y="27" width="12.5" height="22" rx="4.5" transform="rotate(-42 17.25 38)" fill="#000000" />
        <rect x="28" y="15" width="12.5" height="42" rx="4.5" transform="rotate(35 34.25 36)" fill="#000000" />
        <circle cx="51" cy="14" r="6.8" fill="#000000" />
      </g>
      <g transform="translate(111 97) scale(0.58)" opacity="0.16">
        <rect x="11" y="27" width="12.5" height="22" rx="4.5" transform="rotate(-42 17.25 38)" fill="#FFFFFF" />
        <rect x="28" y="15" width="12.5" height="42" rx="4.5" transform="rotate(35 34.25 36)" fill="#FFFFFF" />
        <circle cx="51" cy="14" r="6.8" fill="#FFFFFF" />
      </g>
    </svg>
  );
}

/** Precision dark titanium watch dial cropped artfully at top-right. */
function PrecisionClockArt(props: { hourAngle: number }) {
  const ticks = Array.from({ length: 60 }, (_, i) => i);
  return (
    <svg class="wb-clock-svg" viewBox="0 0 160 160" fill="none" aria-hidden="true">
      <defs>
        <radialGradient id="dialFace" cx="42%" cy="35%" r="65%">
          <stop offset="0%" stop-color="#26262F" />
          <stop offset="55%" stop-color="#131318" />
          <stop offset="100%" stop-color="#09090C" />
        </radialGradient>
        <linearGradient id="bezelGrad" x1="20" y1="10" x2="140" y2="150" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="rgba(255,255,255,0.28)" />
          <stop offset="45%" stop-color="rgba(255,255,255,0.06)" />
          <stop offset="100%" stop-color="rgba(255,255,255,0.16)" />
        </linearGradient>
      </defs>
      <circle cx="80" cy="80" r="74" fill="url(#dialFace)" stroke="url(#bezelGrad)" stroke-width="1.5" />
      <circle cx="80" cy="80" r="68" stroke="rgba(255,255,255,0.05)" stroke-width="1" />

      {/* 60 minute ticks + 12 bold hour batons */}
      {ticks.map((i) => {
        const isHour = i % 5 === 0;
        const deg = i * 6;
        return (
          <line
            x1="80"
            y1={isHour ? '13' : '15'}
            x2="80"
            y2={isHour ? '22' : '19'}
            stroke={isHour ? 'rgba(255,255,255,0.44)' : 'rgba(255,255,255,0.13)'}
            stroke-width={isHour ? '1.8' : '0.9'}
            stroke-linecap="round"
            transform={`rotate(${deg} 80 80)`}
          />
        );
      })}

      {/* Minimal numerals */}
      <text x="34" y="84" fill="rgba(255,255,255,0.52)" font-size="11" font-weight="600" text-anchor="middle">9</text>
      <text x="126" y="84" fill="rgba(255,255,255,0.34)" font-size="11" font-weight="600" text-anchor="middle">3</text>
      <text x="80" y="37" fill="rgba(255,255,255,0.34)" font-size="10" font-weight="600" text-anchor="middle">12</text>

      {/* Minute hand (12 o'clock) */}
      <g transform="rotate(312 80 80)">
        <line x1="80" y1="86" x2="80" y2="30" stroke="rgba(255,255,255,0.42)" stroke-width="1.8" stroke-linecap="round" />
      </g>

      {/* Peak hour hand */}
      <g transform={`rotate(${props.hourAngle} 80 80)`}>
        <line x1="80" y1="85" x2="80" y2="42" stroke="#FFFFFF" stroke-width="3.2" stroke-linecap="round" />
      </g>

      {/* Crimson seconds accent needle */}
      <g transform={`rotate(${(props.hourAngle + 145) % 360} 80 80)`}>
        <line x1="80" y1="92" x2="80" y2="34" stroke="#E83B3E" stroke-width="1" stroke-linecap="round" opacity="0.85" />
      </g>

      {/* Center metallic cap */}
      <circle cx="80" cy="80" r="4.2" fill="#1A1A20" stroke="#FFFFFF" stroke-width="1.5" />
      <circle cx="80" cy="80" r="1.5" fill="#E83B3E" />
    </svg>
  );
}

/** 3D sculpted anodized mechanical tally counter / cadence stopwatch. */
function TallyCounterArt(props: { activeDays: number }) {
  const digits = String(Math.min(999, props.activeDays)).padStart(3, '0');
  return (
    <svg class="wb-tally-svg" viewBox="0 0 110 116" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="tallyBody" x1="18" y1="22" x2="92" y2="104" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#33333D" />
          <stop offset="28%" stop-color="#1C1C23" />
          <stop offset="75%" stop-color="#0E0E13" />
          <stop offset="100%" stop-color="#1E1E26" />
        </linearGradient>
        <linearGradient id="tallyRim" x1="20" y1="20" x2="90" y2="100" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="rgba(255,255,255,0.34)" />
          <stop offset="50%" stop-color="rgba(255,255,255,0.06)" />
          <stop offset="100%" stop-color="rgba(255,255,255,0.18)" />
        </linearGradient>
        <filter id="tallyShadow" x="6" y="16" width="98" height="100" filterUnits="userSpaceOnUse">
          <feDropShadow dx="0" dy="10" stdDeviation="8" flood-color="#000000" flood-opacity="0.8" />
        </filter>
      </defs>
      {/* Top metal plunger */}
      <rect x="44" y="6" width="22" height="10" rx="3" fill="#2A2A34" stroke="rgba(255,255,255,0.22)" stroke-width="1" />
      <rect x="49" y="15" width="12" height="10" fill="#18181F" />
      {/* Side reset knob */}
      <rect x="86" y="48" width="9" height="18" rx="3" fill="#25252E" stroke="rgba(255,255,255,0.16)" stroke-width="1" />
      {/* Main circular metal housing */}
      <g filter="url(#tallyShadow)">
        <circle cx="55" cy="60" r="35" fill="url(#tallyBody)" stroke="url(#tallyRim)" stroke-width="1.4" />
        <circle cx="55" cy="60" r="28" fill="#0B0B0F" stroke="rgba(255,255,255,0.08)" stroke-width="1" />
      </g>
      {/* Mechanical odometer window */}
      <rect x="33" y="50" width="44" height="20" rx="4" fill="#060608" stroke="rgba(255,255,255,0.14)" stroke-width="1" />
      <line x1="47.5" y1="51" x2="47.5" y2="69" stroke="rgba(255,255,255,0.08)" stroke-width="0.8" />
      <line x1="62.5" y1="51" x2="62.5" y2="69" stroke="rgba(255,255,255,0.08)" stroke-width="0.8" />
      <text
        x="55"
        y="64"
        fill="rgba(255,255,255,0.78)"
        font-size="11.5"
        font-weight="600"
        font-family="ui-monospace, Menlo, monospace"
        letter-spacing="3.2"
        text-anchor="middle"
      >
        {digits}
      </text>
      {/* Bottom finger ring */}
      <path d="M44 95C44 103 66 103 66 95" stroke="rgba(255,255,255,0.22)" stroke-width="2.2" stroke-linecap="round" />
    </svg>
  );
}

/** Sculpted anodized dark ID lanyard pass hanging from brushed metallic clasp. */
function LanyardPassArt() {
  return (
    <svg class="wb-lanyard-svg" viewBox="0 0 112 126" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="strapGrad" x1="56" y1="0" x2="56" y2="34" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#24242D" />
          <stop offset="100%" stop-color="#111116" />
        </linearGradient>
        <linearGradient id="passBody" x1="22" y1="36" x2="94" y2="120" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#272730" />
          <stop offset="30%" stop-color="#16161C" />
          <stop offset="100%" stop-color="#0A0A0D" />
        </linearGradient>
        <linearGradient id="passRim" x1="22" y1="36" x2="92" y2="118" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="rgba(255,255,255,0.28)" />
          <stop offset="45%" stop-color="rgba(255,255,255,0.05)" />
          <stop offset="100%" stop-color="rgba(255,255,255,0.14)" />
        </linearGradient>
        <filter id="passShadow" x="10" y="34" width="94" height="92" filterUnits="userSpaceOnUse">
          <feDropShadow dx="0" dy="10" stdDeviation="8" flood-color="#000000" flood-opacity="0.82" />
        </filter>
      </defs>
      {/* Hanging ribbon strap */}
      <path d="M47 0H65V26H47V0Z" fill="url(#strapGrad)" />
      <line x1="47.5" y1="0" x2="47.5" y2="26" stroke="rgba(255,255,255,0.12)" stroke-width="1" />
      <line x1="64.5" y1="0" x2="64.5" y2="26" stroke="rgba(255,255,255,0.08)" stroke-width="1" />
      {/* Metallic rivet & clip */}
      <circle cx="56" cy="14" r="3.5" fill="#3B3B46" stroke="rgba(255,255,255,0.3)" stroke-width="0.9" />
      <rect x="49" y="25" width="14" height="17" rx="3.5" fill="#2A2A34" stroke="rgba(255,255,255,0.26)" stroke-width="1" />
      {/* Anodized badge card */}
      <g filter="url(#passShadow)">
        <rect x="24" y="39" width="64" height="80" rx="10" fill="url(#passBody)" stroke="url(#passRim)" stroke-width="1.2" />
        {/* Punched slot */}
        <rect x="47" y="45" width="18" height="4.5" rx="2.25" fill="#070709" stroke="rgba(255,255,255,0.12)" stroke-width="0.8" />
        {/* Diagonal brushed sheen */}
        <path d="M25 60L87 44V66L25 84V60Z" fill="rgba(255,255,255,0.03)" />
        {/* Subtle embossed detail lines */}
        <line x1="34" y1="98" x2="58" y2="98" stroke="rgba(255,255,255,0.14)" stroke-width="2" stroke-linecap="round" />
        <line x1="34" y1="105" x2="48" y2="105" stroke="rgba(255,255,255,0.08)" stroke-width="2" stroke-linecap="round" />
      </g>
    </svg>
  );
}

/** Sculpted 3D extruded glass-metal archetype emblem with neon rim-edge light. */
function ArchetypeGlyph(props: { id: string }) {
  if (props.id === 'clipboard') {
    return (
      <svg class="wrapped-archetype-svg" viewBox="0 0 180 116" fill="none" aria-hidden="true">
        <defs>
          <linearGradient id="archMetalC" x1="54" y1="14" x2="128" y2="104" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#353542" />
            <stop offset="45%" stop-color="#191922" />
            <stop offset="100%" stop-color="#0B0B10" />
          </linearGradient>
          <linearGradient id="archRimC" x1="52" y1="12" x2="132" y2="104" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.55" />
            <stop offset="45%" stop-color="#C084FC" stop-opacity="0.85" />
            <stop offset="100%" stop-color="#FF5C58" stop-opacity="0.7" />
          </linearGradient>
          <filter id="archGlowC" x="30" y="0" width="120" height="116" filterUnits="userSpaceOnUse">
            <feDropShadow dx="0" dy="12" stdDeviation="12" flood-color="#000000" flood-opacity="0.85" />
          </filter>
        </defs>
        <g filter="url(#archGlowC)">
          <rect x="54" y="20" width="72" height="82" rx="14" fill="url(#archMetalC)" stroke="url(#archRimC)" stroke-width="2" />
          <rect x="72" y="12" width="36" height="16" rx="6" fill="#23232D" stroke="url(#archRimC)" stroke-width="1.8" />
          <line x1="70" y1="48" x2="110" y2="48" stroke="rgba(255,255,255,0.28)" stroke-width="3.5" stroke-linecap="round" />
          <line x1="70" y1="64" x2="100" y2="64" stroke="rgba(255,255,255,0.2)" stroke-width="3.5" stroke-linecap="round" />
          <line x1="70" y1="80" x2="92" y2="80" stroke="rgba(255,255,255,0.14)" stroke-width="3.5" stroke-linecap="round" />
        </g>
      </svg>
    );
  }

  // Sculpted 3D extruded `>_` Hacker / Builder centerpiece
  return (
    <svg class="wrapped-archetype-svg" viewBox="0 0 210 124" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="chevFace" x1="36" y1="16" x2="108" y2="102" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#3E3E4B" />
          <stop offset="35%" stop-color="#202028" />
          <stop offset="78%" stop-color="#111116" />
          <stop offset="100%" stop-color="#25252F" />
        </linearGradient>
        <linearGradient id="chevRim" x1="34" y1="14" x2="178" y2="104" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.72" />
          <stop offset="38%" stop-color="#A855F7" stop-opacity="0.92" />
          <stop offset="72%" stop-color="#EC4899" stop-opacity="0.78" />
          <stop offset="100%" stop-color="#FF5E5E" stop-opacity="0.88" />
        </linearGradient>
        <radialGradient id="chevAmbient" cx="50%" cy="55%" r="50%">
          <stop offset="0%" stop-color="#A855F7" stop-opacity="0.22" />
          <stop offset="55%" stop-color="#E53935" stop-opacity="0.08" />
          <stop offset="100%" stop-color="#09090B" stop-opacity="0" />
        </radialGradient>
        <filter id="chevShadow" x="14" y="6" width="184" height="118" filterUnits="userSpaceOnUse">
          <feDropShadow dx="0" dy="14" stdDeviation="11" flood-color="#000000" flood-opacity="0.88" />
        </filter>
      </defs>

      <ellipse cx="105" cy="68" rx="84" ry="44" fill="url(#chevAmbient)" />

      <g filter="url(#chevShadow)">
        {/* 3D extruded chevron `>` */}
        <path
          d="M44 21C47.8 17.5 53.7 17.7 57.3 21.4L94.8 55.8C98.4 59.1 98.4 64.9 94.8 68.2L57.3 102.6C53.7 106.3 47.8 106.5 44 103C40.1 99.4 39.9 93.3 43.6 89.5L73.2 62L43.6 34.5C39.9 30.7 40.1 24.6 44 21Z"
          fill="url(#chevFace)"
          stroke="url(#chevRim)"
          stroke-width="2"
        />
        {/* Inner top specular highlight on chevron */}
        <path
          d="M49 26L87 61"
          stroke="rgba(255,255,255,0.22)"
          stroke-width="2.5"
          stroke-linecap="round"
        />

        {/* 3D extruded underscore `_` */}
        <rect
          x="108"
          y="85"
          width="62"
          height="19"
          rx="9.5"
          fill="url(#chevFace)"
          stroke="url(#chevRim)"
          stroke-width="2"
        />
        <line
          x1="118"
          y1="89.5"
          x2="160"
          y2="89.5"
          stroke="rgba(255,255,255,0.24)"
          stroke-width="1.8"
          stroke-linecap="round"
        />
      </g>
    </svg>
  );
}

export function WrappedView(props: WrappedViewProps) {
  const isZh = createMemo(() => locale() === 'zh');
  const archetype = createMemo(() => deriveArchetype(props.report, isZh()));
  const topApp = createMemo(() => props.report.top_apps[0] ?? null);
  const topAppIcon = createMemo(() => appIconUrl(topApp() ?? undefined));
  const collageIcons = createMemo(() =>
    props.report.top_apps
      .slice(0, 4)
      .map((a) => ({ title: a.title, src: appIconUrl(a) }))
      .filter((a): a is { title: string; src: string } => Boolean(a.src))
      .slice(0, 3),
  );
  const maxMonthVal = createMemo(() => {
    const vals = props.report.monthly_activity.map((m) => m.wakes + m.actions);
    return Math.max(1, ...vals);
  });
  const weekdayCaps = createMemo(() => getWeekdayKeycaps(props.report.busiest_weekday));
  const hourAngle = createMemo(() => ((props.report.peak_hour % 12) / 12) * 360);
  const yearLabel = createMemo(() =>
    props.report.year ? String(props.report.year) : isZh() ? '全部' : 'ALL',
  );
  const showAliases = createMemo(() => props.report.aliases_count > 0);

  return (
    <div class="wrapped-canvas">
      {/* Subtle laser accent filaments echoing the sculptural ribbon geometry */}
      <div class="wrapped-outer-grain" aria-hidden="true" />
      <div class="wrapped-bento tabular">
        {/* Cell 1: FIRST USED (col 1-2, row 1-2) */}
        <div class="wb-cell wb-installed">
          <div class="wb-folder-stage">
            <ObsidianFolderArt />
          </div>
          <div class="wb-meta">
            <div class="wb-eyebrow">{isZh() ? '初次使用' : 'FIRST USED'}</div>
            <div class="wb-val-lg">
              {formatFirstUsedDate(props.report.first_used_date, isZh())}
            </div>
            <div class="wb-sub">
              {isZh()
                ? `你已与 Beck 相伴 ${formatNumber(props.report.days_since_install)} 天`
                : `You started using Beck ${formatNumber(props.report.days_since_install)} days ago.`}
            </div>
          </div>
        </div>

        {/* Cell 2: TIMES OPENED (col 3, row 1) */}
        <div class="wb-cell wb-opened">
          <div class="wb-app-badge-wrap" aria-hidden="true">
            <div class="wb-app-badge">
              <BeckEmblemSvg class="wb-app-badge-mark" />
            </div>
          </div>
          <div class="wb-meta">
            <div class="wb-val">{formatNumber(props.report.total_wakes)}</div>
            <div class="wb-sub">{isZh() ? '唤起次数' : 'Times opened'}</div>
          </div>
        </div>

        {/* Cell 3: COMMANDS RUN (col 4, row 1) */}
        <div class="wb-cell wb-commands">
          <div class="wb-cmd-tiles" aria-hidden="true">
            <span class="wb-cmd-tile t1">
              <svg width="16" height="16" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.3">
                <rect x="2.5" y="2.5" width="4" height="4" rx="1" />
                <rect x="8.5" y="2.5" width="4" height="4" rx="1" />
                <rect x="2.5" y="8.5" width="4" height="4" rx="1" />
                <rect x="8.5" y="8.5" width="4" height="4" rx="1" />
              </svg>
            </span>
            <span class="wb-cmd-tile t2">
              <svg width="16" height="16" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.3">
                <rect x="3.5" y="3" width="8" height="9.5" rx="1.4" />
                <path d="M5.5 3V2.2a.7.7 0 0 1 .7-.7h2.6a.7.7 0 0 1 .7.7V3" />
              </svg>
            </span>
            <span class="wb-cmd-tile t3">
              <svg width="16" height="16" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">
                <path d="M4.5 5.5 7 7.5 4.5 9.5" />
                <line x1="8" y1="9.5" x2="10.5" y2="9.5" />
              </svg>
            </span>
            <span class="wb-cmd-tile t4">
              <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round">
                <path d="M8.5 2 4 8.2h3.5L6.5 13 11 6.8H7.5L8.5 2Z" />
              </svg>
            </span>
          </div>
          <div class="wb-meta">
            <div class="wb-val">{formatNumber(props.report.commands_run)}</div>
            <div class="wb-sub">{isZh() ? '执行命令' : 'Commands run'}</div>
          </div>
        </div>

        {/* Cell 4: APPS LAUNCHED (col 5, row 1) */}
        <div class="wb-cell wb-launched">
          <div class="wb-mini-search" aria-hidden="true">
            <BeckEmblemSvg class="wb-mini-search-mark" />
            <span class="wb-mini-search-cursor" />
            <span class="wb-mini-search-text">
              {isZh() ? '搜索应用与命令' : 'Search for apps and'}
            </span>
          </div>
          <div class="wb-meta">
            <div class="wb-val">{formatNumber(props.report.apps_launched)}</div>
            <div class="wb-sub">{isZh() ? '启动应用' : 'Apps launched'}</div>
          </div>
        </div>

        {/* Cell 5: MOST ACTIVE HOUR (col 6, row 1) */}
        <div class="wb-cell wb-hour">
          <div class="wb-clock-wrap">
            <PrecisionClockArt hourAngle={hourAngle()} />
          </div>
          <div class="wb-meta">
            <div class="wb-val">{formatHour12(props.report.peak_hour, isZh())}</div>
            <div class="wb-sub">{isZh() ? '最活跃时段' : 'Most active hour'}</div>
          </div>
        </div>

        {/* Cell 6: TOP APP (col 1-2, row 3) */}
        <div class="wb-cell wb-top-app">
          <div class="wb-silk-wave" aria-hidden="true" />
          <Show
            when={topAppIcon()}
            fallback={
              <Show when={topApp()}>
                {(app) => (
                  <div class="wb-top-app-fallback" aria-hidden="true">
                    {app().title.slice(0, 1).toUpperCase()}
                  </div>
                )}
              </Show>
            }
          >
            {(src) => (
              <div class="wb-top-app-badge">
                <img
                  class="wb-top-app-icon"
                  src={src()}
                  alt={topApp()?.title ?? ''}
                  draggable={false}
                />
              </div>
            )}
          </Show>
          <div class="wb-meta">
            <div class="wb-eyebrow">{isZh() ? '最常用应用' : 'TOP APP'}</div>
            <div class="wb-val-lg">{topApp()?.title ?? '—'}</div>
            <div class="wb-sub">
              {topApp()
                ? isZh()
                  ? `共启动 ${topApp()!.title} ${formatNumber(topApp()!.count)} 次`
                  : `You launched ${topApp()!.title} ${formatNumber(topApp()!.count)} times.`
                : isZh()
                  ? '通过 Beck 启动应用后展示'
                  : 'Launch apps via Beck to see your #1.'}
            </div>
          </div>
        </div>

        {/* Cell 7: CENTER HERO (col 3-4, row 2-3) */}
        <div class="wb-cell wb-hero">
          <div class="wb-hero-ribbon" aria-hidden="true" />
          <div class="wb-hero-grain" aria-hidden="true" />
          <div class="wb-hero-content">
            <BeckEmblemSvg class="wb-hero-logo" />
            <div class="wb-hero-title">
              <span>Beck</span>
              <span>Wrapped</span>
            </div>
            <div class="wb-hero-pill">{yearLabel()}</div>
          </div>
        </div>

        {/* Cell 8: MOST PRODUCTIVE DAY (col 5-6, row 2) */}
        <div class="wb-cell wb-weekday">
          <div class="wb-key-grid" aria-hidden="true">
            <For each={[0, 1, 2]}>
              {(row) => (
                <For each={[0, 1, 2, 3, 4, 5, 6]}>
                  {(col) => {
                    const isLit = row === 1 && col >= 2 && col <= 4;
                    return (
                      <span class="wb-key-cap" classList={{ lit: isLit }}>
                        {isLit ? weekdayCaps()[col - 2] : ''}
                      </span>
                    );
                  }}
                </For>
              )}
            </For>
          </div>
          <div class="wb-meta">
            <div class="wb-val-lg">
              {getWeekdayName(props.report.busiest_weekday, isZh())}
            </div>
            <div class="wb-sub">{isZh() ? '最高效的一天' : 'Most productive day'}</div>
          </div>
        </div>

        {/* Cell 9: APPS USED (col 1, row 4) */}
        <div class="wb-cell wb-apps-used">
          <div class="wb-icon-collage" aria-hidden="true">
            <For each={collageIcons()}>
              {(item, idx) => (
                <img
                  class={`wb-collage-img c${idx()}`}
                  src={item.src}
                  alt={item.title}
                  draggable={false}
                />
              )}
            </For>
          </div>
          <div class="wb-meta">
            <div class="wb-val">{formatNumber(props.report.unique_apps_used)}</div>
            <div class="wb-sub">{isZh() ? '使用过的应用' : 'Apps used'}</div>
          </div>
        </div>

        {/* Cell 10: BUSIEST MONTH (col 2, row 4) */}
        <div class="wb-cell wb-month">
          <div class="wb-month-bars" aria-hidden="true">
            <For each={props.report.monthly_activity}>
              {(m) => {
                const total = m.wakes + m.actions;
                const pct = total === 0 ? 10 : Math.max(18, (total / maxMonthVal()) * 100);
                return (
                  <span
                    class="wb-month-bar"
                    classList={{
                      peak: m.month === props.report.busiest_month && total > 0,
                      empty: total === 0,
                    }}
                    style={{ height: `${pct}%` }}
                  />
                );
              }}
            </For>
          </div>
          <div class="wb-meta">
            <div class="wb-val">{getMonthName(props.report.busiest_month, isZh())}</div>
            <div class="wb-sub">{isZh() ? '最忙碌月份' : 'Busiest month'}</div>
          </div>
        </div>

        {/* Cell 11: ACTIONS A DAY (col 3, row 4) */}
        <div class="wb-cell wb-cadence">
          <div class="wb-tally-wrap">
            <TallyCounterArt activeDays={props.report.active_days} />
          </div>
          <div class="wb-meta">
            <div class="wb-val">{props.report.actions_per_day.toFixed(1)}</div>
            <div class="wb-sub">{isZh() ? '日均执行' : 'Actions a day'}</div>
          </div>
        </div>

        {/* Cell 12: ALIASES / BEST STREAK (col 4, row 4) */}
        <div class="wb-cell wb-aliases">
          <div class="wb-lanyard-wrap">
            <LanyardPassArt />
          </div>
          <div class="wb-meta">
            <div class="wb-val">
              {showAliases()
                ? formatNumber(props.report.aliases_count)
                : `${props.report.longest_streak_days}d`}
            </div>
            <div class="wb-sub">
              {showAliases()
                ? isZh()
                  ? '快捷别名'
                  : 'Aliases'
                : isZh()
                  ? '最长连续活跃'
                  : 'Best streak'}
            </div>
          </div>
        </div>

        {/* Cell 13: ARCHETYPE / APP TRENDS (col 5-6, row 3-4) */}
        <div class="wb-cell wb-archetype">
          <div class="wb-archetype-art">
            <ArchetypeGlyph id={archetype().id} />
          </div>
          <div class="wb-meta">
            <div class="wb-eyebrow">{archetype().eyebrow}</div>
            <div class="wb-val-lg">{archetype().title}</div>
            <div class="wb-sub wb-archetype-desc">{archetype().description}</div>
          </div>
        </div>
      </div>
    </div>
  );
}
