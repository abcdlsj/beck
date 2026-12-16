import type { UsageStatsReport } from '../types/ipc';

export type WrappedArchetypeId = 'hacker' | 'clipboard' | 'architect' | 'speedrunner' | 'explorer';

export interface WrappedArchetype {
  id: WrappedArchetypeId;
  title: string;
  description: string;
  eyebrow: string;
}

const MONTHS_EN = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
];

const MONTHS_ZH = [
  '一月',
  '二月',
  '三月',
  '四月',
  '五月',
  '六月',
  '七月',
  '八月',
  '九月',
  '十月',
  '十一月',
  '十二月',
];

const MONTHS_SHORT_EN = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'May',
  'Jun',
  'Jul',
  'Aug',
  'Sep',
  'Oct',
  'Nov',
  'Dec',
];

const WEEKDAYS_EN = [
  'Monday',
  'Tuesday',
  'Wednesday',
  'Thursday',
  'Friday',
  'Saturday',
  'Sunday',
];

const WEEKDAYS_ZH = ['星期一', '星期二', '星期三', '星期四', '星期五', '星期六', '星期日'];

const WEEKDAY_SHORT_EN = ['M', 'T', 'W', 'T', 'F', 'S', 'S'];
const WEEKDAY_SHORT_ZH = ['一', '二', '三', '四', '五', '六', '日'];

const DEV_APP_KEYWORDS = [
  'ghostty',
  'iterm',
  'terminal',
  'warp',
  'wezterm',
  'alacritty',
  'kitty',
  'cursor',
  'code',
  'vscode',
  'zed',
  'xcode',
  'intellij',
  'webstorm',
  'goland',
  'pycharm',
  'neovim',
  'vim',
  'orbstack',
  'docker',
  'tableplus',
  'postman',
  'hark',
  'warren',
  'sumi',
  'quiet',
  'gaze',
  'tower',
  'fork',
  'github',
];

export function formatNumber(n: number): string {
  return n.toLocaleString('en-US');
}

export function formatHour12(hour: number, zh: boolean): string {
  const h = ((hour % 24) + 24) % 24;
  if (zh) return `${String(h).padStart(2, '0')}:00`;
  if (h === 0) return '12am';
  if (h < 12) return `${h}am`;
  if (h === 12) return '12pm';
  return `${h - 12}pm`;
}

export function formatFirstUsedDate(iso: string | null, zh: boolean): string {
  if (!iso) return zh ? '今天' : 'Today';
  const parts = iso.split('-').map((p) => Number(p));
  if (parts.length !== 3 || parts.some((p) => Number.isNaN(p))) return iso;
  const [y, m, d] = parts;
  if (zh) return `${y}.${String(m).padStart(2, '0')}.${String(d).padStart(2, '0')}`;
  const mon = MONTHS_SHORT_EN[Math.max(0, Math.min(11, m - 1))];
  return `${mon} ${d}, ${y}`;
}

export function formatShortMonthDay(iso: string, zh: boolean): string {
  const parts = iso.split('-').map((p) => Number(p));
  if (parts.length !== 3 || parts.some((p) => Number.isNaN(p))) return iso;
  const [, m, d] = parts;
  if (zh) return `${m}/${String(d).padStart(2, '0')}`;
  const mon = MONTHS_SHORT_EN[Math.max(0, Math.min(11, m - 1))];
  return `${mon} ${d}`;
}

export function formatTimeSavedShort(secs: number, zh: boolean): string {
  if (secs < 60) return zh ? `${secs} 秒` : `${secs}s`;
  if (secs < 3600) {
    const m = Math.max(1, Math.round(secs / 60));
    return zh ? `${m} 分钟` : `${m}m`;
  }
  const hrs = secs / 3600;
  const formatted = hrs >= 10 ? String(Math.round(hrs)) : hrs.toFixed(1).replace(/\.0$/, '');
  return zh ? `${formatted} 小时` : `${formatted}h`;
}

export function getMonthName(month1Based: number, zh: boolean): string {
  const idx = Math.max(0, Math.min(11, (month1Based || 1) - 1));
  return zh ? MONTHS_ZH[idx] : MONTHS_EN[idx];
}

export function getWeekdayName(weekday0Mon: number, zh: boolean): string {
  const idx = Math.max(0, Math.min(6, weekday0Mon || 0));
  return zh ? WEEKDAYS_ZH[idx] : WEEKDAYS_EN[idx];
}

