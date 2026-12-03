import { For, Show, createEffect } from 'solid-js';
import type { ViewMode } from '../types/ipc';
import { isImeComposing } from '../lib/ui';
import { t } from '../lib/i18n';
import { ChevronLeftIcon, ClearIcon } from './Icons';

interface HeaderBarProps {
  mode: ViewMode;
  query: string;
  onQueryChange: (q: string) => void;
  onBack: () => void;
  onboardingStep?: number;
  onOnboardingStepChange?: (step: number) => void;
  splitTitle: string;
  splitPlaceholder?: string;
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
        title={t().header.clearTitle}
        aria-label={t().common.clear}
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
          placeholder={t().header.searchPlaceholder}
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
          title={t().header.backToSearchTitle}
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
          placeholder={props.splitPlaceholder ?? t().header.filterPlaceholder(props.splitTitle)}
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
          title={props.isStreaming ? t().header.stopStreamingTitle : t().header.backToSearchTitle}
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
            placeholder={t().header.followupPlaceholder}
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
          title={t().header.backToSearchTitle}
          onClick={props.onBack}
        >
          <ChevronLeftIcon />
          <span>{t().header.uninstallBadge}</span>
        </button>
        <input
          ref={props.inputRef}
          class="header-input"
          type="text"
          spellcheck={false}
          autocomplete="off"
          placeholder={t().header.uninstallPlaceholder}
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
          title={t().header.backToSearchTitle}
          onClick={props.onBack}
        >
          <ChevronLeftIcon />
          <span>{t().header.settingsTitle}</span>
        </button>
        <span class="header-subtitle">~/.config/beck/config.toml</span>
      </Show>

      <Show when={props.mode === 'onboarding'}>
        <button
          type="button"
          class="header-capsule header-capsule-btn"
          tabIndex={-1}
          title={t().header.finishOnboardingTitle}
          onClick={props.onBack}
        >
          <span>{t().header.welcomeTitle}</span>
        </button>
        <div class="onboarding-step-tabs" role="tablist">
          <For each={t().onboarding.steps}>
            {(st, idx) => (
              <button
                type="button"
                role="tab"
                aria-selected={(props.onboardingStep ?? 0) === idx()}
                class="onboarding-step-tab"
                classList={{
                  active: (props.onboardingStep ?? 0) === idx(),
                  done: (props.onboardingStep ?? 0) > idx(),
                }}
                onClick={() => props.onOnboardingStepChange?.(idx())}
              >
                {st.label}
              </button>
            )}
          </For>
        </div>
      </Show>

      <Show when={props.mode === 'stats'}>
        <button
          type="button"
          class="header-capsule header-capsule-btn"
          tabIndex={-1}
          title={t().header.backToSearchTitle}
          onClick={props.onBack}
        >
          <ChevronLeftIcon />
          <span>{t().header.statsTitle}</span>
        </button>
        <span class="header-subtitle">{t().header.statsSubtitle}</span>
      </Show>

      <Show when={props.mode === 'slots'}>
        <button
          type="button"
          class="header-capsule header-capsule-btn"
          tabIndex={-1}
          title={t().header.backToSearchTitle}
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
                  placeholder={t().header.slotPlaceholder}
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
