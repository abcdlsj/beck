import { For, Show, createMemo, createSignal, onCleanup } from 'solid-js';
import type { UsageStatsReport } from '../types/ipc';
import { createScrollIndicator } from '../lib/ui';

interface StatsViewProps {
  report: UsageStatsReport | null;
  selectedYear: number | null;
  onYearChange: (year: number | null) => void;
  onExportJson: () => void;
}

const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

function formatDuration(secs: number): string {
  if (secs < 60) return `${secs}s`;
  if (secs < 3600) return `${Math.round(secs / 60)}m`;
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  return m > 0 ? `${h}h ${m}m` : `${h}h`;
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
      onScroll={() => scrollInd.onScroll(stageEl)}
    >
      <Show
        when={props.report}
        fallback={<div class="uninst-loading">Loading local stats…</div>}
      >
        {(rep) => (
          <>
            <div class="stats-toolbar">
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
                  All Time
                </button>
              </div>
              <button
                type="button"
                class="settings-action-btn"
                onClick={props.onExportJson}
              >
                Export Wrapped JSON
              </button>
            </div>

            <div class="stats-kpi-grid tabular">
              <div class="stats-kpi-card">
                <div class="stats-kpi-val">{rep().total_wakes}</div>
                <div class="stats-kpi-label">Wakes</div>
              </div>
              <div class="stats-kpi-card">
                <div class="stats-kpi-val">{rep().total_actions}</div>
                <div class="stats-kpi-label">Actions</div>
              </div>
              <div class="stats-kpi-card">
                <div class="stats-kpi-val">{rep().active_days}</div>
                <div class="stats-kpi-label">Active Days</div>
              </div>
              <div
                class="stats-kpi-card"
                title={
                  rep().current_streak_days > 0
                    ? `Current streak: ${rep().current_streak_days}d`
                    : undefined
                }
              >
                <div class="stats-kpi-val">{rep().longest_streak_days}d</div>
                <div class="stats-kpi-label">
                  {rep().current_streak_days > 0
                    ? `Streak · now ${rep().current_streak_days}d`
                    : 'Best Streak'}
                </div>
              </div>
              <div class="stats-kpi-card">
                <div class="stats-kpi-val">{formatDuration(rep().estimated_time_saved_secs)}</div>
                <div class="stats-kpi-label">Time Saved</div>
              </div>
            </div>

            <div class="stats-columns">
              <div class="stats-panel">
                <div class="stats-panel-title">Top Applications</div>
                <Show
                  when={rep().top_apps.length > 0}
                  fallback={<div class="stats-empty">Launch apps through beck to populate rankings</div>}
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
                <div class="stats-panel-title">By Category</div>
                <Show
                  when={rep().category_breakdown.length > 0}
                  fallback={<div class="stats-empty">No actions recorded yet</div>}
                >
                  <div class="stats-rank-list tabular">
                    <For each={rep().category_breakdown.slice(0, 6)}>
                      {(cat) => (
                        <div class="stats-rank-row">
                          <span class="stats-rank-name" style={{ 'text-transform': 'capitalize' }}>
                            {cat.category}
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
                <span class="stats-panel-title">Hourly Activity (24h)</span>
                <span class="stats-panel-sub">
                  {hoveredHour() !== null
                    ? `${String(hoveredHour()).padStart(2, '0')}:00 · ${rep().hourly_distribution[hoveredHour()!] ?? 0} events`
                    : `Peak ${String(rep().peak_hour).padStart(2, '0')}:00 · Busiest ${WEEKDAYS[rep().busiest_weekday] ?? 'Mon'}`}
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
          </>
        )}
      </Show>
    </div>
  );
}