export function deriveArchetype(report: UsageStatsReport, zh: boolean): WrappedArchetype {
  const totalActions = report.total_actions;
  const topApps = report.top_apps.slice(0, 5);
  const devHits = topApps.filter((a) => {
    const hay = `${a.id} ${a.title}`.toLowerCase();
    return DEV_APP_KEYWORDS.some((kw) => hay.includes(kw));
  }).length;

  const clipCount = report.category_breakdown.find((c) => c.category === 'clipboard')?.count ?? 0;
  const devCatCount = report.category_breakdown
    .filter((c) => c.category === 'script' || c.category === 'port' || c.category === 'process')
    .reduce((acc, c) => acc + c.count, 0);

  let id: WrappedArchetypeId = 'explorer';
  if (totalActions < 10 && report.total_wakes < 20) {
    id = 'explorer';
  } else if (devHits >= 2 || devCatCount >= 12) {
    id = 'hacker';
  } else if (totalActions > 0 && clipCount / totalActions >= 0.35) {
    id = 'clipboard';
  } else if (report.actions_per_day >= 20 || report.total_wakes >= 500) {
    id = 'speedrunner';
  } else if (report.longest_streak_days >= 10) {
    id = 'architect';
  } else {
    id = 'hacker';
  }

  const copy: Record<WrappedArchetypeId, { en: [string, string]; zh: [string, string] }> = {
    hacker: {
      en: [
        'Hacker',
        'You build the world around you with sharp tools — every invocation straight into flow.',
      ],
      zh: [
        '极客构建者',
        '以锋利工具构建世界。从终端到编辑器，每一次唤起都直奔心流。',
      ],
    },
    clipboard: {
      en: [
        'Clipboard Ninja',
        'Nothing slips past your clipboard. Snippets, links, and ideas move at the speed of thought.',
      ],
      zh: [
        '剪贴板大师',
        '剪贴板是你的第二大脑。文字、代码与灵感在你指尖无缝流转。',
      ],
    },
    architect: {
      en: [
        'Flow Architect',
        'Consistency is your edge. Every shortcut compounds into an effortless daily rhythm.',
      ],
      zh: [
        '节奏建筑师',
        '克制而稳定的日常节奏，让每一次快捷键唤起都沉淀为肌肉记忆。',
      ],
    },
    speedrunner: {
      en: [
        'Speedrunner',
        'Zero hunting through menus or docks. One keystroke, instant intent, straight to action.',
      ],
      zh: [
        '极速键盘流',
        '从不在菜单与程序坞中翻找。一键唤起，意图直达核心动作。',
      ],
    },
    explorer: {
      en: [
        'Explorer',
        'Your command palette journey has just begun. Every invoke shapes a faster workflow.',
      ],
      zh: [
        '效率探索者',
        '命令面板之旅刚刚启程。每一次唤起与执行，都在塑形更顺手的工作流。',
      ],
    },
  };

  const [title, description] = zh ? copy[id].zh : copy[id].en;
  return {
    id,
    title,
    description,
    eyebrow: zh ? '使用画像' : 'ARCHETYPE',
  };
}

function loadImage(src: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = src;
  });
}

function roundRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  const radius = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + w, y, x + w, y + h, radius);
  ctx.arcTo(x + w, y + h, x, y + h, radius);
  ctx.arcTo(x, y + h, x, y, radius);
  ctx.arcTo(x, y, x + w, y, radius);
  ctx.closePath();
}

