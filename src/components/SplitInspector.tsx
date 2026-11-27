import { For, Match, Show, Switch, createEffect } from 'solid-js';
import type { SplitListItem, SplitPreviewResponse } from '../types/ipc';
import { highlightCode, renderMarkdownHtml } from '../lib/markdown';

interface SplitInspectorProps {
  items: SplitListItem[];
  selectedIndex: number;
  preview: SplitPreviewResponse | null;
  onSelect: (idx: number) => void;
  onExecute: (idx: number, copyOnly: boolean) => void;
  previewScrollRef: (el: HTMLDivElement) => void;
}

export function SplitInspector(props: SplitInspectorProps) {
  let leftRef: HTMLDivElement | undefined;

  createEffect(() => {
    const idx = props.selectedIndex;
    if (!leftRef) return;
    const el = leftRef.querySelector(`[data-split-idx="${idx}"]`) as HTMLElement | null;
    el?.scrollIntoView({ block: 'nearest' });
  });

  return (
    <div class="split-stage">
      <div ref={leftRef} class="split-left scroll-area">
        <Show
          when={props.items.length > 0}
          fallback={
            <div style={{ padding: '14px 12px', color: 'var(--text-tertiary)', 'font-size': '12.5px' }}>
              No matching entries
            </div>
          }
        >
          <For each={props.items}>
            {(item, i) => (
              <div
                data-split-idx={i()}
                class="split-item"
                classList={{ selected: props.selectedIndex === i() }}
                onMouseEnter={() => props.onSelect(i())}
                onClick={(e) => props.onExecute(i(), e.metaKey)}
              >
                <Show when={item.color_hex}>
                  {(hex) => <span class="row-color-dot" style={{ background: hex(), width: '11px', height: '11px' }} />}
                </Show>
                <span class="split-item-title">{item.title}</span>
                <Show when={item.pinned}>
                  <span class="split-item-pin" title="Pinned" />
                </Show>
              </div>
            )}
          </For>
        </Show>
      </div>

      <div class="split-right">
        <div ref={props.previewScrollRef} class="split-preview-body scroll-area selectable-preview">
          <Show when={props.preview}>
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
                        <Show when={b.data_uri}>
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
                    return (
                      <div class="color-preview-wrap">
                        <div class="color-swatch-large" style={{ background: b.color.hex }} />
                        <div class="color-table tabular">
                          <div class="color-row">
                            <span class="color-row-key">HEX</span>
                            <span class="color-row-val">{b.color.hex}</span>
                          </div>
                          <div class="color-row">
                            <span class="color-row-key">RGB</span>
                            <span class="color-row-val">{b.color.rgb}</span>
                          </div>
                          <div class="color-row">
                            <span class="color-row-key">HSL</span>
                            <span class="color-row-val">{b.color.hsl}</span>
                          </div>
                          <div class="color-row">
                            <span class="color-row-key">OKLCH</span>
                            <span class="color-row-val">{b.color.oklch}</span>
                          </div>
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
                <span class="split-meta-key">Source</span>
                <span class="split-meta-val">{prev().meta.source_label}</span>
              </div>
              <div class="split-meta-row">
                <span class="split-meta-key">Recorded</span>
                <span class="split-meta-val">{prev().meta.time_label}</span>
              </div>
              <div class="split-meta-row">
                <span class="split-meta-key">Size</span>
                <span class="split-meta-val">{prev().meta.size_label}</span>
              </div>
            </div>
          )}
        </Show>
      </div>
    </div>
  );
}
