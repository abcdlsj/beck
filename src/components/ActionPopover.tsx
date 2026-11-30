import { For, Show, createEffect, createMemo, createSignal, onCleanup, onMount } from 'solid-js';
import type { SecondaryAction } from '../types/ipc';
import { createPointerMoveGuard, createScrollIndicator, isImeComposing } from '../lib/ui';
import { t } from '../lib/i18n';
import { Keycap } from './Keycap';

interface ActionPopoverProps {
  open: boolean;
  actions: SecondaryAction[];
  currentAlias?: string | null;
  onExecute: (action: SecondaryAction, extra?: string) => void;
  onClose: () => void;
}

export function ActionPopover(props: ActionPopoverProps) {
  const [filter, setFilter] = createSignal('');
  const [selectedIdx, setSelectedIdx] = createSignal(0);
  const [aliasMode, setAliasMode] = createSignal(false);
  const [aliasInput, setAliasInput] = createSignal('');

  let popoverEl: HTMLDivElement | undefined;
  let filterEl: HTMLInputElement | undefined;
  let aliasEl: HTMLInputElement | undefined;
  let listEl: HTMLDivElement | undefined;

  const pointerGuard = createPointerMoveGuard();
  const scrollInd = createScrollIndicator();

  const filtered = createMemo(() => {
    const q = filter().trim().toLowerCase();
    if (!q) return props.actions;
    return props.actions.filter((a) => a.title.toLowerCase().includes(q));
  });

  createEffect(() => {
    if (props.open) {
      setFilter('');
      setSelectedIdx(0);
      setAliasMode(false);
      setAliasInput(props.currentAlias ?? '');
      pointerGuard.reset();
      queueMicrotask(() => filterEl?.focus());
      requestAnimationFrame(() => filterEl?.focus());
    }
  });

  createEffect(() => {
    const len = filtered().length;
    if (selectedIdx() >= len) {
      setSelectedIdx(Math.max(0, len - 1));
    }
  });

  createEffect(() => {
    if (!props.open || aliasMode() || !listEl) return;
    const idx = selectedIdx();
    const row = listEl.querySelector(`[data-act-idx="${idx}"]`) as HTMLElement | null;
    row?.scrollIntoView({ block: 'nearest' });
  });

  const triggerAction = (act: SecondaryAction | undefined) => {
    if (!act) return;
    if (act.id === 'pin_alias') {
      setAliasInput(props.currentAlias ?? '');
      setAliasMode(true);
      queueMicrotask(() => {
        aliasEl?.focus();
        aliasEl?.select();
      });
      requestAnimationFrame(() => {
        aliasEl?.focus();
        aliasEl?.select();
      });
      return;
    }
    props.onExecute(act);
  };

  const handleWindowMouseDown = (e: MouseEvent) => {
    if (!props.open) return;
    const target = e.target as HTMLElement | null;
    if (!target) return;
    if (popoverEl?.contains(target)) return;
    if (target.closest('[data-popover-trigger="true"]')) return;
    props.onClose();
  };

  const handleWindowKeyDown = (e: KeyboardEvent) => {
    if (!props.open) return;
    if (isImeComposing(e)) return;

    // ⌘K closes popover cleanly (handled by App.tsx too, skip double handling)
    if (e.metaKey && e.key.toLowerCase() === 'k') return;

    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (aliasMode()) {
        setAliasMode(false);
        queueMicrotask(() => filterEl?.focus());
      } else {
        props.onClose();
      }
      return;
    }

    if (aliasMode()) {
      if (e.key === 'Enter') {
        e.preventDefault();
        e.stopPropagation();
        const val = aliasInput().trim();
        if (val) {
          props.onExecute(
            { id: 'pin_alias', title: 'Pin Alias', shortcut: null, danger: false },
            val,
          );
        }
      }
      return;
    }

    const list = filtered();
    const isDown =
      e.key === 'ArrowDown' || (e.ctrlKey && (e.key === 'n' || e.key === 'j'));
    const isUp =
      e.key === 'ArrowUp' || (e.ctrlKey && (e.key === 'p' || e.key === 'k'));

    if (isDown) {
      e.preventDefault();
      e.stopPropagation();
      if (list.length > 0) setSelectedIdx((i) => (i + 1) % list.length);
    } else if (isUp) {
      e.preventDefault();
      e.stopPropagation();
      if (list.length > 0) setSelectedIdx((i) => (i - 1 + list.length) % list.length);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      e.stopPropagation();
      triggerAction(list[selectedIdx()]);
    }
  };

  onMount(() => {
    window.addEventListener('keydown', handleWindowKeyDown, true);
    window.addEventListener('mousedown', handleWindowMouseDown, true);
    onCleanup(() => {
      window.removeEventListener('keydown', handleWindowKeyDown, true);
      window.removeEventListener('mousedown', handleWindowMouseDown, true);
      scrollInd.dispose();
    });
  });

  return (
    <Show when={props.open}>
      <div ref={popoverEl} class="action-popover">
        <Show
          when={!aliasMode()}
          fallback={
            <div class="alias-prompt-bar">
              <div class="alias-prompt-label">{t().popover.aliasPrompt}</div>
              <input
                ref={aliasEl}
                class="alias-prompt-input"
                type="text"
                spellcheck={false}
                autocomplete="off"
                placeholder={t().popover.aliasPlaceholder}
                value={aliasInput()}
                onInput={(e) => setAliasInput(e.currentTarget.value)}
              />
              <div class="alias-prompt-hint">
                <span>
                  <Keycap value="↵" /> {t().common.save}
                </span>
                <span>
                  <Keycap value="⎋" /> {t().common.back}
                </span>
              </div>
            </div>
          }
        >
          <input
            ref={filterEl}
            class="action-popover-filter"
            type="text"
            spellcheck={false}
            autocomplete="off"
            placeholder={t().popover.filterPlaceholder}
            value={filter()}
            onInput={(e) => {
              setFilter(e.currentTarget.value);
              setSelectedIdx(0);
            }}
          />
          <div
            ref={listEl}
            class="action-popover-list scroll-area"
            onScroll={() => scrollInd.onScroll(listEl)}
          >
            <Show
              when={filtered().length > 0}
              fallback={<div class="action-popover-empty">{t().popover.noActions}</div>}
            >
              <For each={filtered()}>
                {(act, i) => (
                  <div
                    data-act-idx={i()}
                    class="action-popover-item"
                    classList={{
                      selected: selectedIdx() === i(),
                      danger: act.danger,
                    }}
                    onMouseMove={(e) => {
                      if (pointerGuard.moved(e)) setSelectedIdx(i());
                    }}
                    onClick={() => triggerAction(act)}
                  >
                    <span class="action-popover-title">{act.title}</span>
                    <Show when={act.shortcut}>
                      {(sc) => <Keycap value={sc()} />}
                    </Show>
                  </div>
                )}
              </For>
            </Show>
          </div>
        </Show>
      </div>
    </Show>
  );
}
