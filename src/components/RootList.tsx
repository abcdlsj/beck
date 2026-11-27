import { For, Show, createEffect, createSignal } from 'solid-js';
import type { CalcResult, FallbackRow, ProjectedItem } from '../types/ipc';
import { assetUrl } from '../lib/tauri';
import { ArrowRightIcon, KindIcon } from './Icons';

function AppIconImg(props: { src: string; kind: ProjectedItem['kind'] }) {
  const [failed, setFailed] = createSignal(false);
  return (
    <Show when={!failed()} fallback={<KindIcon kind={props.kind} />}>
      <img
        class="row-app-icon"
        src={props.src}
        alt=""
        draggable={false}
        onError={() => setFailed(true)}
      />
    </Show>
  );
}

interface RootListProps {
  calc: CalcResult | null;
  items: ProjectedItem[];
  fallbackRows: FallbackRow[];
  selectedIndex: number;
  cmdHeld: boolean;
  onSelect: (idx: number) => void;
  onExecuteIndex: (idx: number, secondary: boolean) => void;
}

export function RootList(props: RootListProps) {
  let listRef: HTMLDivElement | undefined;
  let scrollTimer: number | undefined;

  const hasCalc = () => props.calc !== null;

  createEffect(() => {
    const idx = props.selectedIndex;
    if (!listRef) return;
    const el = listRef.querySelector(`[data-row-idx="${idx}"]`) as HTMLElement | null;
    if (el) {
      el.scrollIntoView({ block: 'nearest' });
    }
  });

  const handleScroll = () => {
    if (!listRef) return;
    listRef.classList.add('is-scrolling');
    window.clearTimeout(scrollTimer);
    scrollTimer = window.setTimeout(() => listRef?.classList.remove('is-scrolling'), 450);
  };

  return (
    <div ref={listRef} class="root-list scroll-area" onScroll={handleScroll}>
      <Show when={props.calc}>
        {(calc) => (
          <div
            data-row-idx="0"
            class="calc-card"
            classList={{ selected: props.selectedIndex === 0 }}
            onMouseEnter={() => props.onSelect(0)}
            onClick={(e) => props.onExecuteIndex(0, e.metaKey)}
          >
            <div class="calc-side">
              <div class="calc-input-norm tabular">{calc().input_normalized}</div>
              <div class="calc-label" classList={{ warning: !!calc().warning }}>
                {calc().warning ?? calc().category_label}
              </div>
            </div>
            <div class="calc-arrow">
              <ArrowRightIcon />
            </div>
            <div class="calc-side right">
              <div class="calc-result tabular">{calc().result_primary}</div>
              <Show when={calc().detail_secondary}>
                {(detail) => <div class="calc-detail tabular">{detail()}</div>}
              </Show>
            </div>
          </div>
        )}
      </Show>

      <For each={props.items}>
        {(item, i) => {
          const rowIndex = () => (hasCalc() ? i() + 1 : i());
          const iconSrc = () => assetUrl(item.icon_path);
          return (
            <div
              data-row-idx={rowIndex()}
              class="list-row"
              classList={{ selected: props.selectedIndex === rowIndex() }}
              onMouseEnter={() => props.onSelect(rowIndex())}
              onClick={(e) => props.onExecuteIndex(rowIndex(), e.metaKey)}
            >
              <div class="row-icon-slot">
                <Show
                  when={iconSrc()}
                  fallback={
                    <Show
                      when={item.color_hex}
                      fallback={<KindIcon kind={item.kind} />}
                    >
                      {(hex) => (
                        <span
                          class="row-color-dot"
                          style={{ background: hex() }}
                        />
                      )}
                    </Show>
                  }
                >
                  {(src) => <AppIconImg src={src()} kind={item.kind} />}
                </Show>
              </div>

              <div class="row-text-area">
                <span class="row-title">{item.title}</span>
                <span class="row-subtitle tabular">{item.subtitle}</span>
              </div>

              <div class="row-meta-right">
                <Show
                  when={props.cmdHeld && rowIndex() < 8}
                  fallback={
                    <>
                      <Show when={item.pinned_alias}>
                        {(alias) => <span class="row-alias-badge">{alias()}</span>}
                      </Show>
                      <span class="row-type-badge tabular">{item.badge}</span>
                    </>
                  }
                >
                  <span class="row-cmd-index tabular">⌘{rowIndex() + 1}</span>
                </Show>
              </div>
            </div>
          );
        }}
      </For>

      <Show when={props.fallbackRows.length > 0}>
        <For each={props.fallbackRows}>
          {(row, i) => (
            <div
              data-row-idx={i()}
              class="list-row"
              classList={{ selected: props.selectedIndex === i() }}
              onMouseEnter={() => props.onSelect(i())}
              onClick={() => props.onExecuteIndex(i(), false)}
            >
              <div class="row-icon-slot">
                <KindIcon kind={row.kind === 'web' ? 'web' : 'prompt'} />
              </div>
              <div class="row-text-area">
                <span class="row-title">{row.title}</span>
                <span class="row-subtitle">{row.subtitle}</span>
              </div>
              <div class="row-meta-right">
                <span class="row-type-badge">{row.badge}</span>
              </div>
            </div>
          )}
        </For>
      </Show>
    </div>
  );
}
