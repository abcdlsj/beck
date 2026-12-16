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

const WEEKDAY_CAPS = ['MON', 'TUE', 'WED', 'THU', 'FRI', 'SAT', 'SUN'];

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
  if (zh) return `${y}年${m}月${d}日`;
  const mon = MONTHS_SHORT_EN[Math.max(0, Math.min(11, m - 1))];
  return `${mon} ${d}, ${y}`;
}

export function getMonthName(month1Based: number, zh: boolean): string {
  const idx = Math.max(0, Math.min(11, (month1Based || 1) - 1));
  return zh ? MONTHS_ZH[idx] : MONTHS_EN[idx];
}

export function getWeekdayName(weekday0Mon: number, zh: boolean): string {
  const idx = Math.max(0, Math.min(6, weekday0Mon || 0));
  return zh ? WEEKDAYS_ZH[idx] : WEEKDAYS_EN[idx];
}

export function getWeekdayKeycaps(weekday0Mon: number): [string, string, string] {
  const idx = Math.max(0, Math.min(6, weekday0Mon || 0));
  const code = WEEKDAY_CAPS[idx];
  return [code[0], code[1], code[2]];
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
        "It's safe to say that you build the world around you. For this, you rely on sharp tools that keep you locked into flow.",
      ],
      zh: [
        '极客构建者',
        '你习惯用最趁手的工具构建世界。从终端到编辑器，每一次唤起都直奔心流。',
      ],
    },
    clipboard: {
      en: [
        'Clipboard Ninja',
        'Nothing slips past your clipboard. You move snippets, links, and ideas across apps at the speed of thought.',
      ],
      zh: [
        '剪贴板大师',
        '剪贴板是你的第二大脑。文字、代码与灵感在你指尖无缝流转，从不遗失。',
      ],
    },
    architect: {
      en: [
        'Flow Architect',
        'Consistency is your superpower. Every shortcut and quick launch compounds into an effortless daily rhythm.',
      ],
      zh: [
        '节奏建筑师',
        '克制而稳定的日常节奏，让每一次快捷键唤起都沉淀为顺滑的肌肉记忆。',
      ],
    },
    speedrunner: {
      en: [
        'Speedrunner',
        "You never hunt through menus or docks. One keystroke, instant intent, straight to what matters.",
      ],
      zh: [
        '极速键盘流',
        '从不在菜单与程序坞中翻找。一键唤起，意图直达，把时间留给真正重要的事。',
      ],
    },
    explorer: {
      en: [
        'Explorer',
        'Your command palette journey has just begun. Every app and command you invoke shapes a faster workflow.',
      ],
      zh: [
        '效率探索者',
        '你的命令面板之旅刚刚启程。每一次唤起与执行，都在重塑更顺手的工作流。',
      ],
    },
  };

  const [title, description] = zh ? copy[id].zh : copy[id].en;
  return {
    id,
    title,
    description,
    eyebrow: zh ? '使用画像' : 'APP TRENDS',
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

function drawCrimsonRibbonBackdrop(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
) {
  ctx.save();
  ctx.beginPath();
  ctx.rect(x, y, w, h);
  ctx.clip();

  // Deep obsidian crimson base
  ctx.fillStyle = '#060102';
  ctx.fillRect(x, y, w, h);

  // Sculptural folded crimson metallic satin ribbons with razor-sharp shadow valleys
  const diagGrad = ctx.createLinearGradient(x, y + h, x + w, y);
  diagGrad.addColorStop(0.0, '#050102');
  diagGrad.addColorStop(0.18, '#090203');
  diagGrad.addColorStop(0.24, '#220407');
  diagGrad.addColorStop(0.32, '#9D121B');
  diagGrad.addColorStop(0.37, '#F24344');
  diagGrad.addColorStop(0.382, '#FF8078');
  diagGrad.addColorStop(0.392, '#0B0203');
  diagGrad.addColorStop(0.45, '#050102');
  diagGrad.addColorStop(0.47, '#2A0408');
  diagGrad.addColorStop(0.55, '#C61923');
  diagGrad.addColorStop(0.605, '#FF5D56');
  diagGrad.addColorStop(0.616, '#FF9890');
  diagGrad.addColorStop(0.628, '#0E0204');
  diagGrad.addColorStop(0.68, '#060102');
  diagGrad.addColorStop(0.71, '#34060B');
  diagGrad.addColorStop(0.80, '#B21620');
  diagGrad.addColorStop(0.85, '#EF4546');
  diagGrad.addColorStop(0.865, '#100204');
  diagGrad.addColorStop(1.0, '#050102');
  ctx.fillStyle = diagGrad;
  ctx.fillRect(x, y, w, h);

  // Subtle fine metallic silk grain
  const grainCanvas = document.createElement('canvas');
  grainCanvas.width = 96;
  grainCanvas.height = 96;
  const gctx = grainCanvas.getContext('2d');
  if (gctx) {
    const img = gctx.createImageData(96, 96);
    for (let i = 0; i < img.data.length; i += 4) {
      const v = ((i * 2654435761) >>> 24) & 0xff;
      img.data[i] = v;
      img.data[i + 1] = v;
      img.data[i + 2] = v;
      img.data[i + 3] = 24;
    }
    gctx.putImageData(img, 0, 0);
    const pat = ctx.createPattern(grainCanvas, 'repeat');
    if (pat) {
      ctx.globalCompositeOperation = 'overlay';
      ctx.fillStyle = pat;
      ctx.fillRect(x, y, w, h);
    }
  }

  ctx.restore();
}

function drawBeckEmblem(ctx: CanvasRenderingContext2D, cx: number, cy: number, size: number) {
  ctx.save();
  ctx.translate(cx, cy);
  const s = size / 64;
  ctx.scale(s, s);
  ctx.fillStyle = '#FFFFFF';
  ctx.shadowColor = 'rgba(0, 0, 0, 0.45)';
  ctx.shadowBlur = 18;
  ctx.shadowOffsetY = 6;

  // Short left tick of Beck's geometric checkmark
  ctx.save();
  ctx.translate(-14, 7);
  ctx.rotate((-42 * Math.PI) / 180);
  roundRectPath(ctx, -6.5, -13, 13, 24, 4.5);
  ctx.fill();
  ctx.restore();

  // Tall right stroke
  ctx.save();
  ctx.translate(3, 6);
  ctx.rotate((35 * Math.PI) / 180);
  roundRectPath(ctx, -6.5, -24, 13, 46, 4.5);
  ctx.fill();
  ctx.restore();

  // Signature floating dot top-right
  ctx.beginPath();
  ctx.arc(21, -20, 7.2, 0, Math.PI * 2);
  ctx.fill();

  ctx.restore();
}

/**
 * Renders a 2x Retina (2400 × 1400) shareable PNG of Beck Wrapped directly on an offscreen
 * HTML5 Canvas — zero CORS taint, pixel-crisp typography, identical bento structure to the UI.
 */
export async function renderWrappedPosterPng(
  report: UsageStatsReport,
  zh: boolean,
): Promise<string> {
  const W = 2400;
  const H = 1400;
  const canvas = document.createElement('canvas');
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('Canvas 2D context unavailable');

  const uiFont =
    '"Space Grotesk", -apple-system, BlinkMacSystemFont, "PingFang SC", "Helvetica Neue", sans-serif';

  // 1. Outer satin crimson ribbon frame
  drawCrimsonRibbonBackdrop(ctx, 0, 0, W, H);

  // Subtle vignette over outer canvas
  const outerVig = ctx.createRadialGradient(W * 0.5, H * 0.5, W * 0.25, W * 0.5, H * 0.5, W * 0.68);
  outerVig.addColorStop(0, 'rgba(0,0,0,0.08)');
  outerVig.addColorStop(1, 'rgba(0,0,0,0.62)');
  ctx.fillStyle = outerVig;
  ctx.fillRect(0, 0, W, H);

  // 2. Main bento board frame
  const padX = 104;
  const padY = 96;
  const bx = padX;
  const by = padY;
  const bw = W - padX * 2;
  const bh = H - padY * 2;

  ctx.save();
  ctx.shadowColor = 'rgba(0, 0, 0, 0.72)';
  ctx.shadowBlur = 72;
  ctx.shadowOffsetY = 24;
  roundRectPath(ctx, bx, by, bw, bh, 28);
  ctx.fillStyle = '#09090B';
  ctx.fill();
  ctx.restore();

  ctx.save();
  roundRectPath(ctx, bx, by, bw, bh, 28);
  ctx.clip();

  // Grid geometry: 6 equal columns, 4 virtual rows (Row1=26%, Row2=25%, Row3=24%, Row4=25%)
  const colW = bw / 6;
  const r1 = Math.round(bh * 0.255);
  const r2 = Math.round(bh * 0.245);
  const r3 = Math.round(bh * 0.245);
  const r4 = bh - r1 - r2 - r3;

  const y0 = by;
  const y1 = y0 + r1;
  const y2 = y1 + r2;
  const y3 = y2 + r3;

  const drawCellSurface = (
    x: number,
    y: number,
    w: number,
    h: number,
    glowColor = 'rgba(255,255,255,0.03)',
  ) => {
    ctx.save();
    ctx.fillStyle = '#0B0B0E';
    ctx.fillRect(x, y, w, h);
    const g = ctx.createRadialGradient(x + w * 0.5, y + h * 0.25, 10, x + w * 0.5, y + h * 0.25, Math.max(w, h) * 0.85);
    g.addColorStop(0, glowColor);
    g.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = g;
    ctx.fillRect(x, y, w, h);
    ctx.restore();
  };

  // Preload top app icons
  const topApps = report.top_apps.slice(0, 4);
  const loadedIcons = await Promise.all(
    topApps.map((a) => (a.icon_data_uri ? loadImage(a.icon_data_uri) : Promise.resolve(null))),
  );

  // --- CELL 1: FIRST USED (Col 0-1, Row 0-1) ---
  drawCellSurface(bx, y0, colW * 2, r1 + r2, 'rgba(217, 38, 46, 0.08)');
  // Stylized obsidian folder + ember particles
  {
    const fx = bx + colW - 110;
    const fy = y0 + 135;
    // Ember dots
    for (let i = 0; i < 24; i++) {
      const px = fx + 15 + ((i * 37) % 190);
      const py = fy - 14 - ((i * 29) % 105);
      const pr = (i % 3) + 1.2;
      ctx.fillStyle = i % 2 === 0 ? 'rgba(244, 92, 86, 0.55)' : 'rgba(255, 190, 170, 0.35)';
      ctx.beginPath();
      ctx.arc(px, py, pr, 0, Math.PI * 2);
      ctx.fill();
    }
    // Folder back tab
    roundRectPath(ctx, fx, fy - 18, 92, 34, 10);
    ctx.fillStyle = '#18181D';
    ctx.fill();
    // Folder body
    const fGrad = ctx.createLinearGradient(fx, fy, fx, fy + 148);
    fGrad.addColorStop(0, '#222228');
    fGrad.addColorStop(1, '#101014');
    roundRectPath(ctx, fx, fy, 220, 148, 18);
    ctx.fillStyle = fGrad;
    ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.12)';
    ctx.lineWidth = 2;
    ctx.stroke();
    // Subtle crimson rim glow inside folder
    const rim = ctx.createLinearGradient(fx, fy, fx + 220, fy);
    rim.addColorStop(0, 'rgba(229, 57, 53, 0)');
    rim.addColorStop(0.5, 'rgba(229, 57, 53, 0.55)');
    rim.addColorStop(1, 'rgba(229, 57, 53, 0)');
    ctx.fillStyle = rim;
    ctx.fillRect(fx + 14, fy + 2, 192, 3);
    // Faint embossed Beck emblem on folder
    ctx.save();
    ctx.globalAlpha = 0.22;
    drawBeckEmblem(ctx, fx + 110, fy + 76, 54);
    ctx.restore();
  }
  ctx.fillStyle = 'rgba(255,255,255,0.46)';
  ctx.font = `600 20px ${uiFont}`;
  ctx.fillText(zh ? '初次使用' : 'FIRST USED', bx + 42, y0 + r1 + r2 - 118);
  ctx.fillStyle = '#FFFFFF';
  ctx.font = `700 48px ${uiFont}`;
  ctx.fillText(formatFirstUsedDate(report.first_used_date, zh), bx + 42, y0 + r1 + r2 - 64);
  ctx.fillStyle = 'rgba(255,255,255,0.55)';
  ctx.font = `400 24px ${uiFont}`;
  ctx.fillText(
    zh
      ? `你已与 Beck 相伴 ${formatNumber(report.days_since_install)} 天`
      : `You started using Beck ${formatNumber(report.days_since_install)} days ago.`,
    bx + 42,
    y0 + r1 + r2 - 26,
  );

  // --- CELL 2: TIMES OPENED (Col 2, Row 0) ---
  drawCellSurface(bx + colW * 2, y0, colW, r1);
  {
    const ix = bx + colW * 2 + 40;
    const iy = y0 + 38;
    roundRectPath(ctx, ix, iy, 82, 82, 20);
    const bg = ctx.createLinearGradient(ix, iy, ix + 82, iy + 82);
    bg.addColorStop(0, '#E23B3E');
    bg.addColorStop(1, '#99121B');
    ctx.fillStyle = bg;
    ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.22)';
    ctx.lineWidth = 2;
    ctx.stroke();
    drawBeckEmblem(ctx, ix + 41, iy + 41, 44);
  }
  ctx.fillStyle = '#FFFFFF';
  ctx.font = `700 50px ${uiFont}`;
  ctx.fillText(formatNumber(report.total_wakes), bx + colW * 2 + 40, y0 + r1 - 74);
  ctx.fillStyle = 'rgba(255,255,255,0.52)';
  ctx.font = `400 24px ${uiFont}`;
  ctx.fillText(zh ? '唤起次数' : 'Times opened', bx + colW * 2 + 40, y0 + r1 - 34);

  // --- CELL 3: COMMANDS RUN (Col 3, Row 0) ---
  drawCellSurface(bx + colW * 3, y0, colW, r1);
  {
    const cx = bx + colW * 3 + colW * 0.5;
    const cy = y0 + 82;
    const tiles = [
      { dx: -90, dy: -36, a: 0.35 },
      { dx: 0, dy: -46, a: 0.55 },
      { dx: 92, dy: -32, a: 0.35 },
      { dx: -12, dy: 28, a: 0.72 },
    ];
    for (const tile of tiles) {
      ctx.save();
      ctx.globalAlpha = tile.a;
      roundRectPath(ctx, cx + tile.dx - 28, cy + tile.dy - 28, 56, 56, 14);
      ctx.fillStyle = '#191920';
      ctx.fill();
      ctx.strokeStyle = 'rgba(255,255,255,0.16)';
      ctx.lineWidth = 2;
      ctx.stroke();
      ctx.restore();
    }
  }
  ctx.fillStyle = '#FFFFFF';
  ctx.font = `700 50px ${uiFont}`;
  ctx.fillText(formatNumber(report.commands_run), bx + colW * 3 + 40, y0 + r1 - 74);
  ctx.fillStyle = 'rgba(255,255,255,0.52)';
  ctx.font = `400 24px ${uiFont}`;
  ctx.fillText(zh ? '执行命令' : 'Commands run', bx + colW * 3 + 40, y0 + r1 - 34);

  // --- CELL 4: APPS LAUNCHED (Col 4, Row 0) ---
  drawCellSurface(bx + colW * 4, y0, colW, r1);
  {
    const sx = bx + colW * 4 + 34;
    const sy = y0 + 38;
    roundRectPath(ctx, sx, sy, colW - 68, 66, 16);
    ctx.fillStyle = '#141419';
    ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.12)';
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.fillStyle = 'rgba(255,255,255,0.34)';
    ctx.font = `400 22px ${uiFont}`;
    ctx.fillText(zh ? '搜索应用与命令…' : 'Search for apps…', sx + 22, sy + 41);
  }
  ctx.fillStyle = '#FFFFFF';
  ctx.font = `700 50px ${uiFont}`;
  ctx.fillText(formatNumber(report.apps_launched), bx + colW * 4 + 40, y0 + r1 - 74);
  ctx.fillStyle = 'rgba(255,255,255,0.52)';
  ctx.font = `400 24px ${uiFont}`;
  ctx.fillText(zh ? '启动应用' : 'Apps launched', bx + colW * 4 + 40, y0 + r1 - 34);

  // --- CELL 5: MOST ACTIVE HOUR (Col 5, Row 0) ---
  drawCellSurface(bx + colW * 5, y0, colW, r1);
  {
    const clkX = bx + colW * 5 + colW * 0.56;
    const clkY = y0 + 96;
    const rad = 112;
    ctx.save();
    ctx.beginPath();
    ctx.rect(bx + colW * 5, y0, colW, r1);
    ctx.clip();
    const cg = ctx.createRadialGradient(clkX, clkY, 10, clkX, clkY, rad);
    cg.addColorStop(0, '#222229');
    cg.addColorStop(1, '#0E0E12');
    ctx.beginPath();
    ctx.arc(clkX, clkY, rad, 0, Math.PI * 2);
    ctx.fillStyle = cg;
    ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.14)';
    ctx.lineWidth = 2;
    ctx.stroke();
    // Hour ticks
    for (let i = 0; i < 12; i++) {
      const ang = (i * Math.PI) / 6;
      ctx.strokeStyle = i % 3 === 0 ? 'rgba(255,255,255,0.45)' : 'rgba(255,255,255,0.16)';
      ctx.lineWidth = i % 3 === 0 ? 3 : 1.8;
      ctx.beginPath();
      ctx.moveTo(clkX + Math.cos(ang) * (rad - 18), clkY + Math.sin(ang) * (rad - 18));
      ctx.lineTo(clkX + Math.cos(ang) * (rad - 7), clkY + Math.sin(ang) * (rad - 7));
      ctx.stroke();
    }
    // Peak hour hand
    const hrAng = (((report.peak_hour % 12) / 12) * Math.PI * 2) - Math.PI / 2;
    ctx.strokeStyle = '#FFFFFF';
    ctx.lineWidth = 5;
    ctx.lineCap = 'round';
    ctx.beginPath();
    ctx.moveTo(clkX, clkY);
    ctx.lineTo(clkX + Math.cos(hrAng) * (rad * 0.52), clkY + Math.sin(hrAng) * (rad * 0.52));
    ctx.stroke();
    // Minute hand at 12
    ctx.strokeStyle = 'rgba(255,255,255,0.55)';
    ctx.lineWidth = 3;
    ctx.beginPath();
    ctx.moveTo(clkX, clkY);
    ctx.lineTo(clkX, clkY - rad * 0.72);
    ctx.stroke();
    ctx.fillStyle = '#E53935';
    ctx.beginPath();
    ctx.arc(clkX, clkY, 5.5, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
  ctx.fillStyle = '#FFFFFF';
  ctx.font = `700 50px ${uiFont}`;
  ctx.fillText(formatHour12(report.peak_hour, zh), bx + colW * 5 + 40, y0 + r1 - 74);
  ctx.fillStyle = 'rgba(255,255,255,0.52)';
  ctx.font = `400 24px ${uiFont}`;
  ctx.fillText(zh ? '最活跃时段' : 'Most active hour', bx + colW * 5 + 40, y0 + r1 - 34);

  // --- CELL 6: TOP APP (Col 0-1, Row 2) ---
  drawCellSurface(bx, y2, colW * 2, r3, 'rgba(255,255,255,0.04)');
  {
    const topApp = report.top_apps[0];
    ctx.fillStyle = 'rgba(255,255,255,0.46)';
    ctx.font = `600 20px ${uiFont}`;
    ctx.fillText(zh ? '最常用应用' : 'TOP APP', bx + 42, y2 + r3 - 120);
    ctx.fillStyle = '#FFFFFF';
    ctx.font = `700 48px ${uiFont}`;
    ctx.fillText(topApp ? topApp.title : '—', bx + 42, y2 + r3 - 64);
    ctx.fillStyle = 'rgba(255,255,255,0.55)';
    ctx.font = `400 24px ${uiFont}`;
    ctx.fillText(
      topApp
        ? zh
          ? `共启动 ${topApp.title} ${formatNumber(topApp.count)} 次`
          : `You launched ${topApp.title} ${formatNumber(topApp.count)} times.`
        : zh
          ? '暂未记录应用启动'
          : 'Launch apps via Beck to see your #1.',
      bx + 42,
      y2 + r3 - 26,
    );

    if (loadedIcons[0]) {
      const iconSz = 112;
      const ix = bx + colW * 2 - iconSz - 48;
      const iy = y2 + Math.round((r3 - iconSz) * 0.42);
      ctx.save();
      ctx.shadowColor = 'rgba(0,0,0,0.6)';
      ctx.shadowBlur = 28;
      roundRectPath(ctx, ix, iy, iconSz, iconSz, 24);
      ctx.clip();
      ctx.drawImage(loadedIcons[0], ix, iy, iconSz, iconSz);
      ctx.restore();
    }
  }

  // --- CELL 7: CENTER HERO (Col 2-3, Row 1-2) ---
  {
    const hx = bx + colW * 2;
    const hy = y1;
    const hw = colW * 2;
    const hh = r2 + r3;
    drawCrimsonRibbonBackdrop(ctx, hx, hy, hw, hh);
    // Subtle top/bottom vignette for hero text legibility
    const hv = ctx.createRadialGradient(
      hx + hw * 0.5,
      hy + hh * 0.5,
      40,
      hx + hw * 0.5,
      hy + hh * 0.5,
      hw * 0.72,
    );
    hv.addColorStop(0, 'rgba(0,0,0,0.18)');
    hv.addColorStop(1, 'rgba(0,0,0,0.52)');
    ctx.fillStyle = hv;
    ctx.fillRect(hx, hy, hw, hh);

    drawBeckEmblem(ctx, hx + hw * 0.5, hy + hh * 0.31, 108);

    ctx.textAlign = 'center';
    ctx.fillStyle = '#FFFFFF';
    ctx.font = `700 72px ${uiFont}`;
    ctx.fillText('Beck', hx + hw * 0.5, hy + hh * 0.56);
    ctx.fillStyle = 'rgba(255,255,255,0.92)';
    ctx.font = `600 66px ${uiFont}`;
    ctx.fillText('Wrapped', hx + hw * 0.5, hy + hh * 0.69);

    // Year pill
    const pillLabel = report.year ? String(report.year) : zh ? 'ALL' : 'ALL TIME';
    const pillW = report.year ? 124 : 164;
    const pillH = 44;
    const px = hx + (hw - pillW) * 0.5;
    const py = hy + hh * 0.76;
    roundRectPath(ctx, px, py, pillW, pillH, 22);
    ctx.fillStyle = 'rgba(18, 12, 14, 0.72)';
    ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.22)';
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.fillStyle = 'rgba(255,255,255,0.9)';
    ctx.font = `600 24px ${uiFont}`;
    ctx.fillText(pillLabel, hx + hw * 0.5, py + 30);
    ctx.textAlign = 'left';
  }

  // --- CELL 8: MOST PRODUCTIVE DAY (Col 4-5, Row 1) ---
  drawCellSurface(bx + colW * 4, y1, colW * 2, r2);
  {
    const caps = getWeekdayKeycaps(report.busiest_weekday);
    const gx = bx + colW * 4 + 260;
    const gy = y1 + 30;
    const kSz = 56;
    const kGap = 10;
    for (let row = 0; row < 3; row++) {
      for (let col = 0; col < 7; col++) {
        const kx = gx + col * (kSz + kGap);
        const ky = gy + row * (kSz + kGap);
        const isLit = row === 1 && col >= 2 && col <= 4;
        roundRectPath(ctx, kx, ky, kSz, kSz, 11);
        ctx.fillStyle = isLit ? '#26262E' : 'rgba(255,255,255,0.03)';
        ctx.fill();
        ctx.strokeStyle = isLit ? 'rgba(255,255,255,0.28)' : 'rgba(255,255,255,0.06)';
        ctx.lineWidth = 2;
        ctx.stroke();
        if (isLit) {
          ctx.textAlign = 'center';
          ctx.fillStyle = '#FFFFFF';
          ctx.font = `700 28px ${uiFont}`;
          ctx.fillText(caps[col - 2], kx + kSz * 0.5, ky + 38);
          ctx.textAlign = 'left';
        }
      }
    }
    ctx.fillStyle = '#FFFFFF';
    ctx.font = `700 48px ${uiFont}`;
    ctx.fillText(getWeekdayName(report.busiest_weekday, zh), bx + colW * 4 + 42, y1 + r2 - 74);
    ctx.fillStyle = 'rgba(255,255,255,0.52)';
    ctx.font = `400 24px ${uiFont}`;
    ctx.fillText(zh ? '最高效的一天' : 'Most productive day', bx + colW * 4 + 42, y1 + r2 - 34);
  }

  // --- CELL 9: APPS USED (Col 0, Row 3) ---
  drawCellSurface(bx, y3, colW, r4);
  {
    const iconPositions = [
      { x: bx + 98, y: y3 + 42, sz: 92 },
      { x: bx + 206, y: y3 + 26, sz: 72 },
      { x: bx + 24, y: y3 + 66, sz: 62 },
    ];
    iconPositions.forEach((pos, i) => {
      const img = loadedIcons[i + 1] ?? loadedIcons[i];
      if (!img) return;
      ctx.save();
      ctx.globalAlpha = i === 0 ? 1 : 0.78;
      roundRectPath(ctx, pos.x, pos.y, pos.sz, pos.sz, 18);
      ctx.clip();
      ctx.drawImage(img, pos.x, pos.y, pos.sz, pos.sz);
      ctx.restore();
    });
    ctx.fillStyle = '#FFFFFF';
    ctx.font = `700 50px ${uiFont}`;
    ctx.fillText(formatNumber(report.unique_apps_used), bx + 40, y3 + r4 - 74);
    ctx.fillStyle = 'rgba(255,255,255,0.52)';
    ctx.font = `400 24px ${uiFont}`;
    ctx.fillText(zh ? '使用过的应用' : 'Apps used', bx + 40, y3 + r4 - 34);
  }

  // --- CELL 10: BUSIEST MONTH (Col 1, Row 3) ---
  drawCellSurface(bx + colW, y3, colW, r4);
  {
    const months = report.monthly_activity;
    const maxVal = Math.max(1, ...months.map((m) => m.wakes + m.actions));
    const chartX = bx + colW + 40;
    const chartY = y3 + 40;
    const chartW = colW - 80;
    const chartH = 116;
    const barGap = chartW / 12;
    for (let i = 0; i < 12; i++) {
      const m = months[i] ?? { month: i + 1, wakes: 0, actions: 0 };
      const val = m.wakes + m.actions;
      const barH = val === 0 ? 10 : Math.max(18, (val / maxVal) * chartH);
      const isPeak = m.month === report.busiest_month && val > 0;
      const barX = chartX + i * barGap + 4;
      const barY = chartY + chartH - barH;
      roundRectPath(ctx, barX, barY, Math.max(8, barGap - 12), barH, 4);
      ctx.fillStyle = isPeak ? '#FFFFFF' : 'rgba(255,255,255,0.22)';
      ctx.fill();
    }
    ctx.fillStyle = '#FFFFFF';
    ctx.font = `700 48px ${uiFont}`;
    ctx.fillText(getMonthName(report.busiest_month, zh), bx + colW + 40, y3 + r4 - 74);
    ctx.fillStyle = 'rgba(255,255,255,0.52)';
    ctx.font = `400 24px ${uiFont}`;
    ctx.fillText(zh ? '最忙碌月份' : 'Busiest month', bx + colW + 40, y3 + r4 - 34);
  }

  // --- CELL 11: ACTIONS A DAY (Col 2, Row 3) ---
  drawCellSurface(bx + colW * 2, y3, colW, r4);
  {
    const cx = bx + colW * 2 + colW * 0.65;
    const cy = y3 + 96;
    ctx.beginPath();
    ctx.arc(cx, cy, 62, 0, Math.PI * 2);
    ctx.fillStyle = '#141419';
    ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.16)';
    ctx.lineWidth = 3;
    ctx.stroke();
    roundRectPath(ctx, cx - 22, cy - 78, 44, 14, 5);
    ctx.fillStyle = '#25252E';
    ctx.fill();
    ctx.textAlign = 'center';
    ctx.fillStyle = 'rgba(255,255,255,0.75)';
    ctx.font = `700 22px ${uiFont}`;
    ctx.fillText(`${report.active_days}d`, cx, cy + 8);
    ctx.textAlign = 'left';

    ctx.fillStyle = '#FFFFFF';
    ctx.font = `700 50px ${uiFont}`;
    ctx.fillText(report.actions_per_day.toFixed(1), bx + colW * 2 + 40, y3 + r4 - 74);
    ctx.fillStyle = 'rgba(255,255,255,0.52)';
    ctx.font = `400 24px ${uiFont}`;
    ctx.fillText(zh ? '日均执行' : 'Actions a day', bx + colW * 2 + 40, y3 + r4 - 34);
  }

  // --- CELL 12: ALIASES OR BEST STREAK (Col 3, Row 3) ---
  drawCellSurface(bx + colW * 3, y3, colW, r4);
  {
    const showAliases = report.aliases_count > 0;
    const valText = showAliases
      ? formatNumber(report.aliases_count)
      : `${report.longest_streak_days}d`;
    const subText = showAliases
      ? zh
        ? '快捷别名'
        : 'Aliases'
      : zh
        ? '最长连续活跃'
        : 'Best streak';
    // Stylized dark lanyard tag
    const tx = bx + colW * 3 + colW * 0.56;
    const ty = y3 + 52;
    roundRectPath(ctx, tx - 44, ty, 88, 114, 14);
    ctx.fillStyle = '#141419';
    ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.14)';
    ctx.lineWidth = 2;
    ctx.stroke();
    roundRectPath(ctx, tx - 14, ty - 18, 28, 22, 6);
    ctx.fillStyle = '#262630';
    ctx.fill();

    ctx.fillStyle = '#FFFFFF';
    ctx.font = `700 50px ${uiFont}`;
    ctx.fillText(valText, bx + colW * 3 + 40, y3 + r4 - 74);
    ctx.fillStyle = 'rgba(255,255,255,0.52)';
    ctx.font = `400 24px ${uiFont}`;
    ctx.fillText(subText, bx + colW * 3 + 40, y3 + r4 - 34);
  }

  // --- CELL 13: ARCHETYPE / APP TRENDS (Col 4-5, Row 2-3) ---
  {
    const ax = bx + colW * 4;
    const ay = y2;
    const aw = colW * 2;
    const ah = r3 + r4;
    drawCellSurface(ax, ay, aw, ah, 'rgba(229, 57, 53, 0.08)');
    const arch = deriveArchetype(report, zh);

    // Sculptural `>_` emblem
    const cx = ax + aw * 0.5;
    const cy = ay + ah * 0.34;
    ctx.save();
    ctx.strokeStyle = 'rgba(244, 92, 86, 0.65)';
    ctx.lineWidth = 22;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.beginPath();
    ctx.moveTo(cx - 108, cy - 64);
    ctx.lineTo(cx - 28, cy);
    ctx.lineTo(cx - 108, cy + 64);
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(cx + 8, cy + 56);
    ctx.lineTo(cx + 112, cy + 56);
    ctx.stroke();

    ctx.strokeStyle = '#1E1E26';
    ctx.lineWidth = 16;
    ctx.beginPath();
    ctx.moveTo(cx - 108, cy - 64);
    ctx.lineTo(cx - 28, cy);
    ctx.lineTo(cx - 108, cy + 64);
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(cx + 8, cy + 56);
    ctx.lineTo(cx + 112, cy + 56);
    ctx.stroke();
    ctx.restore();

    ctx.fillStyle = 'rgba(255,255,255,0.46)';
    ctx.font = `600 20px ${uiFont}`;
    ctx.fillText(arch.eyebrow, ax + 44, ay + ah - 170);
    ctx.fillStyle = '#FFFFFF';
    ctx.font = `700 50px ${uiFont}`;
    ctx.fillText(arch.title, ax + 44, ay + ah - 112);

    // Word-wrap description into 2-3 crisp lines
    ctx.fillStyle = 'rgba(255,255,255,0.56)';
    ctx.font = `400 23px ${uiFont}`;
    const maxLineW = aw - 88;
    const tokens = zh ? Array.from(arch.description) : arch.description.split(' ');
    const lines: string[] = [];
    let cur = '';
    for (const tok of tokens) {
      const next = cur ? (zh ? cur + tok : `${cur} ${tok}`) : tok;
      if (ctx.measureText(next).width > maxLineW && cur) {
        lines.push(cur);
        cur = tok;
      } else {
        cur = next;
      }
    }
    if (cur) lines.push(cur);
    lines.slice(0, 3).forEach((line, i) => {
      ctx.fillText(line, ax + 44, ay + ah - 70 + i * 32);
    });
  }

  // 3. Crisp 1px hairlines separating bento cells
  ctx.strokeStyle = 'rgba(255, 255, 255, 0.09)';
  ctx.lineWidth = 2;
  const line = (x1: number, ly1: number, x2: number, ly2: number) => {
    ctx.beginPath();
    ctx.moveTo(x1, ly1);
    ctx.lineTo(x2, ly2);
    ctx.stroke();
  };
  // Vertical dividers
  line(bx + colW, y3, bx + colW, by + bh);
  line(bx + colW * 2, y0, bx + colW * 2, by + bh);
  line(bx + colW * 3, y0, bx + colW * 3, y1);
  line(bx + colW * 3, y3, bx + colW * 3, by + bh);
  line(bx + colW * 4, y0, bx + colW * 4, by + bh);
  line(bx + colW * 5, y0, bx + colW * 5, y1);
  // Horizontal dividers
  line(bx + colW * 2, y1, bx + bw, y1);
  line(bx, y2, bx + colW * 2, y2);
  line(bx + colW * 4, y2, bx + bw, y2);
  line(bx, y3, bx + colW * 4, y3);

  ctx.restore();

  // Outer bento board rim highlight
  roundRectPath(ctx, bx, by, bw, bh, 28);
  ctx.strokeStyle = 'rgba(255, 255, 255, 0.14)';
  ctx.lineWidth = 2;
  ctx.stroke();

  return canvas.toDataURL('image/png');
}
