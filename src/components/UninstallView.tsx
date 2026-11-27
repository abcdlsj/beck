import { For, Show, createEffect, createMemo } from 'solid-js';
import type { UninstallAppRow, UninstallPlan } from '../types/ipc';
import { assetUrl } from '../lib/tauri';
import { KindIcon } from './Icons';

interface UninstallViewProps {
  apps: UninstallAppRow[];
  selectedIndex: number;
  plan: UninstallPlan | null;
  loadingPlan: boolean;
  checkedPaths: Record<string, boolean>;
  confirmArmed: boolean;
  executing: boolean;
  onSelectApp: (idx: number) => void;
  onTogglePath: (path: string) => void;
  onRequestUninstall: () => void;
  previewScrollRef: (el: HTMLDivElement) => void;
}

function formatBytesUi(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function UninstallView(props: UninstallViewProps) {
  let leftRef: HTMLDivElement | undefined;

  createEffect(() => {
    const idx = props.selectedIndex;
    if (!leftRef) return;
    const el = leftRef.querySelector(`[data-uninst-idx="${idx}"]`) as HTMLElement | null;
    el?.scrollIntoView({ block: 'nearest' });
  });

  const selectedSummary = createMemo(() => {
    const p = props.plan;
    if (!p) return { count: 0, bytes: 0 };
    let count = 0;
    let bytes = 0;
    for (const item of p.items) {
      if (props.checkedPaths[item.path]) {
        count++;
        bytes += item.byte_size;
      }
    }
    return { count, bytes };
  });

  return (
    <div class="split-stage">
      <div ref={leftRef} class="split-left scroll-area">
        <Show
          when={props.apps.length > 0}
          fallback={
            <div style={{ padding: '14px 12px', color: 'var(--text-tertiary)', 'font-size': '12.5px' }}>
              No matching applications
            </div>
          }
        >
          <For each={props.apps}>
            {(app, i) => {
              const icon = () => assetUrl(app.icon_path);
              return (
                <div
                  data-uninst-idx={i()}
                  class="split-item"
                  classList={{
                    selected: props.selectedIndex === i(),
                    'is-protected': app.is_protected,
                  }}
                  onMouseEnter={() => props.onSelectApp(i())}
                  onClick={() => props.onSelectApp(i())}
                >
                  <Show
                    when={icon()}
                    fallback={
                      <span class="uninst-mini-icon">
                        <KindIcon kind="app" />
                      </span>
                    }
                  >
                    {(src) => <img class="uninst-mini-icon" src={src()} alt="" draggable={false} />}
                  </Show>
                  <span class="split-item-title">{app.name}</span>
                  <Show when={app.is_protected}>
                    <span class="uninst-lock-tag">SIP</span>
                  </Show>
                </div>
              );
            }}
          </For>
        </Show>
      </div>

      <div class="split-right">
        <Show
          when={!props.loadingPlan ? props.plan : null}
          fallback={
            <div class="uninst-loading">
              {props.loadingPlan ? 'Scanning ~/Library leftovers…' : 'Select an application'}
            </div>
          }
        >
          {(plan) => {
            const icon = () => assetUrl(plan().icon_path);
            return (
              <>
                <div class="uninst-header">
                  <Show
                    when={icon()}
                    fallback={
                      <div class="uninst-hero-icon">
                        <KindIcon kind="app" />
                      </div>
                    }
                  >
                    {(src) => <img class="uninst-hero-icon" src={src()} alt="" draggable={false} />}
                  </Show>
                  <div class="uninst-hero-meta">
                    <div class="uninst-hero-title-row">
                      <span class="uninst-hero-title">{plan().app_name}</span>
                      <Show when={plan().is_running}>
                        <span class="uninst-pill warn">Running · will quit</span>
                      </Show>
                      <Show when={plan().is_protected}>
                        <span class="uninst-pill muted">Protected</span>
                      </Show>
                    </div>
                    <div class="uninst-hero-sub tabular">
                      {plan().bundle_id ?? plan().app_path} · {plan().items.length} items ·{' '}
                      {plan().total_size_label}
                    </div>
                  </div>
                </div>

                <div ref={props.previewScrollRef} class="uninst-files scroll-area">
                  <Show
                    when={!plan().is_protected}
                    fallback={
                      <div class="uninst-protected-note">
                        {plan().protected_reason ?? 'Protected macOS system application cannot be uninstalled.'}
                      </div>
                    }
                  >
                    <For each={plan().items}>
                      {(item) => {
                        const checked = () => !!props.checkedPaths[item.path];
                        return (
                          <label class="uninst-file-row">
                            <input
                              type="checkbox"
                              class="uninst-checkbox"
                              checked={checked()}
                              onChange={() => props.onTogglePath(item.path)}
                            />
                            <div class="uninst-file-meta">
                              <div class="uninst-file-path">{item.display_path}</div>
                              <div class="uninst-file-cat">{item.category}</div>
                            </div>
                            <span class="uninst-file-size tabular">{item.size_label}</span>
                          </label>
                        );
                      }}
                    </For>
                  </Show>
                </div>

                <Show when={!plan().is_protected}>
                  <div class="uninst-action-bar">
                    <span class="uninst-action-note">
                      Moves selected files safely to macOS Trash
                    </span>
                    <button
                      type="button"
                      class="uninst-trash-btn tabular"
                      classList={{ armed: props.confirmArmed }}
                      disabled={props.executing || selectedSummary().count === 0}
                      onClick={props.onRequestUninstall}
                    >
                      {props.executing
                        ? 'Moving to Trash…'
                        : props.confirmArmed
                          ? `Confirm Trash (${selectedSummary().count} · ${formatBytesUi(selectedSummary().bytes)})`
                          : `Move to Trash (${formatBytesUi(selectedSummary().bytes)})`}
                    </button>
                  </div>
                </Show>
              </>
            );
          }}
        </Show>
      </div>
    </div>
  );
}
