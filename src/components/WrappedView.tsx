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

function ArchetypeGlyph(props: { id: string }) {
  if (props.id === 'clipboard') {
    return (
      <svg class="wrapped-archetype-svg" viewBox="0 0 120 84" fill="none" aria-hidden="true">
        <rect
          x="32"
          y="14"
          width="56"
          height="62"
          rx="10"
          fill="url(#archFill)"
          stroke="url(#archStroke)"
          stroke-width="2.2"
        />
        <rect
          x="45"
          y="8"
          width="30"
          height="13"
          rx="5"
          fill="#1B1B22"
          stroke="url(#archStroke)"
          stroke-width="2"
        />
        <line x1="45" y1="36" x2="75" y2="36" stroke="rgba(255,255,255,0.28)" stroke-width="3" stroke-linecap="round" />
        <line x1="45" y1="49" x2="68" y2="49" stroke="rgba(255,255,255,0.22)" stroke-width="3" stroke-linecap="round" />
        <line x1="45" y1="62" x2="62" y2="62" stroke="rgba(255,255,255,0.16)" stroke-width="3" stroke-linecap="round" />
        <defs>
          <linearGradient id="archFill" x1="32" y1="14" x2="88" y2="76" gradientUnits="userSpaceOnUse">
            <stop stop-color="#272731" />
            <stop offset="1" stop-color="#111116" />
          </linearGradient>
          <linearGradient id="archStroke" x1="32" y1="10" x2="90" y2="76" gradientUnits="userSpaceOnUse">
            <stop stop-color="#FF6B6B" stop-opacity="0.72" />
            <stop offset="0.5" stop-color="#C084FC" stop-opacity="0.55" />
            <stop offset="1" stop-color="#FFFFFF" stop-opacity="0.16" />
          </linearGradient>
        </defs>
      </svg>
    );
  }
  if (props.id === 'speedrunner') {
    return (
      <svg class="wrapped-archetype-svg" viewBox="0 0 120 84" fill="none" aria-hidden="true">
        <path
          d="M66 10L34 48H57L52 74L86 35H62L66 10Z"
          fill="url(#archFillS)"
          stroke="url(#archStrokeS)"
          stroke-width="2.2"
          stroke-linejoin="round"
        />
        <defs>
          <linearGradient id="archFillS" x1="34" y1="10" x2="86" y2="74" gradientUnits="userSpaceOnUse">
            <stop stop-color="#272731" />
            <stop offset="1" stop-color="#111116" />
          </linearGradient>
          <linearGradient id="archStrokeS" x1="34" y1="10" x2="86" y2="74" gradientUnits="userSpaceOnUse">
            <stop stop-color="#FF6B6B" stop-opacity="0.82" />
            <stop offset="1" stop-color="#A855F7" stop-opacity="0.52" />
          </linearGradient>
        </defs>
      </svg>
    );
  }
  // Default sculptural `>_` Hacker / Builder glyph
  return (
    <svg class="wrapped-archetype-svg" viewBox="0 0 132 84" fill="none" aria-hidden="true">
      <path
        d="M22 18L54 42L22 66"
        stroke="url(#archStrokeH)"
        stroke-width="11"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M22 18L54 42L22 66"
        stroke="#1C1C23"
        stroke-width="7.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <rect
        x="68"
        y="56"
        width="42"
        height="11"
        rx="5.5"
        fill="#1C1C23"
        stroke="url(#archStrokeH)"
        stroke-width="2"
      />
      <defs>
        <linearGradient id="archStrokeH" x1="20" y1="14" x2="112" y2="70" gradientUnits="userSpaceOnUse">
          <stop stop-color="#FF5E5E" stop-opacity="0.85" />
          <stop offset="0.55" stop-color="#A855F7" stop-opacity="0.65" />
          <stop offset="1" stop-color="#FFFFFF" stop-opacity="0.22" />
        </linearGradient>
      </defs>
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
      <div class="wrapped-bento tabular">
        {/* Cell 1: FIRST USED (col 1-2, row 1-2) */}
        <div class="wb-cell wb-installed">
          <div class="wb-folder-stage" aria-hidden="true">
            <div class="wb-embers">
              <span class="wb-ember e1" />
              <span class="wb-ember e2" />
              <span class="wb-ember e3" />
              <span class="wb-ember e4" />
              <span class="wb-ember e5" />
              <span class="wb-ember e6" />
              <span class="wb-ember e7" />
              <span class="wb-ember e8" />
            </div>
            <div class="wb-folder">
              <div class="wb-folder-tab" />
              <div class="wb-folder-body">
                <BeckEmblemSvg class="wb-folder-mark" />
              </div>
            </div>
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
          <div class="wb-app-badge" aria-hidden="true">
            <BeckEmblemSvg class="wb-app-badge-mark" />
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
              <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.3">
                <rect x="2.5" y="2.5" width="4" height="4" rx="1" />
                <rect x="8.5" y="2.5" width="4" height="4" rx="1" />
                <rect x="2.5" y="8.5" width="4" height="4" rx="1" />
                <rect x="8.5" y="8.5" width="4" height="4" rx="1" />
              </svg>
            </span>
            <span class="wb-cmd-tile t2">
              <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.3">
                <rect x="3.5" y="3" width="8" height="9.5" rx="1.4" />
                <path d="M5.5 3V2.2a.7.7 0 0 1 .7-.7h2.6a.7.7 0 0 1 .7.7V3" />
              </svg>
            </span>
            <span class="wb-cmd-tile t3">
              <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">
                <path d="M4.5 5.5 7 7.5 4.5 9.5" />
                <line x1="8" y1="9.5" x2="10.5" y2="9.5" />
              </svg>
            </span>
            <span class="wb-cmd-tile t4">
              <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round">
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
            <span class="wb-mini-search-dot" />
            <span class="wb-mini-search-cursor" />
            <span class="wb-mini-search-text">
              {isZh() ? '搜索应用…' : 'Search apps…'}
            </span>
          </div>
          <div class="wb-meta">
            <div class="wb-val">{formatNumber(props.report.apps_launched)}</div>
            <div class="wb-sub">{isZh() ? '启动应用' : 'Apps launched'}</div>
          </div>
        </div>

        {/* Cell 5: MOST ACTIVE HOUR (col 6, row 1) */}
        <div class="wb-cell wb-hour">
          <div class="wb-clock" aria-hidden="true">
            <div class="wb-clock-ring" />
            <div
              class="wb-clock-hand-hour"
              style={{ transform: `rotate(${hourAngle()}deg)` }}
            />
            <div class="wb-clock-hand-min" />
            <div class="wb-clock-pin" />
          </div>
          <div class="wb-meta">
            <div class="wb-val">{formatHour12(props.report.peak_hour, isZh())}</div>
            <div class="wb-sub">{isZh() ? '最活跃时段' : 'Most active hour'}</div>
          </div>
        </div>

        {/* Cell 6: TOP APP (col 1-2, row 3) */}
        <div class="wb-cell wb-top-app">
          <div class="wb-satin-sheen" aria-hidden="true" />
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
              <img
                class="wb-top-app-icon"
                src={src()}
                alt={topApp()?.title ?? ''}
                draggable={false}
              />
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
                const pct = total === 0 ? 12 : Math.max(18, (total / maxMonthVal()) * 100);
                return (
                  <span
                    class="wb-month-bar"
                    classList={{
                      peak: m.month === props.report.busiest_month && total > 0,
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
          <div class="wb-dial" aria-hidden="true">
            <div class="wb-dial-crown" />
            <div class="wb-dial-face">{props.report.active_days}d</div>
          </div>
          <div class="wb-meta">
            <div class="wb-val">{props.report.actions_per_day.toFixed(1)}</div>
            <div class="wb-sub">{isZh() ? '日均执行' : 'Actions a day'}</div>
          </div>
        </div>

        {/* Cell 12: ALIASES / BEST STREAK (col 4, row 4) */}
        <div class="wb-cell wb-aliases">
          <div class="wb-tag-badge" aria-hidden="true">
            <div class="wb-tag-clip" />
            <div class="wb-tag-card" />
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
