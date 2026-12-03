import { For, Match, Show, Switch, createEffect, onCleanup } from 'solid-js';
import type { SplitListItem, SplitPreviewResponse } from '../types/ipc';
import { highlightCode, renderMarkdownHtml } from '../lib/markdown';
import { createPointerMoveGuard, createScrollIndicator } from '../lib/ui';
import { t } from '../lib/i18n';
import { CopyIcon, PinIcon, SplitKindIcon } from './Icons';

export const CLIPBOARD_FILTER_KINDS = [
  'all',
  'pinned',
  'text',
  'image',
  'url',
  'color',
] as const;

export type ClipboardFilterKind = (typeof CLIPBOARD_FILTER_KINDS)[number];

interface SplitInspectorProps {
  items: SplitListItem[];
  selectedIndex: number;
  preview: SplitPreviewResponse | null;
  isClipboard?: boolean;
  isProcess?: boolean;
  kindFilter?: ClipboardFilterKind;
  onKindFilterChange?: (kind: ClipboardFilterKind) => void;
  onSelect: (idx: number) => void;
  onExecute: (idx: number, secondary: boolean) => void;
  onCopyColor?: (format: 'hex' | 'rgb' | 'hsl' | 'oklch') => void;
  previewScrollRef: (el: HTMLDivElement) => void;
}

