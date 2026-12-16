import { For, Show, createMemo } from 'solid-js';
import type { RankedStat, UsageStatsReport } from '../types/ipc';
import { assetUrl } from '../lib/tauri';
import { locale } from '../lib/i18n';
import {
  deriveArchetype,
  formatFirstUsedDate,
  formatHour12,
  formatNumber,
  formatShortMonthDay,
  formatTimeSavedShort,
  getMonthName,
  getWeekdayName,
} from '../lib/wrapped';

interface WrappedViewProps {
  report: UsageStatsReport;
}

const WEEKDAY_SHORT_EN = ['M', 'T', 'W', 'T', 'F', 'S', 'S'];
const WEEKDAY_SHORT_ZH = ['一', '二', '三', '四', '五', '六', '日'];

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

export function WrappedView(props: WrappedViewProps) {
  const isZh = createMemo(() => locale() === 'zh');
  const yearLabel = createMemo(() =>
    props.report.year ? String(props.report.year) : isZh() ? '全部' : 'ALL TIME',
  );

  const topApp = createMemo(() => props.report.top_apps[0]);
  const runnerApps = createMemo(() => props.report.top_apps.slice(1, 5));
  const topAppIcon = createMemo(() => appIconUrl(topApp()));
  const topWakeSource = createMemo(() => props.report.top_wake_sources?.[0]);
  const topShortcuts = createMemo(() => (props.report.top_shortcuts ?? []).slice(0, 3));

  const topAppShare = createMemo(() => {
    const app = topApp();
    if (!app) return 0;
    const total = Math.max(1, props.report.apps_launched);
    return Math.min(100, Math.round((app.count / total) * 100));
  });

  const maxRunnerCount = createMemo(() => {
    const runners = runnerApps().map((a) => a.count);
    return Math.max(1, ...runners);
  });

  const archetype = createMemo(() => deriveArchetype(props.report, isZh()));
  const firstUsedText = createMemo(() =>
    formatFirstUsedDate(props.report.first_used_date, isZh()),
  );
  const peakHourText = createMemo(() => formatHour12(props.report.peak_hour, isZh()));
  const busiestDayText = createMemo(() =>
    getWeekdayName(props.report.busiest_weekday, isZh()),
  );
  const busiestMonthText = createMemo(() =>
    getMonthName(props.report.busiest_month, isZh()),
  );
  const timeSavedText = createMemo(() =>
    formatTimeSavedShort(props.report.estimated_time_saved_secs, isZh()),
  );
  const peakDayLabel = createMemo(() => {
    const date = props.report.peak_day_date;
    const count = props.report.peak_day_count ?? 0;
    if (!date || count <= 0) return null;
    return `${formatShortMonthDay(date, isZh())} (${formatNumber(count)})`;
  });

  const avgKeystrokesText = createMemo(() => {
    const v = props.report.avg_query_len ?? 0;
    return v.toFixed(1).replace(/\.0$/, '');
  });
  const instantPct = createMemo(() => Math.round(props.report.instant_action_pct ?? 0));
  const lateNightCount = createMemo(() => props.report.late_night_events ?? 0);
  const clipboardCount = createMemo(() => props.report.clipboard_actions ?? 0);
  const killedCount = createMemo(() => props.report.processes_killed ?? 0);
  const uninstalledCount = createMemo(() => props.report.apps_uninstalled ?? 0);

  const hourlyBars = createMemo(() => {
    const raw = props.report.hourly_distribution;
    const vals = Array.from({ length: 24 }, (_, h) => raw[h] ?? 0);
    const max = Math.max(1, ...vals);
    return vals.map((count, hour) => ({
      hour,
      count,
      ratio: count / max,
      isPeak: hour === props.report.peak_hour && count > 0,
    }));
  });

  const weekdayBars = createMemo(() => {
    const raw = props.report.weekday_distribution;
    const vals = Array.from({ length: 7 }, (_, d) => raw[d] ?? 0);
    const max = Math.max(1, ...vals);
    const labels = isZh() ? WEEKDAY_SHORT_ZH : WEEKDAY_SHORT_EN;
    return vals.map((count, idx) => ({
      idx,
      label: labels[idx],
      count,
      ratio: count / max,
      isPeak: idx === props.report.busiest_weekday && count > 0,
    }));
  });

  const monthlyPulses = createMemo(() => {
    const raw = props.report.monthly_activity;
    const byMonth = new Map<number, number>();
    for (const m of raw) {
      if (m.month >= 1 && m.month <= 12) {
        byMonth.set(m.month, (byMonth.get(m.month) ?? 0) + m.wakes + m.actions);
      }
    }
    const counts = Array.from({ length: 12 }, (_, i) => byMonth.get(i + 1) ?? 0);
    const max = Math.max(1, ...counts);
    return counts.map((count, i) => ({
      month: i + 1,
      count,
      ratio: count / max,
      isPeak: i + 1 === props.report.busiest_month && count > 0,
    }));
  });

  const actionsPerDayText = createMemo(() => {
    const v = props.report.actions_per_day;
    if (v >= 100) return String(Math.round(v));
    if (v >= 10) return v.toFixed(1).replace(/\.0$/, '');
    return v.toFixed(1);
  });

  return (
    <div class="wrapped-canvas" aria-label="Beck Wrapped">
      <div class="wrapped-outer-grain" aria-hidden="true" />

      <div class="wrapped-monolith tabular">
        {/* LEFT SPINE — Beck Editorial Cover */}
        <aside class="wm-spine">
          <div class="wm-spine-ribbon" aria-hidden="true" />
          <div class="wm-spine-grain" aria-hidden="true" />

          <div class="wm-spine-inner">
            {/* Brand Header */}
            <header class="wm-brand-row">
              <div class="wm-brand-lockup">
                <span class="wm-emblem-wrap">
                  <BeckEmblemSvg class="wm-emblem-svg" />
                </span>
                <span class="wm-wordmark">beck</span>
              </div>
              <span class="wm-year-badge">{yearLabel()}</span>
            </header>

            {/* Primary Hero Counter + Summon Flow */}
            <section class="wm-hero-block">
              <div class="wm-kicker">
                {isZh() ? '年度唤醒总计' : 'TOTAL SUMMONS'}
              </div>
              <div class="wm-hero-figure">
                {formatNumber(props.report.total_wakes)}
              </div>
              <div class="wm-hero-sub">
                <span>
                  {isZh()
                    ? `${formatNumber(props.report.total_actions)} 次执行`
                    : `${formatNumber(props.report.total_actions)} actions`}
                </span>
                <span class="wm-dot-sep" aria-hidden="true">·</span>
                <span>
                  {isZh() ? `省下 ${timeSavedText()}` : `${timeSavedText()} saved`}
                </span>
              </div>

              <Show when={topWakeSource() && topApp()}>
                <div class="wm-flow-strip">
                  <span class="wm-flow-tag">{isZh() ? '跃迁' : 'FLOW'}</span>
                  <span class="wm-flow-node">{topWakeSource()!.title}</span>
                  <span class="wm-flow-arrow" aria-hidden="true">→</span>
                  <span class="wm-flow-node is-dest">{topApp()!.title}</span>
                </div>
              </Show>
            </section>

            {/* Archetype Thesis */}
            <section class="wm-archetype-block">
              <div class="wm-coral-rule" aria-hidden="true" />
              <div class="wm-kicker">
                {isZh() ? '使用画像' : 'ARCHETYPE'}
              </div>
              <div class="wm-archetype-title">{archetype().title}</div>
              <p class="wm-archetype-desc">{archetype().description}</p>
            </section>

            {/* Provenance Footer */}
            <footer class="wm-spine-foot">
              <div class="wm-foot-row">
                <span class="wm-foot-key">{isZh() ? '首次使用' : 'FIRST USED'}</span>
                <span class="wm-foot-val">{firstUsedText()}</span>
              </div>
              <div class="wm-foot-tag">AT ONE&apos;S BECK AND CALL</div>
            </footer>
          </div>
        </aside>

        {/* RIGHT STAGE — Asymmetric Telemetry Board */}
        <main class="wm-stage">
          {/* TIER 1: Top Application Spotlight + Top Shortcuts | Ranked Runners-up */}
          <section class="wm-tier wm-tier-apps">
            <div class="wm-panel wm-top-spotlight">
              <div class="wm-panel-head">
                <span class="wm-kicker">
                  {isZh() ? '年度最常启动' : 'TOP APPLICATION'}
                </span>
                <Show when={topApp()}>
                  <span class="wm-coral-chip">#1 · {topAppShare()}%</span>
                </Show>
              </div>

              <div class="wm-spotlight-body">
                <div class="wm-app-plinth">
                  <Show
                    when={topAppIcon()}
                    fallback={
                      <div class="wm-app-fallback">
                        {(topApp()?.title ?? 'B').slice(0, 1).toUpperCase()}
                      </div>
                    }
                  >
                    {(src) => (
                      <img
                        class="wm-app-icon-lg"
                        src={src()}
                        alt={topApp()?.title ?? ''}
                        draggable={false}
                      />
                    )}
                  </Show>
                </div>

                <div class="wm-spotlight-meta">
                  <div class="wm-spotlight-name">
                    {topApp()?.title ?? (isZh() ? '暂无记录' : 'No launches yet')}
                  </div>
                  <div class="wm-spotlight-count">
                    <Show
                      when={topApp()}
                      fallback={isZh() ? '等待首次启动' : 'Waiting for data'}
                    >
                      {(app) =>
                        isZh()
                          ? `${formatNumber(app().count)} 次启动`
                          : `${formatNumber(app().count)} launches`
                      }
                    </Show>
                  </div>
                </div>
              </div>

              {/* Top Shortcuts Micro Strip */}
              <Show when={topShortcuts().length > 0}>
                <div class="wm-shortcut-strip">
                  <span class="wm-shortcut-label">
                    {isZh() ? '常用键' : 'KEYS'}
                  </span>
                  <div class="wm-shortcut-items">
                  <For each={topShortcuts()}>
                    {(sc, idx) => (
                      <span class="wm-shortcut-chip" title={sc.title}>
                        <kbd class="wm-kbd" classList={{ 'is-primary': idx() === 0 }}>
                          {sc.id}
                        </kbd>
                        <span class="wm-shortcut-cnt">{formatNumber(sc.count)}</span>
                      </span>
                    )}
                  </For>
                  </div>
                </div>
              </Show>
            </div>

            <div class="wm-panel wm-runners-panel">
              <div class="wm-panel-head">
                <span class="wm-kicker">
                  {isZh() ? '高频应用榜' : 'MOST LAUNCHED'}
                </span>
                <span class="wm-mono-meta">
                  {isZh()
                    ? `共 ${props.report.unique_apps_used} 款`
                    : `${props.report.unique_apps_used} UNIQUE`}
                </span>
              </div>

              <div class="wm-runners-list">
                <Show
                  when={runnerApps().length > 0}
                  fallback={
                    <div class="wm-empty-note">
                      {isZh() ? '继续使用 Beck 以解锁排行' : 'Keep launching to fill the board'}
                    </div>
                  }
                >
                  <For each={runnerApps()}>
                    {(app, i) => {
                      const icon = appIconUrl(app);
                      const pct = Math.max(8, Math.round((app.count / maxRunnerCount()) * 100));
                      return (
                        <div class="wm-runner-row">
                          <span class="wm-runner-rank">0{i() + 2}</span>
                          <Show
                            when={icon}
                            fallback={
                              <span class="wm-runner-icon-fallback">
                                {app.title.slice(0, 1).toUpperCase()}
                              </span>
                            }
                          >
                            {(src) => (
                              <img
                                class="wm-runner-icon"
                                src={src()}
                                alt={app.title}
                                draggable={false}
                              />
                            )}
                          </Show>
                          <span class="wm-runner-name">{app.title}</span>
                          <div class="wm-runner-bar-track">
                            <div
                              class="wm-runner-bar-fill"
                              classList={{ 'is-second': i() === 0 }}
                              style={{ width: `${pct}%` }}
                            />
                          </div>
                          <span class="wm-runner-count">{formatNumber(app.count)}</span>
                        </div>
                      );
                    }}
                  </For>
                </Show>
              </div>
            </div>
          </section>

          {/* TIER 2: Real Data Rhythms — 24h Circadian + Late-Night | 7d Weekly + Peak Day */}
          <section class="wm-tier wm-tier-rhythms">
            {/* 24-Hour Circadian Spectrum */}
            <div class="wm-panel wm-circadian-panel">
              <div class="wm-panel-head">
                <span class="wm-kicker">
                  {isZh() ? '24 小时活跃节律' : 'CIRCADIAN RHYTHM'}
                </span>
                <div class="wm-head-badges">
                  <Show when={lateNightCount() > 0}>
                    <span class="wm-night-badge">
                      {isZh()
                        ? `深夜 ${formatNumber(lateNightCount())}`
                        : `${formatNumber(lateNightCount())} LATE-NIGHT`}
                    </span>
                    <span class="wm-head-divider" aria-hidden="true" />
                  </Show>
                  <span class="wm-peak-pill">
                    <span class="wm-peak-dot" aria-hidden="true" />
                    {isZh() ? `峰值 ${peakHourText()}` : `PEAK ${peakHourText().toUpperCase()}`}
                  </span>
                </div>
              </div>

              <div class="wm-hour-chart" aria-hidden="true">
                <For each={hourlyBars()}>
                  {(b) => (
                    <div class="wm-hour-col">
                      <div
                        class="wm-hour-bar"
                        classList={{
                          'is-peak': b.isPeak,
                          'is-empty': b.count === 0,
                        }}
                        style={{
                          height: `${b.count === 0 ? 4 : Math.max(12, Math.round(b.ratio * 100))}%`,
                        }}
                      />
                    </div>
                  )}
                </For>
              </div>

              <div class="wm-hour-axis">
                <span>00</span>
                <span>06</span>
                <span>12</span>
                <span>18</span>
                <span>23</span>
              </div>
            </div>

            {/* 7-Day Weekly Pulse + Peak Day & 12-Month Micro Strip */}
            <div class="wm-panel wm-weekly-panel">
              <div class="wm-panel-head">
                <span class="wm-kicker">
                  {isZh() ? '每周节奏' : 'WEEKLY PULSE'}
                </span>
                <span class="wm-peak-pill">
                  <span class="wm-peak-dot" aria-hidden="true" />
                  {busiestDayText()}
                </span>
              </div>

              <div class="wm-week-chart">
                <For each={weekdayBars()}>
                  {(d) => (
                    <div class="wm-week-col" classList={{ 'is-peak': d.isPeak }}>
                      <div class="wm-week-bar-slot">
                        <div
                          class="wm-week-bar"
                          classList={{
                            'is-peak': d.isPeak,
                            'is-empty': d.count === 0,
                          }}
                          style={{
                            height: `${d.count === 0 ? 6 : Math.max(16, Math.round(d.ratio * 100))}%`,
                          }}
                        />
                      </div>
                      <span class="wm-week-label">{d.label}</span>
                    </div>
                  )}
                </For>
              </div>

              <div class="wm-month-strip">
                <span class="wm-month-caption">
                  <Show
                    when={peakDayLabel()}
                    fallback={
                      <>
                        <span class="wm-month-key">{isZh() ? '最忙' : 'PEAK'}</span>
                        <span class="wm-month-val">{busiestMonthText()}</span>
                      </>
                    }
                  >
                    {(day) => (
                      <>
                        <span class="wm-month-key">{isZh() ? '巅峰' : 'BEST'}</span>
                        <span class="wm-month-val">{day()}</span>
                      </>
                    )}
                  </Show>
                </span>
                <div class="wm-month-dots" aria-hidden="true">
                  <For each={monthlyPulses()}>
                    {(m) => (
                      <span
                        class="wm-month-dot"
                        classList={{
                          'is-peak': m.isPeak,
                          'is-active': m.count > 0 && !m.isPeak,
                        }}
                        style={{
                          opacity: m.isPeak ? 1 : m.count > 0 ? 0.28 + m.ratio * 0.55 : 0.14,
                        }}
                      />
                    )}
                  </For>
                </div>
              </div>
            </div>
          </section>

          {/* TIER 3: 4-Column Precision Telemetry Ledger */}
          <section class="wm-tier wm-tier-ledger">
            <div class="wm-ledger-cell">
              <span class="wm-kicker">{isZh() ? '平均输入' : 'KEYSTROKES'}</span>
              <div class="wm-ledger-val">
                {avgKeystrokesText()}
                <span class="wm-ledger-unit">{isZh() ? '字' : 'ch'}</span>
              </div>
              <span class="wm-ledger-sub">
                {isZh() ? `${instantPct()}% 零输入直达` : `${instantPct()}% instant hit`}
              </span>
            </div>

            <div class="wm-ledger-cell">
              <span class="wm-kicker">{isZh() ? '效率工具箱' : 'TOOLKIT'}</span>
              <div class="wm-ledger-val">
                {formatNumber(clipboardCount())}
                <span class="wm-ledger-unit">{isZh() ? '剪贴' : 'clips'}</span>
              </div>
              <span class="wm-ledger-sub">
                {isZh()
                  ? `${killedCount()} 杀进程 · ${uninstalledCount()} 卸载`
                  : `${killedCount()} kills · ${uninstalledCount()} uninstalls`}
              </span>
            </div>

            <div class="wm-ledger-cell">
              <span class="wm-kicker">{isZh() ? '日均操作' : 'DAILY PACE'}</span>
              <div class="wm-ledger-val">
                {actionsPerDayText()}
                <span class="wm-ledger-unit">{isZh() ? '/天' : '/d'}</span>
              </div>
              <span class="wm-ledger-sub">
                {isZh()
                  ? `${props.report.active_days} 活跃日 · ${formatNumber(props.report.apps_launched)} 启动`
                  : `${props.report.active_days}d active · ${formatNumber(props.report.apps_launched)} apps`}
              </span>
            </div>

            <div class="wm-ledger-cell">
              <span class="wm-kicker">{isZh() ? '最长连续' : 'BEST STREAK'}</span>
              <div class="wm-ledger-val">
                {props.report.longest_streak_days}
                <span class="wm-ledger-unit">{isZh() ? '天' : 'd'}</span>
              </div>
              <span class="wm-ledger-sub">
                {props.report.current_streak_days > 0
                  ? isZh()
                    ? `当前连续 ${props.report.current_streak_days} 天`
                    : `${props.report.current_streak_days}d current`
                  : isZh()
                    ? '最长使用纪录'
                    : 'longest run'}
              </span>
            </div>
          </section>
        </main>
      </div>
    </div>
  );
}
