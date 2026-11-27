import { For, Show, createEffect } from 'solid-js';
import type { ViewMode } from '../types/ipc';

interface HeaderBarProps {
  mode: ViewMode;
  query: string;
  onQueryChange: (q: string) => void;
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
  onSlotFocus: (idx: number) => void;
  onSlotChange: (name: string, val: string) => void;
  onSlotExitBack: () => void;
  onSlotSubmit: (secondary: boolean) => void;
  inputRef: (el: HTMLInputElement) => void;
}

export function HeaderBar(props: HeaderBarProps) {
  let slotInputEls: HTMLInputElement[] = [];

  createEffect(() => {
    if (props.mode === 'slots') {
      const idx = props.focusedSlotIdx;
      queueMicrotask(() => {
        slotInputEls[idx]?.focus();
      });
    }
  });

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
      </Show>

      <Show when={props.mode === 'split'}>
        <span class="header-capsule">{props.splitTitle}</span>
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
      </Show>

      <Show when={props.mode === 'canvas'}>
        <span class="header-capsule">{props.canvasBadge}</span>
        <Show
          when={!props.isStreaming}
          fallback={
            <div style={{ flex: 1 }} />
          }
        >
          <input
            ref={props.inputRef}
            class="header-input followup"
            type="text"
            spellcheck={false}
            autocomplete="off"
            placeholder="Type follow-up instruction and press ↵…"
            value={props.followup}
            onInput={(e) => props.onFollowupChange(e.currentTarget.value)}
            onKeyDown={(e) => {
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
        <span class="header-capsule">Uninstall</span>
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
      </Show>

      <Show when={props.mode === 'settings'}>
        <span class="header-capsule">Settings (Beck)</span>
        <span class="header-capsule-muted" style={{ 'font-size': '12.5px' }}>
          Saved to ~/.config/beck/config.toml
        </span>
      </Show>

      <Show when={props.mode === 'stats'}>
        <span class="header-capsule">Stats &amp; Wrapped</span>
        <span class="header-capsule-muted" style={{ 'font-size': '12.5px' }}>
          Local-first telemetry in ~/Library/Application Support/beck/state.db
        </span>
      </Show>

      <Show when={props.mode === 'slots'}>
        <span class="header-capsule">{props.slotTitle}</span>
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