export function SplitInspector(props: SplitInspectorProps) {
  let leftRef: HTMLDivElement | undefined;
  let rightScrollRef: HTMLDivElement | undefined;
  const pointerGuard = createPointerMoveGuard();
  const leftScroll = createScrollIndicator();
  const rightScroll = createScrollIndicator();

  createEffect(() => {
    const idx = props.selectedIndex;
    if (!leftRef) return;
    const el = leftRef.querySelector(`[data-split-idx="${idx}"]`) as HTMLElement | null;
    el?.scrollIntoView({ block: 'nearest' });
  });

  // Always reset preview scroll offset to top when switching items
  createEffect(() => {
    void props.preview?.id;
    if (rightScrollRef) {
      rightScrollRef.scrollTop = 0;
    }
  });

  onCleanup(() => {
    leftScroll.dispose();
    rightScroll.dispose();
  });

  return (
    <div class="split-stage">
      <div class="split-left-col">
        <Show when={props.isClipboard}>
          <div class="split-filter-bar" title={t().split.filterTabTip}>
            <For each={CLIPBOARD_FILTER_KINDS}>
              {(kind) => (
                <button
                  type="button"
                  tabIndex={-1}
                  class="split-filter-chip"
                  classList={{ active: (props.kindFilter ?? 'all') === kind }}
                  onClick={() => props.onKindFilterChange?.(kind)}
                >
                  {t().split.filters[kind]}
                </button>
              )}
            </For>
          </div>
        </Show>
        <div
          ref={leftRef}
          class="split-left scroll-area"
          onScroll={() => leftScroll.onScroll(leftRef)}
        >
          <Show
            when={props.items.length > 0}
            fallback={
              <div class="split-empty-state">{t().split.noEntries}</div>
            }
          >
            <For each={props.items}>
              {(item, i) => (
                <div
                  data-split-idx={i()}
                  class="split-item"
                  classList={{ selected: props.selectedIndex === i() }}
                  onMouseMove={(e) => {
                    if (pointerGuard.moved(e)) props.onSelect(i());
                  }}
                  onClick={(e) => props.onExecute(i(), e.metaKey)}
                >
                  <span class="split-item-icon">
                    <Show
                      when={item.color_hex}
                      fallback={<SplitKindIcon kind={item.kind} />}
                    >
                      {(hex) => (
                        <span
                          class="row-color-dot"
                          style={{ background: hex(), width: '11px', height: '11px' }}
                        />
                      )}
                    </Show>
                  </span>
                  <span class="split-item-title">{item.title}</span>
                  <span class="split-item-meta">
                    <Show when={item.pinned}>
                      <span class="split-item-pin-icon" title={t().split.pinned}>
                        <PinIcon />
                      </span>
                    </Show>
                    <Show when={item.time_label}>
                      <span class="split-item-time tabular">{item.time_label}</span>
                    </Show>
                  </span>
                </div>
              )}
            </For>
          </Show>
        </div>
      </div>

      <div class="split-right">
        <div
          ref={(el) => {
            rightScrollRef = el;
            props.previewScrollRef(el);
          }}
          class="split-preview-body scroll-area selectable-preview"
          classList={{ 'process-preview': !!props.isProcess }}
          onScroll={() => rightScroll.onScroll(rightScrollRef)}
        >
          <Show
            when={props.preview}
            fallback={
              <Show when={props.items.length === 0}>
                <div class="split-empty-preview">{t().split.nothingSelected}</div>
              </Show>
            }
          >
            {(prev) => (
              <Switch>
                <Match when={prev().body.preview_type === 'text'}>
                  {(() => {
                    const b = prev().body as { preview_type: 'text'; content: string; language: string | null };
                    return b.language ? (
                      <pre
                        class="split-code-preview"
                        innerHTML={highlightCode(b.content, b.language)}
                      />
                    ) : (
                      <pre class="split-text-preview">{b.content}</pre>
                    );
                  })()}
                </Match>
                <Match when={prev().body.preview_type === 'markdown'}>
                  {(() => {
                    const b = prev().body as { preview_type: 'markdown'; content: string };
                    return (
                      <div
                        class="markdown-body"
                        innerHTML={renderMarkdownHtml(b.content, false)}
                      />
                    );
                  })()}
                </Match>
                <Match when={prev().body.preview_type === 'image'}>
                  {(() => {
                    const b = prev().body as {
                      preview_type: 'image';
                      data_uri: string;
                      width: number;
                      height: number;
                    };
                    return (
                      <div class="split-image-wrap">
                        <Show
                          when={b.data_uri}
                          fallback={<span class="split-empty-preview">{t().split.imageUnavailable}</span>}
                        >
                          <img src={b.data_uri} alt="" draggable={false} />
                        </Show>
                      </div>
                    );
                  })()}
                </Match>
                <Match when={prev().body.preview_type === 'color'}>
                  {(() => {
                    const b = prev().body as {
                      preview_type: 'color';
                      color: { hex: string; rgb: string; hsl: string; oklch: string };
                    };
                    const formats: Array<{ fmt: 'hex' | 'rgb' | 'hsl' | 'oklch'; label: string; value: string }> = [
                      { fmt: 'hex', label: 'HEX', value: b.color.hex },
                      { fmt: 'rgb', label: 'RGB', value: b.color.rgb },
                      { fmt: 'hsl', label: 'HSL', value: b.color.hsl },
                      { fmt: 'oklch', label: 'OKLCH', value: b.color.oklch },
                    ];
                    return (
                      <div class="color-preview-wrap">
                        <div class="color-swatch-frame">
                          <div class="color-swatch-large" style={{ background: b.color.hex }} />
                        </div>
                        <div class="color-table tabular">
                          <For each={formats}>
                            {(row) => (
                              <button
                                type="button"
                                class="color-row color-row-btn"
                                tabIndex={-1}
                                title={t().split.copyColor(row.label)}
                                onClick={() => props.onCopyColor?.(row.fmt)}
                              >
                                <span class="color-row-key">{row.label}</span>
                                <span class="color-row-right">
                                  <span class="color-row-val">{row.value}</span>
                                  <span class="color-row-copy">
                                    <CopyIcon />
                                  </span>
                                </span>
                              </button>
                            )}
                          </For>
                        </div>
                      </div>
                    );
                  })()}
                </Match>
              </Switch>
            )}
          </Show>
        </div>

        <Show when={props.preview}>
          {(prev) => (
            <div class="split-meta-table tabular">
              <div class="split-meta-row">
                <span class="split-meta-key">
                  {props.isProcess ? t().split.metaPid : t().split.metaSource}
                </span>
                <span class="split-meta-val">{prev().meta.source_label}</span>
              </div>
              <div class="split-meta-row">
                <span class="split-meta-key">
                  {props.isProcess ? t().split.metaMemory : t().split.metaRecorded}
                </span>
                <span class="split-meta-val">{prev().meta.time_label}</span>
              </div>
              <div class="split-meta-row">
                <span class="split-meta-key">
                  {props.isProcess ? t().split.metaThreads : t().split.metaSize}
                </span>
                <span class="split-meta-val">{prev().meta.size_label}</span>
              </div>
            </div>
          )}
        </Show>
      </div>
    </div>
  );
}
