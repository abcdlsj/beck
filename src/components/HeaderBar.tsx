import { For, Show, createEffect } from 'solid-js';
import type { ViewMode } from '../types/ipc';
import { isImeComposing } from '../lib/ui';
import { ChevronLeftIcon, ClearIcon } from './Icons';

interface HeaderBarProps {
  mode: ViewMode;
  query: string;
  onQueryChange: (q: string) => void;
  onBack: () => void;
  splitTitle: string;
  canvasBadge: string;
  isStreaming: boolean;
  waitingFirstToken: boolean;
  elapsedSec: string;
  followup: string;
  onFollowupChange: (v: string) => void;
  onFollowupSubmit: () => void;
  slotTitle: string;
  slotNames: string[];
  slotValues: Record<string, string>;
  focusedSlotIdx: number;
  slotFocusTick: number;
  onSlotFocus: (idx: number) => void;
  onSlotChange: (name: string, val: string) => void;
  onSlotExitBack: () => void;
  onSlotSubmit: (secondary: boolean) => void;
  inputRef: (el: HTMLInputElement) => void;
}

export function HeaderBar(props: HeaderBarProps) {
  let slotInputEls: HTMLInputElement[] = [];

  createEffect(() => {
    void props.slotFocusTick;
    if (props.mode === 'slots') {
      const idx = props.focusedSlotIdx;
      queueMicrotask(() => {
        const el = slotInputEls[idx];
        el?.focus();
        el?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      });
    }
  });

  const renderClearBtn = () => (
    <Show when={props.query.length > 0}>
      <button
        type="button"
        class="header-clear-btn"
        tabIndex={-1}
        title="Clear (Esc)"
        aria-label="Clear query"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => props.onQueryChange('')}
      >
        <ClearIcon />
      </button>
    </Show>
  );

  return (
    <header class="header-bar">
      <Show when={props.mode === 'root'}>
        <input
          ref={props.inputRef}
          class="header-input"
          type="text"
          spellcheck={false}
          autocomplete="off"
          placeholder="Search apps, commands, :port, or calculate…"
          value={props.query}
          onInput={(e) => props.onQueryChange(e.currentTarget.value)}
        />
        {renderClearBtn()}
      </Show>

      <Show when={props.mode === 'split'}>
        <button
          type="button"
          class="header-capsule header-capsule-btn"
          tabIndex={-1}
          title="Back to search (Esc)"
          onClick={props.onBack}
        >
          <ChevronLeftIcon />
          <span>{props.splitTitle}</span>
        </button>
        <input
          ref={props.inputRef}
          class="header-input"
          type="text"
          spellcheck={false}
          autocomplete="off"
          placeholder={`Filter ${props.splitTitle.toLowerCase()}…`}
          value={props.query}
          onInput={(e) => props.onQueryChange(e.currentTarget.value)}
        />
        {renderClearBtn()}
      </Show>

      <Show when={props.mode === 'canvas'}>
        <button
          type="button"
          class="header-capsule header-capsule-btn"
          tabIndex={-1}
          title={props.isStreaming ? 'Stop streaming (Esc)' : 'Back to search (Esc)'}
          onClick={props.onBack}
        >
          <ChevronLeftIcon />
          <span>{props.canvasBadge}</span>
        </button>
        <Show when={!props.isStreaming} fallback={<div style={{ flex: 1 }} />}>
          <input
            ref={props.inputRef}
            class="header-input followup"
            type="text"
            spellcheck={false}
            autocomplete="off"
            placeholder="Follow-up instruction (↵ to send, empty ↵ to copy)…"
            value={props.followup}
            onInput={(e) => props.onFollowupChange(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (isImeComposing(e)) return;
              if (e.key === 'Enter' && !e.metaKey && props.followup.trim().length > 0) {
                e.preventDefault();
                e.stopPropagation();
                props.onFollowupSubmit();
              }
            }}
          />
        </Show>
        <Show when={props.waitingFirstToken}>
          <span class="stream-status-pill tabular">
            <span class="breathing-dot" />
            <span>{props.elapsedSec}s</span>
          </span>
        </Show>
      </Show>

      <Show when={props.mode === 'uninstall'}>
        <button
          type="button"
          class="header-capsule header-capsule-btn"
          tabIndex={-1}
          title="Back to search (Esc)"
          onClick={props.onBack}
        >
          <ChevronLeftIcon />
          <span>Uninstall</span>
        </button>
        <input
          ref={props.inputRef}
          class="header-input"
          type="text"
          spellcheck={false}
          autocomplete="off"
          placeholder="Filter applications to uninstall…"
          value={props.query}
          onInput={(e) => props.onQueryChange(e.currentTarget.value)}
        />
        {renderClearBtn()}
      </Show>

      <Show when={props.mode === 'settings'}>
        <button
          type="button"
          class="header-capsule header-capsule-btn"
          tabIndex={-1}
          title="Back to search (Esc)"
          onClick={props.onBack}
        >
          <ChevronLeftIcon />
          <span>Settings (Beck)</span>
        </button>
        <span class="header-subtitle">~/.config/beck/config.toml</span>
      </Show>

      <Show when={props.mode === 'stats'}>
        <button
          type="button"
          class="header-capsule header-capsule-btn"
          tabIndex={-1}
          title="Back to search (Esc)"
          onClick={props.onBack}
        >
          <ChevronLeftIcon />
          <span>Stats &amp; Wrapped</span>
        </button>
        <span class="header-subtitle">Local-first telemetry · state.db</span>
      </Show>

      <Show when={props.mode === 'slots'}>
        <button
          type="button"
          class="header-capsule header-capsule-btn"
          tabIndex={-1}
          title="Back to search (Esc)"
          onClick={props.onSlotExitBack}
        >
          <ChevronLeftIcon />
          <span>{props.slotTitle}</span>
        </button>
        <div class="slots-row">
          <For each={props.slotNames}>
            {(name, i) => (
              <label
                class="slot-input-wrap"
                classList={{ focused: props.focusedSlotIdx === i() }}
              >
                <span class="slot-label">{name}</span>
                <input
                  ref={(el) => {
                    slotInputEls[i()] = el;
                  }}
                  class="slot-input"
                  type="text"
                  spellcheck={false}
                  autocomplete="off"
                  placeholder="value"
                  value={props.slotValues[name] ?? ''}
                  onFocus={() => props.onSlotFocus(i())}
                  onInput={(e) => props.onSlotChange(name, e.currentTarget.value)}
                  onKeyDown={(e) => {
                    if (isImeComposing(e)) return;
                    if (e.key === 'Tab') {
                      e.preventDefault();
                      e.stopPropagation();
                      const len = props.slotNames.length;
                      const next = e.shiftKey
                        ? (i() - 1 + len) % len
                        : (i() + 1) % len;
                      props.onSlotFocus(next);
                      slotInputEls[next]?.focus();
                    } else if (
                      e.key === 'Backspace' &&
                      i() === 0 &&
                      (props.slotValues[name] ?? '') === ''
                    ) {
                      e.preventDefault();
                      e.stopPropagation();
                      props.onSlotExitBack();
                    } else if (e.key === 'Enter') {
                      e.preventDefault();
                      e.stopPropagation();
                      props.onSlotSubmit(e.metaKey);
                    }
                  }}
                />
              </label>
            )}
          </For>
        </div>
      </Show>
    </header>
  );
}
