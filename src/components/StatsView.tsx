import { For, Show, createMemo, createSignal, onCleanup } from 'solid-js';
import type { UsageStatsReport } from '../types/ipc';
import { createScrollIndicator } from '../lib/ui';
import { t } from '../lib/i18n';
import { WrappedView } from './WrappedView';

export type StatsTab = 'wrapped' | 'details';

interface StatsViewProps {
  report: UsageStatsReport | null;
  selectedYear: number | null;
  activeTab: StatsTab;
  exportingPng: boolean;
  onTabChange: (tab: StatsTab) => void;
  onYearChange: (year: number | null) => void;
  onExportPng: () => void;
  onExportJson: () => void;
}

function formatDuration(secs: number): string {
  const dict = t().stats;
  if (secs < 60) return dict.durationSec(secs);
  if (secs < 3600) return dict.durationMin(Math.round(secs / 60));
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  return dict.durationHr(h, m);
}

export function StatsView(props: StatsViewProps) {
  let stageEl: HTMLDivElement | undefined;
  const scrollInd = createScrollIndicator();
  const [hoveredHour, setHoveredHour] = createSignal<number | null>(null);

  const maxHour = createMemo(() => {
    const arr = props.report?.hourly_distribution ?? [];
    return Math.max(1, ...arr);
  });

  const maxAppCount = createMemo(() => {
    const apps = props.report?.top_apps ?? [];
    return Math.max(1, ...apps.map((a) => a.count));
  });

  onCleanup(() => scrollInd.dispose());

  return (
    <div
      ref={stageEl}
      class="stats-stage scroll-area"
      classList={{ 'is-wrapped': props.activeTab === 'wrapped' }}
      onScroll={() => scrollInd.onScroll(stageEl)}
    >
      <Show
        when={props.report}
        fallback={<div class="uninst-loading">{t().stats.loading}</div>}
      >
        {(rep) => (
          <>
            <div class="stats-toolbar">
              <div class="stats-toolbar-left">
                <div class="segmented-group">
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: props.activeTab === 'wrapped' }}
                    onClick={() => props.onTabChange('wrapped')}
                  >
                    {t().stats.wrappedTab}
                  </button>
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: props.activeTab === 'details' }}
                    onClick={() => props.onTabChange('details')}
                  >
                    {t().stats.detailsTab}
                  </button>
                </div>

                <div class="segmented-group tabular">
                  <For each={rep().available_years}>
                    {(yr) => (
                      <button
                        type="button"
                        class="segmented-btn"
                        classList={{ active: props.selectedYear === yr }}
                        onClick={() => props.onYearChange(yr)}
                      >
                        {yr}
                      </button>
                    )}
                  </For>
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: props.selectedYear === null }}
                    onClick={() => props.onYearChange(null)}
                  >
                    {t().stats.allTime}
                  </button>
                </div>
              </div>

              <div class="stats-toolbar-actions">
                <Show when={props.activeTab === 'wrapped'}>
                  <button
                    type="button"
                    class="settings-action-btn wrapped-export-btn"
                    disabled={props.exportingPng}
                    onClick={props.onExportPng}
                  >
                    {props.exportingPng ? t().stats.exportingPng : t().stats.exportPng}
                  </button>
                </Show>
                <button
                  type="button"
                  class="settings-action-btn"
                  onClick={props.onExportJson}
                >
                  {t().stats.exportJson}
                </button>
              </div>
            </div>

            <Show
              when={props.activeTab === 'details'}
              fallback={<WrappedView report={rep()} />}
            >
              <div class="stats-kpi-grid tabular">
                <div class="stats-kpi-card">
                  <div class="stats-kpi-val">{rep().total_wakes}</div>
                  <div class="stats-kpi-label">{t().stats.wakes}</div>
                </div>
                <div class="stats-kpi-card">
                  <div class="stats-kpi-val">{rep().total_actions}</div>
                  <div class="stats-kpi-label">{t().stats.actions}</div>
                </div>
                <div class="stats-kpi-card">
                  <div class="stats-kpi-val">{rep().active_days}</div>
                  <div class="stats-kpi-label">{t().stats.activeDays}</div>
                </div>
                <div
                  class="stats-kpi-card"
                  title={
                    rep().current_streak_days > 0
                      ? t().stats.streakTitle(rep().current_streak_days)
                      : undefined
                  }
                >
                  <div class="stats-kpi-val">{rep().longest_streak_days}d</div>
                  <div class="stats-kpi-label">
                    {rep().current_streak_days > 0
                      ? t().stats.streakNow(rep().current_streak_days)
                      : t().stats.bestStreak}
                  </div>
                </div>
                <div class="stats-kpi-card">
                  <div class="stats-kpi-val">{formatDuration(rep().estimated_time_saved_secs)}</div>
                  <div class="stats-kpi-label">{t().stats.timeSaved}</div>
                </div>
              </div>

              <div class="stats-columns">
                <div class="stats-panel">
                  <div class="stats-panel-title">{t().stats.topApps}</div>
                  <Show
                    when={rep().top_apps.length > 0}
                    fallback={<div class="stats-empty">{t().stats.topAppsEmpty}</div>}
                  >
                    <div class="stats-rank-list tabular">
                      <For each={rep().top_apps.slice(0, 6)}>
                        {(app) => (
                          <div class="stats-rank-row">
                            <span class="stats-rank-name">{app.title}</span>
                            <div class="stats-bar-track">
                              <div
                                class="stats-bar-fill"
                                style={{ width: `${Math.max(8, (app.count / maxAppCount()) * 100)}%` }}
                              />
                            </div>
                            <span class="stats-rank-count">{app.count}</span>
                          </div>
                        )}
                      </For>
                    </div>
                  </Show>
                </div>

                <div class="stats-panel">
                  <div class="stats-panel-title">{t().stats.byCategory}</div>
                  <Show
                    when={rep().category_breakdown.length > 0}
                    fallback={<div class="stats-empty">{t().stats.byCategoryEmpty}</div>}
                  >
                    <div class="stats-rank-list tabular">
                      <For each={rep().category_breakdown.slice(0, 6)}>
                        {(cat) => (
                          <div class="stats-rank-row">
                            <span class="stats-rank-name">
                              {t().stats.categories[cat.category] ?? cat.category}
                            </span>
                            <div class="stats-bar-track">
                              <div
                                class="stats-bar-fill"
                                style={{ width: `${Math.max(6, cat.percentage)}%` }}
                              />
                            </div>
                            <span class="stats-rank-count">{cat.count}</span>
                          </div>
                        )}
                      </For>
                    </div>
                  </Show>
                </div>
              </div>

              <div class="stats-panel">
                <div class="stats-panel-header tabular">
                  <span class="stats-panel-title">{t().stats.hourlyActivity}</span>
                  <span class="stats-panel-sub">
                    {hoveredHour() !== null
                      ? t().stats.hourlyHover(
                          String(hoveredHour()).padStart(2, '0'),
                          rep().hourly_distribution[hoveredHour()!] ?? 0,
                        )
                      : t().stats.hourlyPeak(
                          String(rep().peak_hour).padStart(2, '0'),
                          t().stats.weekdays[rep().busiest_weekday] ?? t().stats.weekdays[0],
                        )}
                  </span>
                </div>
                <div
                  class="stats-sparkline"
                  onMouseLeave={() => setHoveredHour(null)}
                >
                  <For each={rep().hourly_distribution}>
                    {(cnt, hr) => (
                      <div
                        class="stats-spark-col"
                        onMouseEnter={() => setHoveredHour(hr())}
                      >
                        <div
                          class="stats-spark-bar"
                          classList={{
                            peak: hr() === rep().peak_hour && cnt > 0,
                            hovered: hoveredHour() === hr(),
                          }}
                          style={{
                            height: `${cnt === 0 ? 4 : Math.max(14, (cnt / maxHour()) * 100)}%`,
                          }}
                        />
                      </div>
                    )}
                  </For>
                </div>
                <div class="stats-spark-axis tabular">
                  <span>00</span>
                  <span>06</span>
                  <span>12</span>
                  <span>18</span>
                  <span>23</span>
                </div>
              </div>
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}
