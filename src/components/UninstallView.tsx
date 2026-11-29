import { For, Show, createEffect, createMemo, onCleanup } from 'solid-js';
import type { UninstallAppRow, UninstallPlan } from '../types/ipc';
import { assetUrl } from '../lib/tauri';
import { createScrollIndicator } from '../lib/ui';
import { t } from '../lib/i18n';
import { AppIconImg, KindIcon } from './Icons';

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
  onToggleAll: (checked: boolean) => void;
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
  let rightFilesRef: HTMLDivElement | undefined;
  const leftScroll = createScrollIndicator();
  const rightScroll = createScrollIndicator();

  createEffect(() => {
    const idx = props.selectedIndex;
    if (!leftRef) return;
    const el = leftRef.querySelector(`[data-uninst-idx="${idx}"]`) as HTMLElement | null;
    el?.scrollIntoView({ block: 'nearest' });
  });

  // Reset file list scroll offset when inspecting a different application
  createEffect(() => {
    void props.plan?.app_id;
    if (rightFilesRef) {
      rightFilesRef.scrollTop = 0;
    }
  });

  onCleanup(() => {
    leftScroll.dispose();
    rightScroll.dispose();
  });

  const selectedSummary = createMemo(() => {
    const p = props.plan;
    if (!p) return { count: 0, total: 0, bytes: 0 };
    let count = 0;
    let bytes = 0;
    for (const item of p.items) {
      if (props.checkedPaths[item.path]) {
        count++;
        bytes += item.byte_size;
      }
    }
    return { count, total: p.items.length, bytes };
  });

  const allSelected = createMemo(() => {
    const s = selectedSummary();
    return s.total > 0 && s.count === s.total;
  });

  return (
    <div class="split-stage">
      <div
        ref={leftRef}
        class="split-left scroll-area"
        onScroll={() => leftScroll.onScroll(leftRef)}
      >
        <Show
          when={props.apps.length > 0}
          fallback={
            <div class="split-empty-state">{t().uninstall.noApps}</div>
          }
        >
          <For each={props.apps}>
            {(app, i) => {
              const icon = () => assetUrl(app.icon_path);
              return (
                <div
                  data-uninst-idx={i()}
                  class="split-item uninst-app-item"
                  classList={{
                    selected: props.selectedIndex === i(),
                    'is-protected': app.is_protected,
                  }}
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
                    {(src) => <AppIconImg src={src()} kind="app" class="uninst-mini-icon" />}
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
              {props.loadingPlan ? t().uninstall.scanning : t().uninstall.selectApp}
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
                    {(src) => <AppIconImg src={src()} kind="app" class="uninst-hero-icon" />}
                  </Show>
                  <div class="uninst-hero-meta">
                    <div class="uninst-hero-title-row">
                      <span class="uninst-hero-title">{plan().app_name}</span>
                      <Show when={plan().is_running}>
                        <span class="uninst-pill warn">{t().uninstall.runningWillQuit}</span>
                      </Show>
                      <Show when={plan().is_protected}>
                        <span class="uninst-pill muted">{t().uninstall.protected}</span>
                      </Show>
                    </div>
                    <div class="uninst-hero-sub tabular">
                      {plan().bundle_id ?? plan().app_path} · {t().uninstall.itemsCount(plan().items.length)} ·{' '}
                      {plan().total_size_label}
                    </div>
                  </div>
                </div>

                <div
                  ref={(el) => {
                    rightFilesRef = el;
                    props.previewScrollRef(el);
                  }}
                  class="uninst-files scroll-area"
                  onScroll={() => rightScroll.onScroll(rightFilesRef)}
                >
                  <Show
                    when={!plan().is_protected}
                    fallback={
                      <div class="uninst-protected-note">
                        {plan().protected_reason ?? t().uninstall.protectedFallback}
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
                    <div class="uninst-action-left">
                      <Show when={plan().items.length > 1}>
                        <button
                          type="button"
                          class="uninst-toggle-all-btn tabular"
                          tabIndex={-1}
                          onClick={() => props.onToggleAll(!allSelected())}
                        >
                          {allSelected() ? t().uninstall.deselectAll : t().uninstall.selectAll}
                        </button>
                      </Show>
                      <span class="uninst-action-note tabular">
                        {props.confirmArmed
                          ? t().uninstall.confirmHint
                          : t().uninstall.selectedMovesToTrash(selectedSummary().count, selectedSummary().total)}
                      </span>
                    </div>
                    <button
                      type="button"
                      class="uninst-trash-btn tabular"
                      classList={{ armed: props.confirmArmed }}
                      disabled={props.executing || selectedSummary().count === 0}
                      onClick={props.onRequestUninstall}
                    >
                      {props.executing
                        ? t().uninstall.movingToTrash
                        : props.confirmArmed
                          ? t().uninstall.confirmTrashBtn(selectedSummary().count, formatBytesUi(selectedSummary().bytes))
                          : t().uninstall.moveToTrashBtn(formatBytesUi(selectedSummary().bytes))}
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