function drawBeckEmblem(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  color: string,
) {
  ctx.save();
  ctx.translate(x, y);
  const s = size / 64;
  ctx.scale(s, s);
  ctx.fillStyle = color;

  ctx.save();
  ctx.translate(17.25, 38);
  ctx.rotate((-42 * Math.PI) / 180);
  roundRectPath(ctx, -6.25, -11, 12.5, 22, 4.5);
  ctx.fill();
  ctx.restore();

  ctx.save();
  ctx.translate(34.25, 36);
  ctx.rotate((35 * Math.PI) / 180);
  roundRectPath(ctx, -6.25, -21, 12.5, 42, 4.5);
  ctx.fill();
  ctx.restore();

  ctx.beginPath();
  ctx.arc(51, 14, 6.8, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawWrappedText(
  ctx: CanvasRenderingContext2D,
  text: string,
  x: number,
  y: number,
  maxWidth: number,
  lineHeight: number,
  maxLines: number,
) {
  const isCjk = /[\u4e00-\u9fff]/.test(text);
  const tokens = isCjk ? Array.from(text) : text.split(/\s+/);
  const lines: string[] = [];
  let current = '';

  for (const tok of tokens) {
    const candidate = current ? (isCjk ? current + tok : `${current} ${tok}`) : tok;
    if (ctx.measureText(candidate).width <= maxWidth) {
      current = candidate;
    } else {
      if (current) lines.push(current);
      current = tok;
      if (lines.length >= maxLines - 1) break;
    }
  }
  if (current && lines.length < maxLines) lines.push(current);

  lines.forEach((line, idx) => {
    ctx.fillText(line, x, y + idx * lineHeight);
  });
}

function drawTruncatedText(
  ctx: CanvasRenderingContext2D,
  text: string,
  x: number,
  y: number,
  maxWidth: number,
) {
  if (ctx.measureText(text).width <= maxWidth) {
    ctx.fillText(text, x, y);
    return;
  }
  let s = text;
  while (s.length > 1 && ctx.measureText(`${s}…`).width > maxWidth) {
    s = s.slice(0, -1);
  }
  ctx.fillText(`${s}…`, x, y);
}

function drawSculptedRibbonBackdrop(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  angleDeg = 42,
) {
  ctx.save();
  const rad = (angleDeg * Math.PI) / 180;
  const cx = x + w * 0.5;
  const cy = y + h * 0.5;
  const span = Math.hypot(w, h) * 0.55;
  const dx = Math.cos(rad) * span;
  const dy = Math.sin(rad) * span;

  const grad = ctx.createLinearGradient(cx - dx, cy - dy, cx + dx, cy + dy);
  grad.addColorStop(0.0, '#050102');
  grad.addColorStop(0.18, '#090203');
  grad.addColorStop(0.24, '#040102');
  grad.addColorStop(0.26, '#230407');
  grad.addColorStop(0.33, '#9E131D');
  grad.addColorStop(0.375, '#FA4A52');
  grad.addColorStop(0.386, '#FF8B84');
  grad.addColorStop(0.394, '#0C0204');
  grad.addColorStop(0.45, '#050102');
  grad.addColorStop(0.47, '#2B0408');
  grad.addColorStop(0.55, '#C41A24');
  grad.addColorStop(0.605, '#FF5C58');
  grad.addColorStop(0.616, '#FF9E96');
  grad.addColorStop(0.625, '#0E0204');
  grad.addColorStop(0.68, '#050102');
  grad.addColorStop(0.71, '#34060B');
  grad.addColorStop(0.79, '#B01620');
  grad.addColorStop(0.845, '#F2474E');
  grad.addColorStop(0.86, '#100204');
  grad.addColorStop(1.0, '#050102');
  ctx.fillStyle = grad;
  ctx.fillRect(x, y, w, h);

  // Subtle vignette
  const vig = ctx.createRadialGradient(
    cx,
    cy,
    Math.min(w, h) * 0.2,
    cx,
    cy,
    Math.max(w, h) * 0.72,
  );
  vig.addColorStop(0, 'rgba(0,0,0,0.04)');
  vig.addColorStop(1, 'rgba(0,0,0,0.62)');
  ctx.fillStyle = vig;
  ctx.fillRect(x, y, w, h);
  ctx.restore();
}

function drawAnalogGrain(ctx: CanvasRenderingContext2D, w: number, h: number, alpha = 0.045) {
  const tile = document.createElement('canvas');
  tile.width = 128;
  tile.height = 128;
  const tctx = tile.getContext('2d');
  if (!tctx) return;
  const img = tctx.createImageData(128, 128);
  let seed = 133791;
  for (let i = 0; i < img.data.length; i += 4) {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    const v = seed >>> 24;
    img.data[i] = v;
    img.data[i + 1] = v;
    img.data[i + 2] = v;
    img.data[i + 3] = Math.round(alpha * 255);
  }
  tctx.putImageData(img, 0, 0);
  const pat = ctx.createPattern(tile, 'repeat');
  if (!pat) return;
  ctx.save();
  ctx.fillStyle = pat;
  ctx.fillRect(0, 0, w, h);
  ctx.restore();
}

/**
 * Renders the Beck Wrapped Obsidian & Coral Satin Editorial Poster at 2x Retina
 * (1960 × 1160) for high-resolution PNG export.
 */
export async function renderWrappedPosterPng(
  report: UsageStatsReport,
  zh: boolean,
): Promise<string> {
  const W = 1960;
  const H = 1160;
  const canvas = document.createElement('canvas');
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('Canvas 2D unavailable');

  const UI_FONT = '"Space Grotesk", -apple-system, BlinkMacSystemFont, "PingFang SC", sans-serif';
  const MONO_FONT = '"JetBrains Mono", "SF Mono", Menlo, monospace';
  const CORAL = '#FA4A52';
  const HAIRLINE = 'rgba(255, 255, 255, 0.085)';

  // 1. Sculpted obsidian & crimson-coral satin outer backdrop
  drawSculptedRibbonBackdrop(ctx, 0, 0, W, H, 42);
  drawAnalogGrain(ctx, W, H, 0.05);

  // 2. Floating obsidian monolith container
  const padX = 64;
  const padY = 56;
  const bx = padX;
  const by = padY;
  const bw = W - padX * 2;
  const bh = H - padY * 2;
  const radius = 28;

  ctx.save();
  ctx.shadowColor = 'rgba(0, 0, 0, 0.85)';
  ctx.shadowBlur = 64;
  ctx.shadowOffsetY = 24;
  roundRectPath(ctx, bx, by, bw, bh, radius);
  ctx.fillStyle = '#0A0A0E';
  ctx.fill();
  ctx.restore();

  // Clip everything inside monolith
  ctx.save();
  roundRectPath(ctx, bx, by, bw, bh, radius);
  ctx.clip();

  // Layout geometry
  const spineW = Math.round(bw * 0.315);
  const stageX = bx + spineW;
  const stageW = bw - spineW;

  // === LEFT SPINE ===
  ctx.save();
  ctx.beginPath();
  ctx.rect(bx, by, spineW, bh);
  ctx.clip();

  // Subtle folded satin light sweep on top-left of spine
  const spineBase = ctx.createLinearGradient(bx, by, bx + spineW, by + bh);
  spineBase.addColorStop(0, '#12090B');
  spineBase.addColorStop(0.45, '#0C0B0F');
  spineBase.addColorStop(1, '#08080B');
  ctx.fillStyle = spineBase;
  ctx.fillRect(bx, by, spineW, bh);

  const ribbonGlow = ctx.createRadialGradient(
    bx + spineW * 0.12,
    by + bh * 0.06,
    12,
    bx + spineW * 0.18,
    by + bh * 0.14,
    spineW * 0.95,
  );
  ribbonGlow.addColorStop(0, 'rgba(250, 74, 82, 0.24)');
  ribbonGlow.addColorStop(0.55, 'rgba(180, 22, 34, 0.08)');
  ribbonGlow.addColorStop(1, 'rgba(10, 10, 14, 0)');
  ctx.fillStyle = ribbonGlow;
  ctx.fillRect(bx, by, spineW, bh);

  // Soft velvet satin contour on spine
  const sheen = ctx.createLinearGradient(bx, by, bx + spineW, by + bh * 0.58);
  sheen.addColorStop(0, 'rgba(250, 74, 82, 0)');
  sheen.addColorStop(0.42, 'rgba(250, 74, 82, 0.06)');
  sheen.addColorStop(0.50, 'rgba(255, 134, 128, 0.09)');
  sheen.addColorStop(0.58, 'rgba(250, 74, 82, 0)');
  ctx.fillStyle = sheen;
  ctx.fillRect(bx, by, spineW, bh * 0.65);

  const spPad = 48;
  const spX = bx + spPad;
  const spInnerW = spineW - spPad * 2;

  // Brand lockup
  roundRectPath(ctx, spX, by + 44, 44, 44, 11);
  ctx.fillStyle = CORAL;
  ctx.fill();
  drawBeckEmblem(ctx, spX + 7, by + 51, 30, '#FFFFFF');

  ctx.fillStyle = '#F5F5F8';
  ctx.font = `600 32px ${UI_FONT}`;
  ctx.textBaseline = 'middle';
  ctx.fillText('beck', spX + 58, by + 66);

  // Year pill
  const yearLabel = report.year ? String(report.year) : zh ? '全部' : 'ALL TIME';
  ctx.font = `500 18px ${MONO_FONT}`;
  const yrW = ctx.measureText(yearLabel).width + 26;
  roundRectPath(ctx, bx + spineW - spPad - yrW, by + 48, yrW, 34, 17);
  ctx.fillStyle = 'rgba(255,255,255,0.06)';
  ctx.fill();
  ctx.strokeStyle = 'rgba(255,255,255,0.14)';
  ctx.lineWidth = 1.5;
  ctx.stroke();
  ctx.fillStyle = '#E4E4EC';
  ctx.textAlign = 'center';
  ctx.fillText(yearLabel, bx + spineW - spPad - yrW / 2, by + 65);
  ctx.textAlign = 'left';

  // Primary Hero Counter
  const heroY = by + 188;
  ctx.fillStyle = '#8C8C9B';
  ctx.font = `500 17px ${MONO_FONT}`;
  ctx.textBaseline = 'top';
  ctx.fillText(zh ? '年度唤醒总计' : 'TOTAL SUMMONS', spX, heroY);

  ctx.fillStyle = '#FFFFFF';
  ctx.font = `600 112px ${UI_FONT}`;
  ctx.fillText(formatNumber(report.total_wakes), spX - 4, heroY + 30);

  const timeSaved = formatTimeSavedShort(report.estimated_time_saved_secs, zh);
  const subText = zh
    ? `${formatNumber(report.total_actions)} 次执行  ·  省下 ${timeSaved}`
    : `${formatNumber(report.total_actions)} actions  ·  ${timeSaved} saved`;
  ctx.fillStyle = '#A8A8B6';
  ctx.font = `400 22px ${UI_FONT}`;
  ctx.fillText(subText, spX, heroY + 158);

  // Summon Flow Strip (topWakeSource -> topApp) — fitted capsule
  const wakeSrc = report.top_wake_sources?.[0];
  const destApp = report.top_apps[0];
  if (wakeSrc && destApp) {
    const flowY = heroY + 214;
    const tagTxt = zh ? '跃迁' : 'FLOW';
    ctx.font = `500 14px ${MONO_FONT}`;
    const tagW = ctx.measureText(tagTxt).width;
    ctx.font = `500 18px ${UI_FONT}`;
    const srcW = ctx.measureText(wakeSrc.title).width;
    ctx.font = `600 18px ${UI_FONT}`;
    const destW = ctx.measureText(destApp.title).width;
    const capsuleW = Math.min(spInnerW, Math.round(18 + tagW + 14 + srcW + 12 + 24 + destW + 20));

    roundRectPath(ctx, spX, flowY, capsuleW, 44, 10);
    ctx.fillStyle = 'rgba(255,255,255,0.038)';
    ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.095)';
    ctx.lineWidth = 1.5;
    ctx.stroke();

    ctx.textBaseline = 'middle';
    const midFY = flowY + 22;
    ctx.fillStyle = '#7C7C8C';
    ctx.font = `500 14px ${MONO_FONT}`;
    ctx.fillText(tagTxt, spX + 18, midFY);
    const afterTagX = spX + 18 + tagW + 14;

    ctx.fillStyle = '#C8C8D4';
    ctx.font = `500 18px ${UI_FONT}`;
    ctx.fillText(wakeSrc.title, afterTagX, midFY);
    const arrowX = afterTagX + srcW + 12;

    ctx.fillStyle = CORAL;
    ctx.font = `600 18px ${UI_FONT}`;
    ctx.fillText('→', arrowX, midFY);

    ctx.fillStyle = '#FFFFFF';
    ctx.font = `600 18px ${UI_FONT}`;
    drawTruncatedText(ctx, destApp.title, arrowX + 26, midFY, spX + capsuleW - (arrowX + 36));
    ctx.textBaseline = 'top';
  }

  // Archetype section
  const archY = by + 532;
  ctx.fillStyle = CORAL;
  ctx.fillRect(spX, archY, 44, 3);

  const archetype = deriveArchetype(report, zh);
  ctx.fillStyle = '#8C8C9B';
  ctx.font = `500 16px ${MONO_FONT}`;
  ctx.fillText(archetype.eyebrow, spX, archY + 26);

  ctx.fillStyle = '#F6F6FA';
  ctx.font = `600 46px ${UI_FONT}`;
  ctx.fillText(archetype.title, spX, archY + 56);

  ctx.fillStyle = '#9C9CAA';
  ctx.font = `400 22px ${UI_FONT}`;
  drawWrappedText(ctx, archetype.description, spX, archY + 122, spInnerW, 33, 3);

  // Spine Footer
  const footY = by + bh - 108;
  ctx.strokeStyle = HAIRLINE;
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.moveTo(spX, footY);
  ctx.lineTo(bx + spineW - spPad, footY);
  ctx.stroke();

  ctx.fillStyle = '#757584';
  ctx.font = `500 16px ${MONO_FONT}`;
  ctx.fillText(zh ? '首次使用' : 'FIRST USED', spX, footY + 24);
  ctx.fillStyle = '#DCDCE6';
  ctx.textAlign = 'right';
  ctx.fillText(formatFirstUsedDate(report.first_used_date, zh), bx + spineW - spPad, footY + 24);
  ctx.textAlign = 'left';

  ctx.fillStyle = 'rgba(255,255,255,0.34)';
  ctx.font = `500 14px ${MONO_FONT}`;
  ctx.fillText("AT ONE'S BECK AND CALL", spX, footY + 60);
  ctx.restore();

  // Vertical hairline separating spine and stage
  ctx.strokeStyle = HAIRLINE;
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.moveTo(stageX, by);
  ctx.lineTo(stageX, by + bh);
  ctx.stroke();

  // === RIGHT STAGE — 3 TIERS ===
  const tier1H = Math.round(bh * 0.38);
  const tier2H = Math.round(bh * 0.39);
  const tier3H = bh - tier1H - tier2H;

  const t1Y = by;
  const t2Y = by + tier1H;
  const t3Y = t2Y + tier2H;

  // Horizontal hairlines between tiers
  ctx.strokeStyle = HAIRLINE;
  ctx.lineWidth = 1.5;
  for (const y of [t2Y, t3Y]) {
    ctx.beginPath();
    ctx.moveTo(stageX, y);
    ctx.lineTo(bx + bw, y);
    ctx.stroke();
  }

  // --- TIER 1: Top Application Spotlight (Left 48%) + Most Launched (Right 52%) ---
  const t1Split = stageX + Math.round(stageW * 0.46);
  ctx.beginPath();
  ctx.moveTo(t1Split, t1Y);
  ctx.lineTo(t1Split, t2Y);
  ctx.stroke();

  // Preload top 5 app icons
  const topApps = report.top_apps.slice(0, 5);
  const loadedIcons = await Promise.all(
    topApps.map((app) => (app.icon_data_uri ? loadImage(app.icon_data_uri) : Promise.resolve(null))),
  );

  // T1 Left: #1 App Spotlight
  const p = 44;
  const topApp = topApps[0];
  const topShare = topApp
    ? Math.min(100, Math.round((topApp.count / Math.max(1, report.apps_launched)) * 100))
    : 0;

  // Subtle ambient coral glow behind spotlight
  const spotGlow = ctx.createRadialGradient(
    stageX + 120,
    t1Y + tier1H * 0.62,
    10,
    stageX + 120,
    t1Y + tier1H * 0.62,
    240,
  );
  spotGlow.addColorStop(0, 'rgba(250, 74, 82, 0.14)');
  spotGlow.addColorStop(1, 'rgba(10, 10, 14, 0)');
  ctx.fillStyle = spotGlow;
  ctx.fillRect(stageX, t1Y, t1Split - stageX, tier1H);

  ctx.fillStyle = '#8C8C9B';
  ctx.font = `500 16px ${MONO_FONT}`;
  ctx.textBaseline = 'top';
  ctx.fillText(zh ? '年度最常启动' : 'TOP APPLICATION', stageX + p, t1Y + 34);

  if (topApp) {
    const chipText = `#1 · ${topShare}%`;
    ctx.font = `500 16px ${MONO_FONT}`;
    const cw = ctx.measureText(chipText).width + 22;
    roundRectPath(ctx, t1Split - p - cw, t1Y + 28, cw, 28, 14);
    ctx.fillStyle = 'rgba(250, 74, 82, 0.16)';
    ctx.fill();
    ctx.fillStyle = '#FF7E84';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(chipText, t1Split - p - cw / 2, t1Y + 42);
    ctx.textAlign = 'left';
    ctx.textBaseline = 'top';
  }

  // App Plinth
  const plinthSize = 112;
  const plinthX = stageX + p;
  const plinthY = t1Y + 86;
  roundRectPath(ctx, plinthX, plinthY, plinthSize, plinthSize, 24);
  ctx.fillStyle = 'rgba(255,255,255,0.04)';
  ctx.fill();
  ctx.strokeStyle = 'rgba(255,255,255,0.12)';
  ctx.lineWidth = 1.5;
  ctx.stroke();

  if (loadedIcons[0]) {
    ctx.save();
    roundRectPath(ctx, plinthX + 11, plinthY + 11, plinthSize - 22, plinthSize - 22, 18);
    ctx.clip();
    ctx.drawImage(loadedIcons[0], plinthX + 11, plinthY + 11, plinthSize - 22, plinthSize - 22);
    ctx.restore();
  } else {
    ctx.fillStyle = '#E8E8F0';
    ctx.font = `600 46px ${UI_FONT}`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(
      (topApp?.title ?? 'B').slice(0, 1).toUpperCase(),
      plinthX + plinthSize / 2,
      plinthY + plinthSize / 2,
    );
    ctx.textAlign = 'left';
    ctx.textBaseline = 'top';
  }

  const metaX = plinthX + plinthSize + 26;
  const metaMaxW = t1Split - p - metaX;
  ctx.fillStyle = '#FFFFFF';
  ctx.font = `600 36px ${UI_FONT}`;
  drawTruncatedText(ctx, topApp?.title ?? (zh ? '暂无记录' : 'No launches yet'), metaX, plinthY + 18, metaMaxW);

  ctx.fillStyle = '#9C9CAA';
  ctx.font = `400 21px ${UI_FONT}`;
  const topCountText = topApp
    ? zh
      ? `${formatNumber(topApp.count)} 次启动`
      : `${formatNumber(topApp.count)} launches`
    : zh
      ? '等待首次启动'
      : 'Waiting for data';
  ctx.fillText(topCountText, metaX, plinthY + 66);

  // Top Shortcuts micro-strip inside T1 Left
  const topShortcuts = (report.top_shortcuts ?? []).slice(0, 3);
  if (topShortcuts.length > 0) {
    const scLineY = t2Y - 72;
    ctx.strokeStyle = 'rgba(255,255,255,0.065)';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(stageX + p, scLineY);
    ctx.lineTo(t1Split - p, scLineY);
    ctx.stroke();

    const scMidY = scLineY + 34;
    ctx.textBaseline = 'middle';
    ctx.fillStyle = '#767684';
    ctx.font = `500 14px ${MONO_FONT}`;
    const kLbl = zh ? '常用键' : 'KEYS';
    ctx.fillText(kLbl, stageX + p, scMidY);

    let curX = stageX + p + ctx.measureText(kLbl).width + 18;
    const KBD_FONT = '-apple-system, BlinkMacSystemFont, "SF Pro Text", "PingFang SC", sans-serif';
    topShortcuts.forEach((sc, idx) => {
      ctx.font = `500 16px ${KBD_FONT}`;
      const kw = ctx.measureText(sc.id).width + 20;
      if (curX + kw + 64 > t1Split - p) return;
      roundRectPath(ctx, curX, scMidY - 15, kw, 30, 7);
      ctx.fillStyle = idx === 0 ? 'rgba(250, 74, 82, 0.14)' : 'rgba(255,255,255,0.07)';
      ctx.fill();
      ctx.strokeStyle = idx === 0 ? 'rgba(250, 74, 82, 0.36)' : 'rgba(255,255,255,0.14)';
      ctx.lineWidth = 1;
      ctx.stroke();

      ctx.fillStyle = idx === 0 ? '#FFECEE' : '#F2F2F7';
      ctx.textAlign = 'center';
      ctx.fillText(sc.id, curX + kw / 2, scMidY);
      ctx.textAlign = 'left';

      ctx.fillStyle = '#9C9CAA';
      ctx.font = `500 16px ${MONO_FONT}`;
      const cntTxt = formatNumber(sc.count);
      ctx.fillText(cntTxt, curX + kw + 8, scMidY);
      curX += kw + 8 + ctx.measureText(cntTxt).width + 20;
    });
    ctx.textBaseline = 'top';
  }

  // T1 Right: Runners-up #2-#5
  const rX = t1Split + p;
  const rW = bx + bw - p - rX;
  ctx.fillStyle = '#8C8C9B';
  ctx.font = `500 16px ${MONO_FONT}`;
  ctx.fillText(zh ? '高频应用榜' : 'MOST LAUNCHED', rX, t1Y + 34);
  ctx.textAlign = 'right';
  ctx.fillStyle = '#757584';
  ctx.fillText(zh ? `共 ${report.unique_apps_used} 款` : `${report.unique_apps_used} UNIQUE`, rX + rW, t1Y + 34);
  ctx.textAlign = 'left';

  const runners = topApps.slice(1, 5);
  const maxRunner = Math.max(1, ...runners.map((r) => r.count));
  const rowStartY = t1Y + 86;
  const rowStep = 66;
  runners.forEach((app, idx) => {
    const ry = rowStartY + idx * rowStep;
    const midY = ry + 20;

    ctx.fillStyle = '#6C6C7A';
    ctx.font = `500 17px ${MONO_FONT}`;
    ctx.textBaseline = 'middle';
    ctx.fillText(`0${idx + 2}`, rX, midY);

    const ic = loadedIcons[idx + 1];
    const icX = rX + 38;
    if (ic) {
      ctx.save();
      roundRectPath(ctx, icX, midY - 16, 32, 32, 7);
      ctx.clip();
      ctx.drawImage(ic, icX, midY - 16, 32, 32);
      ctx.restore();
    } else {
      roundRectPath(ctx, icX, midY - 16, 32, 32, 7);
      ctx.fillStyle = 'rgba(255,255,255,0.08)';
      ctx.fill();
      ctx.fillStyle = '#D4D4DE';
      ctx.font = `600 15px ${UI_FONT}`;
      ctx.textAlign = 'center';
      ctx.fillText(app.title.slice(0, 1).toUpperCase(), icX + 16, midY);
      ctx.textAlign = 'left';
    }

    ctx.fillStyle = '#EAEAF2';
    ctx.font = `500 22px ${UI_FONT}`;
    drawTruncatedText(ctx, app.title, icX + 46, midY, 210);

    // Proportional hairline bar
    const barX = rX + rW - 266;
    const barW = 186;
    const barH = 7;
    roundRectPath(ctx, barX, midY - barH / 2, barW, barH, 3.5);
    ctx.fillStyle = 'rgba(255,255,255,0.075)';
    ctx.fill();
    const fillW = Math.max(8, Math.round((app.count / maxRunner) * barW));
    roundRectPath(ctx, barX, midY - barH / 2, fillW, barH, 3.5);
    if (idx === 0) {
      const g = ctx.createLinearGradient(barX, 0, barX + fillW, 0);
      g.addColorStop(0, '#D82B38');
      g.addColorStop(1, '#FF6970');
      ctx.fillStyle = g;
    } else {
      ctx.fillStyle = 'rgba(255,255,255,0.44)';
    }
    ctx.fill();

    ctx.fillStyle = '#A8A8B6';
    ctx.font = `500 18px ${MONO_FONT}`;
    ctx.textAlign = 'right';
    ctx.fillText(formatNumber(app.count), rX + rW, midY);
    ctx.textAlign = 'left';
    ctx.textBaseline = 'top';
  });

  // --- TIER 2: 24h Circadian Rhythm (Left 58%) + 7d Weekly Pulse (Right 42%) ---
  const t2Split = stageX + Math.round(stageW * 0.58);
  ctx.strokeStyle = HAIRLINE;
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.moveTo(t2Split, t2Y);
  ctx.lineTo(t2Split, t3Y);
  ctx.stroke();

  // T2 Left: 24h Circadian
  const cX = stageX + p;
  const cW = t2Split - p - cX;
  ctx.fillStyle = '#8C8C9B';
  ctx.font = `500 16px ${MONO_FONT}`;
  ctx.fillText(zh ? '24 小时活跃节律' : 'CIRCADIAN RHYTHM', cX, t2Y + 34);

  const peakHText = formatHour12(report.peak_hour, zh);
  const peakLabel = zh ? `峰值 ${peakHText}` : `PEAK ${peakHText.toUpperCase()}`;
  ctx.textAlign = 'right';
  ctx.fillStyle = '#F2F2F7';
  ctx.fillText(peakLabel, cX + cW, t2Y + 34);
  const plW = ctx.measureText(peakLabel).width;
  ctx.beginPath();
  ctx.arc(cX + cW - plW - 14, t2Y + 42, 4.5, 0, Math.PI * 2);
  ctx.fillStyle = CORAL;
  ctx.fill();

  const lateNight = report.late_night_events ?? 0;
  if (lateNight > 0) {
    const nightTxt = zh ? `深夜 ${formatNumber(lateNight)}` : `${formatNumber(lateNight)} LATE-NIGHT`;
    ctx.fillStyle = '#7E7E8E';
    ctx.font = `500 15px ${MONO_FONT}`;
    ctx.fillText(nightTxt, cX + cW - plW - 34, t2Y + 35);
  }
  ctx.textAlign = 'left';

  const hourly = Array.from({ length: 24 }, (_, h) => report.hourly_distribution[h] ?? 0);
  const maxHour = Math.max(1, ...hourly);
  const chartTop = t2Y + 94;
  const chartH = tier2H - 172;
  const colGap = 10;
  const colW = (cW - colGap * 23) / 24;

  // Baseline guide
  ctx.strokeStyle = 'rgba(255,255,255,0.07)';
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(cX, chartTop + chartH);
  ctx.lineTo(cX + cW, chartTop + chartH);
  ctx.stroke();

  hourly.forEach((cnt, h) => {
    const isPeak = h === report.peak_hour && cnt > 0;
    const bhBar = cnt === 0 ? 6 : Math.max(18, Math.round((cnt / maxHour) * chartH));
    const bxBar = cX + h * (colW + colGap);
    const byBar = chartTop + chartH - bhBar;

    if (isPeak) {
      ctx.save();
      ctx.shadowColor = 'rgba(250, 74, 82, 0.55)';
      ctx.shadowBlur = 18;
      roundRectPath(ctx, bxBar, byBar, colW, bhBar, 4);
      ctx.fillStyle = CORAL;
      ctx.fill();
      ctx.restore();
    } else {
      roundRectPath(ctx, bxBar, byBar, colW, bhBar, 4);
      ctx.fillStyle = cnt === 0 ? 'rgba(255,255,255,0.08)' : `rgba(255,255,255,${(0.18 + (cnt / maxHour) * 0.42).toFixed(2)})`;
      ctx.fill();
    }
  });

  // Axis ticks
  const axisY = chartTop + chartH + 18;
  ctx.fillStyle = '#6E6E7C';
  ctx.font = `500 15px ${MONO_FONT}`;
  const ticks: Array<[number, string]> = [
    [0, '00'],
    [6, '06'],
    [12, '12'],
    [18, '18'],
    [23, '23'],
  ];
  ticks.forEach(([idx, lbl]) => {
    const tx = cX + idx * (colW + colGap) + colW / 2;
    ctx.textAlign = idx === 0 ? 'left' : idx === 23 ? 'right' : 'center';
    ctx.fillText(lbl, idx === 0 ? cX : idx === 23 ? cX + cW : tx, axisY);
  });
  ctx.textAlign = 'left';

  // T2 Right: 7d Weekly Pulse + 12m strip
  const wX = t2Split + p;
  const wW = bx + bw - p - wX;
  ctx.fillStyle = '#8C8C9B';
  ctx.font = `500 16px ${MONO_FONT}`;
  ctx.fillText(zh ? '每周节奏' : 'WEEKLY PULSE', wX, t2Y + 34);

  const busDay = zh ? getWeekdayName(report.busiest_weekday, true) : getWeekdayName(report.busiest_weekday, false).toUpperCase();
  ctx.textAlign = 'right';
  ctx.fillStyle = '#F2F2F7';
  ctx.fillText(busDay, wX + wW, t2Y + 34);
  const bdW = ctx.measureText(busDay).width;
  ctx.beginPath();
  ctx.arc(wX + wW - bdW - 14, t2Y + 42, 4.5, 0, Math.PI * 2);
  ctx.fillStyle = CORAL;
  ctx.fill();
  ctx.textAlign = 'left';

  const weekly = Array.from({ length: 7 }, (_, d) => report.weekday_distribution[d] ?? 0);
  const maxWeek = Math.max(1, ...weekly);
  const wChartTop = t2Y + 94;
  const wChartH = tier2H - 224;
  const wColSlot = wW / 7;
  const wBarW = 24;
  const dayLabels = zh ? WEEKDAY_SHORT_ZH : WEEKDAY_SHORT_EN;

  weekly.forEach((cnt, idx) => {
    const isPeak = idx === report.busiest_weekday && cnt > 0;
    const hBar = cnt === 0 ? 8 : Math.max(20, Math.round((cnt / maxWeek) * wChartH));
    const cxCol = wX + idx * wColSlot + wColSlot / 2;
    const xBar = cxCol - wBarW / 2;
    const yBar = wChartTop + wChartH - hBar;

    // Track
    roundRectPath(ctx, xBar, wChartTop, wBarW, wChartH, 5);
    ctx.fillStyle = 'rgba(255,255,255,0.035)';
    ctx.fill();

    // Bar
    ctx.save();
    if (isPeak) {
      ctx.shadowColor = 'rgba(250, 74, 82, 0.5)';
      ctx.shadowBlur = 16;
    }
    roundRectPath(ctx, xBar, yBar, wBarW, hBar, 5);
    ctx.fillStyle = isPeak
      ? CORAL
      : cnt === 0
        ? 'rgba(255,255,255,0.08)'
        : `rgba(255,255,255,${(0.18 + (cnt / maxWeek) * 0.36).toFixed(2)})`;
    ctx.fill();
    ctx.restore();

    ctx.fillStyle = isPeak ? '#FFFFFF' : '#7A7A88';
    ctx.font = `${isPeak ? 600 : 500} 16px ${MONO_FONT}`;
    ctx.textAlign = 'center';
    ctx.fillText(dayLabels[idx], cxCol, wChartTop + wChartH + 14);
  });
  ctx.textAlign = 'left';

  // 12-month micro pulse strip
  const mStripY = t3Y - 48;
  ctx.strokeStyle = 'rgba(255,255,255,0.06)';
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(wX, mStripY - 14);
  ctx.lineTo(wX + wW, mStripY - 14);
  ctx.stroke();

  const busMonth = getMonthName(report.busiest_month, zh);
  const peakDayCaption =
    report.peak_day_date && (report.peak_day_count ?? 0) > 0
      ? zh
        ? `巅峰 · ${formatShortMonthDay(report.peak_day_date, true)} (${formatNumber(report.peak_day_count!)})`
        : `BEST · ${formatShortMonthDay(report.peak_day_date, false).toUpperCase()} (${formatNumber(report.peak_day_count!)})`
      : zh
        ? `最忙月份 · ${busMonth}`
        : `PEAK MONTH · ${busMonth.toUpperCase()}`;
  ctx.fillStyle = '#8C8C9B';
  ctx.font = `500 14px ${MONO_FONT}`;
  ctx.fillText(peakDayCaption, wX, mStripY);

  const byMonth = new Map<number, number>();
  for (const m of report.monthly_activity) {
    if (m.month >= 1 && m.month <= 12) {
      byMonth.set(m.month, (byMonth.get(m.month) ?? 0) + m.wakes + m.actions);
    }
  }
  const mCounts = Array.from({ length: 12 }, (_, i) => byMonth.get(i + 1) ?? 0);
  const maxMonth = Math.max(1, ...mCounts);
  const dotSize = 8;
  const dotGap = 6;
  const dotsTotalW = 12 * dotSize + 11 * dotGap;
  const dotsStartX = wX + wW - dotsTotalW;
  mCounts.forEach((cnt, i) => {
    const isPeak = i + 1 === report.busiest_month && cnt > 0;
    const dx = dotsStartX + i * (dotSize + dotGap);
    ctx.beginPath();
    ctx.arc(dx + dotSize / 2, mStripY + 7, isPeak ? 4.5 : 3.5, 0, Math.PI * 2);
    ctx.fillStyle = isPeak
      ? CORAL
      : cnt > 0
        ? `rgba(255,255,255,${(0.24 + (cnt / maxMonth) * 0.55).toFixed(2)})`
        : 'rgba(255,255,255,0.12)';
    ctx.fill();
  });

  // --- TIER 3: 4-Column Precision Telemetry Ledger ---
  const colCount = 4;
  const ledgerColW = stageW / colCount;
  const paceVal =
    report.actions_per_day >= 100
      ? String(Math.round(report.actions_per_day))
      : report.actions_per_day >= 10
        ? report.actions_per_day.toFixed(1).replace(/\.0$/, '')
        : report.actions_per_day.toFixed(1);

  const avgKeys = (report.avg_query_len ?? 0).toFixed(1).replace(/\.0$/, '');
  const instantPct = Math.round(report.instant_action_pct ?? 0);
  const clipCount = report.clipboard_actions ?? 0;
  const killCount = report.processes_killed ?? 0;
  const uninstCount = report.apps_uninstalled ?? 0;

  const ledgerItems = [
    {
      label: zh ? '平均输入' : 'KEYSTROKES',
      value: `${avgKeys}${zh ? '字' : 'ch'}`,
      sub: zh ? `${instantPct}% 零输入直达` : `${instantPct}% instant hit`,
    },
    {
      label: zh ? '效率工具箱' : 'TOOLKIT',
      value: `${formatNumber(clipCount)}${zh ? '剪贴' : ' clips'}`,
      sub: zh
        ? `${killCount} 杀进程 · ${uninstCount} 卸载`
        : `${killCount} kills · ${uninstCount} uninstalls`,
    },
    {
      label: zh ? '日均操作' : 'DAILY PACE',
      value: `${paceVal}${zh ? '/天' : '/d'}`,
      sub: zh
        ? `${report.active_days} 活跃日 · ${formatNumber(report.apps_launched)} 启动`
        : `${report.active_days}d active · ${formatNumber(report.apps_launched)} apps`,
    },
    {
      label: zh ? '最长连续' : 'BEST STREAK',
      value: `${report.longest_streak_days}${zh ? '天' : 'd'}`,
      sub:
        report.current_streak_days > 0
          ? zh
            ? `当前连续 ${report.current_streak_days} 天`
            : `${report.current_streak_days}d current`
          : zh
            ? '最长使用纪录'
            : 'longest run',
    },
  ];

  ledgerItems.forEach((item, idx) => {
    const lx = stageX + idx * ledgerColW;
    if (idx > 0) {
      ctx.strokeStyle = HAIRLINE;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(lx, t3Y);
      ctx.lineTo(lx, by + bh);
      ctx.stroke();
    }

    ctx.fillStyle = '#8C8C9B';
    ctx.font = `500 15px ${MONO_FONT}`;
    ctx.fillText(item.label, lx + 38, t3Y + 36);

    ctx.fillStyle = '#FFFFFF';
    ctx.font = `600 56px ${UI_FONT}`;
    ctx.fillText(item.value, lx + 38, t3Y + 72);

    ctx.fillStyle = '#8C8C9A';
    ctx.font = `400 19px ${UI_FONT}`;
    ctx.fillText(item.sub, lx + 38, t3Y + 148);
  });

  // Restore monolith clip & draw crisp 1.5px inner rim highlight
  ctx.restore();
  roundRectPath(ctx, bx, by, bw, bh, radius);
  ctx.strokeStyle = 'rgba(255, 255, 255, 0.13)';
  ctx.lineWidth = 2;
  ctx.stroke();

  return canvas.toDataURL('image/png');
}
