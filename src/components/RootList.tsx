import { For, Show, createEffect, onCleanup } from 'solid-js';
import type { CalcResult, FallbackRow, ProjectedItem } from '../types/ipc';
import { assetUrl } from '../lib/tauri';
import { createPointerMoveGuard, createScrollIndicator } from '../lib/ui';
import { localizeBadge, localizeProjectedItem, t } from '../lib/i18n';
import { AppIconImg, ArrowRightIcon, KindIcon } from './Icons';

interface RootListProps {
  calc: CalcResult | null;
  items: ProjectedItem[];
  fallbackRows: FallbackRow[];
  isPortMode: boolean;
  query: string;
  selectedIndex: number;
  armedConfirmId?: string | null;
  cmdHeld: boolean;
  dimmed?: boolean;
  onSelect: (idx: number) => void;
  onExecuteIndex: (idx: number, secondary: boolean) => void;
}

export function RootList(props: RootListProps) {
  let listRef: HTMLDivElement | undefined;
  const pointerGuard = createPointerMoveGuard();
  const scrollInd = createScrollIndicator();

  const hasCalc = () => props.calc !== null;

  createEffect(() => {
    const idx = props.selectedIndex;
    if (!listRef) return;
    const el = listRef.querySelector(`[data-row-idx="${idx}"]`) as HTMLElement | null;
    if (el) {
      el.scrollIntoView({ block: 'nearest' });
    }
  });

  onCleanup(() => scrollInd.dispose());

  return (
    <div
      ref={listRef}
      class="root-list scroll-area"
      classList={{ dimmed: !!props.dimmed }}
      onScroll={() => scrollInd.onScroll(listRef)}
    >
      <Show when={props.calc}>
        {(calc) => (
          <div
            data-row-idx="0"
            class="calc-card"
            classList={{ selected: props.selectedIndex === 0 }}
            onMouseMove={(e) => {
              if (pointerGuard.moved(e)) props.onSelect(0);
            }}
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
              <div class="calc-result-row">
                <div class="calc-result tabular">{calc().result_primary}</div>
                <Show when={props.cmdHeld}>
                  <span class="row-cmd-index tabular">⌘1</span>
                </Show>
              </div>
              <Show when={calc().detail_secondary}>
                {(detail) => <div class="calc-detail tabular">{detail()}</div>}
              </Show>
            </div>
          </div>
        )}
      </Show>

      <For each={props.items}>
        {(rawItem, i) => {
          const item = () => localizeProjectedItem(rawItem);
          const rowIndex = () => (hasCalc() ? i() + 1 : i());
          const iconSrc = () => assetUrl(item().icon_path);
          const isArmed = () => props.armedConfirmId === item().id;
          return (
            <div
              data-row-idx={rowIndex()}
              class="list-row"
              classList={{
                selected: props.selectedIndex === rowIndex(),
                'confirm-armed': isArmed(),
              }}
              onMouseMove={(e) => {
                if (pointerGuard.moved(e)) props.onSelect(rowIndex());
              }}
              onClick={(e) => props.onExecuteIndex(rowIndex(), e.metaKey)}
            >
              <div class="row-icon-slot">
                <Show
                  when={iconSrc()}
                  fallback={
                    <Show
                      when={item().color_hex}
                      fallback={<KindIcon kind={item().kind} itemId={item().id} />}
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
                  {(src) => <AppIconImg src={src()} kind={item().kind} />}
                </Show>
              </div>

              <div class="row-text-area">
                <span class="row-title">{item().title}</span>
                <span class="row-subtitle tabular">{item().subtitle}</span>
              </div>

              <div class="row-meta-right">
                <Show
                  when={isArmed()}
                  fallback={
                    <Show
                      when={props.cmdHeld && rowIndex() < 8}
                      fallback={
                        <>
                          <Show when={item().arg_slots.length > 0}>
                            <span class="row-slot-badge tabular" title={t().root.paramsTitle(item().arg_slots)}>
                              ⇥ {item().arg_slots.length}
                            </span>
                          </Show>
                          <Show when={item().pinned_alias}>
                            {(alias) => <span class="row-alias-badge">{alias()}</span>}
                          </Show>
                          <span class="row-type-badge tabular">{item().badge}</span>
                        </>
                      }
                    >
                      <span class="row-cmd-index tabular">⌘{rowIndex() + 1}</span>
                    </Show>
                  }
                >
                  <span class="row-confirm-badge tabular">{t().root.confirmBadge}</span>
                </Show>
              </div>
            </div>
          );
        }}
      </For>

      <Show when={props.isPortMode && props.items.length === 0}>
        <div class="list-empty-state tabular">
          {props.query.trim().length > 1
            ? t().root.noPortMatching(props.query.trim())
            : t().root.noPortsDetected}
        </div>
      </Show>

      <Show when={props.fallbackRows.length > 0}>
        <For each={props.fallbackRows}>
          {(row, i) => (
            <div
              data-row-idx={i()}
              class="list-row"
              classList={{ selected: props.selectedIndex === i() }}
              onMouseMove={(e) => {
                if (pointerGuard.moved(e)) props.onSelect(i());
              }}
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
                <Show
                  when={props.cmdHeld && i() < 8}
                  fallback={<span class="row-type-badge">{localizeBadge(row.badge)}</span>}
                >
                  <span class="row-cmd-index tabular">⌘{i() + 1}</span>
                </Show>
              </div>
            </div>
          )}
        </For>
      </Show>
    </div>
  );
}
