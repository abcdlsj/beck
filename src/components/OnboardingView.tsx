import { For, Show, createEffect, createSignal, onCleanup, onMount } from 'solid-js';
import type {
  LanguagePref,
  SettingsPatch,
  SettingsSnapshot,
  SystemPermissionsStatus,
} from '../types/ipc';
import { createScrollIndicator, isImeComposing } from '../lib/ui';
import {
  formatHeldModifiers,
  formatHotkeyDisplay,
  keyEventToSpec,
} from '../lib/hotkey';
import { languagePref, locale, t } from '../lib/i18n';

export const ONBOARDING_STEP_COUNT = 4;

interface OnboardingViewProps {
  step: number;
  settings: SettingsSnapshot;
  permissions: SystemPermissionsStatus;
  onUpdateSettings: (patch: SettingsPatch) => void;
  onRefreshPermissions: () => void;
  onRequestAccessibility: () => void;
  onOpenAccessibilitySettings: () => void;
  onOpenKeyboardShortcuts: () => void;
  onRecordingChange: (recording: boolean) => void;
}

export function OnboardingView(props: OnboardingViewProps) {
  const [recording, setRecording] = createSignal(false);
  const [recordHint, setRecordHint] = createSignal('');
  let stageEl: HTMLDivElement | undefined;
  let recorderBtnEl: HTMLButtonElement | undefined;
  const scrollInd = createScrollIndicator();

  const startRecording = () => {
    setRecording(true);
    setRecordHint('');
    props.onRecordingChange(true);
  };

  const stopRecording = () => {
    setRecording(false);
    setRecordHint('');
    props.onRecordingChange(false);
  };

  createEffect(() => {
    if (props.step !== 2 && recording()) {
      stopRecording();
    }
  });

  // Poll Accessibility & CGEventTap status live while on Permissions step (Step 1)
  createEffect(() => {
    if (props.step !== 1) return;
    props.onRefreshPermissions();
    const timer = window.setInterval(() => {
      props.onRefreshPermissions();
    }, 1200);
    onCleanup(() => window.clearInterval(timer));
  });

  const handleRecordKeyDown = (e: KeyboardEvent) => {
    if (!recording()) return;
    if (isImeComposing(e)) return;
    e.preventDefault();
    e.stopPropagation();

    if (e.key === 'Escape') {
      stopRecording();
      return;
    }

    if (['Meta', 'Alt', 'Control', 'Shift'].includes(e.key)) {
      setRecordHint(formatHeldModifiers(e));
      return;
    }

    const spec = keyEventToSpec(e);
    if (spec) {
      stopRecording();
      props.onUpdateSettings({ hotkey: spec });
    } else {
      setRecordHint(t().settings.hotkeyIncludeMod);
    }
  };

  const handleRecordKeyUp = (e: KeyboardEvent) => {
    if (!recording()) return;
    if (['Meta', 'Alt', 'Control', 'Shift'].includes(e.key)) {
      setRecordHint(formatHeldModifiers(e));
    }
  };

  const handleOutsideMouseDown = (e: MouseEvent) => {
    if (!recording()) return;
    const target = e.target as Node | null;
    if (target && recorderBtnEl?.contains(target)) return;
    stopRecording();
  };

  onMount(() => {
    window.addEventListener('keydown', handleRecordKeyDown, true);
    window.addEventListener('keyup', handleRecordKeyUp, true);
    window.addEventListener('mousedown', handleOutsideMouseDown, true);
    onCleanup(() => {
      window.removeEventListener('keydown', handleRecordKeyDown, true);
      window.removeEventListener('keyup', handleRecordKeyUp, true);
      window.removeEventListener('mousedown', handleOutsideMouseDown, true);
      scrollInd.dispose();
      props.onRecordingChange(false);
    });
  });

  const permReady = () =>
    props.permissions.accessibility_trusted && props.permissions.event_tap_active;

  const selectLanguage = (lang: LanguagePref) => {
    props.onUpdateSettings({ language: lang });
  };

  return (
    <div
      ref={stageEl}
      class="onboarding-stage scroll-area"
      onScroll={() => scrollInd.onScroll(stageEl)}
    >
      {/* Step 0: Language */}
      <Show when={props.step === 0}>
        <div class="onboarding-intro">
          <div class="onboarding-title">{t().onboarding.langTitle}</div>
          <div class="onboarding-subtitle">{t().onboarding.langSubtitle}</div>
        </div>

        <div class="onboarding-lang-grid">
          <button
            type="button"
            class="onboarding-lang-card"
            classList={{
              active:
                languagePref() === 'zh' ||
                (languagePref() === 'system' && locale() === 'zh'),
            }}
            onClick={() => selectLanguage('zh')}
          >
            <div class="onboarding-lang-head">
              <span class="onboarding-lang-name">{t().onboarding.langZhTitle}</span>
              <span class="keycap">中</span>
            </div>
            <div class="onboarding-lang-desc">{t().onboarding.langZhDesc}</div>
          </button>

          <button
            type="button"
            class="onboarding-lang-card"
            classList={{
              active:
                languagePref() === 'en' ||
                (languagePref() === 'system' && locale() === 'en'),
            }}
            onClick={() => selectLanguage('en')}
          >
            <div class="onboarding-lang-head">
              <span class="onboarding-lang-name">{t().onboarding.langEnTitle}</span>
              <span class="keycap">EN</span>
            </div>
            <div class="onboarding-lang-desc">{t().onboarding.langEnDesc}</div>
          </button>
        </div>

        <div class="onboarding-tip-row">
          <span>
            {languagePref() === 'system'
              ? `${t().onboarding.langSystem} (${locale() === 'zh' ? '简体中文' : 'English'})`
              : t().onboarding.langSystem}
          </span>
          <button
            type="button"
            class="onboarding-link-btn"
            classList={{ active: languagePref() === 'system' }}
            onClick={() => selectLanguage('system')}
          >
            {t().settings.languageOptions[0].label}
          </button>
        </div>
      </Show>

      {/* Step 1: macOS Accessibility Permission */}
      <Show when={props.step === 1}>
        <div class="onboarding-intro">
          <div class="onboarding-title">{t().onboarding.permTitle}</div>
          <div class="onboarding-subtitle">{t().onboarding.permSubtitle}</div>
        </div>

        <div class="onboarding-perm-card" classList={{ ready: permReady() }}>
          <div class="onboarding-perm-info">
            <div class="onboarding-perm-head">
              <span
                class="onboarding-dot"
                classList={{
                  ok: props.permissions.accessibility_trusted,
                  warn: !props.permissions.accessibility_trusted,
                }}
              />
              <span class="onboarding-perm-title">{t().onboarding.permCardTitle}</span>
              <span class="sync-pill" classList={{ ready: permReady() }}>
                {permReady()
                  ? t().onboarding.permBadgeReady
                  : props.permissions.accessibility_trusted
                    ? t().onboarding.permBadgeAttaching
                    : t().onboarding.permBadgeNeeded}
              </span>
            </div>
            <div class="onboarding-perm-desc">
              {props.permissions.accessibility_trusted
                ? t().onboarding.permDescGranted
                : t().onboarding.permDescNeeded}
            </div>
          </div>

          <div class="settings-btn-pair">
            <Show
              when={!props.permissions.accessibility_trusted}
              fallback={
                <button
                  type="button"
                  class="settings-action-btn"
                  onClick={props.onOpenAccessibilitySettings}
                >
                  {t().onboarding.permOpenSettingsBtn}
                </button>
              }
            >
              <button
                type="button"
                class="onboarding-primary-btn"
                onClick={props.onRequestAccessibility}
              >
                {t().onboarding.permGrantBtn}
              </button>
            </Show>
          </div>
        </div>

        <div class="onboarding-grid">
          <div class="onboarding-card">
            <div class="onboarding-card-head">
              <span class="onboarding-card-title">{t().onboarding.permCards[0].title}</span>
              <span class="keycap">{formatHotkeyDisplay(props.settings.hotkey)}</span>
            </div>
            <div class="onboarding-card-desc">{t().onboarding.permCards[0].desc}</div>
          </div>

          <div class="onboarding-card">
            <div class="onboarding-card-head">
              <span class="onboarding-card-title">{t().onboarding.permCards[1].title}</span>
              <span class="keycap">⌘↵</span>
            </div>
            <div class="onboarding-card-desc">{t().onboarding.permCards[1].desc}</div>
          </div>

          <div class="onboarding-card">
            <div class="onboarding-card-head">
              <span class="onboarding-card-title">{t().onboarding.permCards[2].title}</span>
              <span class="keycap">{t().onboarding.permCards[2].keycap}</span>
            </div>
            <div class="onboarding-card-desc">{t().onboarding.permCards[2].desc}</div>
          </div>

          <div class="onboarding-card">
            <div class="onboarding-card-head">
              <span class="onboarding-card-title">{t().onboarding.permCards[3].title}</span>
              <span class="keycap">{t().onboarding.permCards[3].keycap}</span>
            </div>
            <div class="onboarding-card-desc">{t().onboarding.permCards[3].desc}</div>
          </div>
        </div>

        <div class="onboarding-tip-row">
          <span>
            {t().onboarding.permTipSpotlightPrefix}{' '}
            <span class="keycap">⌘ Space</span>
            {t().onboarding.permTipSpotlightSuffix}
          </span>
          <button
            type="button"
            class="onboarding-link-btn"
            onClick={props.onOpenKeyboardShortcuts}
          >
            {t().onboarding.permKeyboardShortcutsBtn}
          </button>
        </div>
      </Show>

      {/* Step 2: Core Preferences */}
      <Show when={props.step === 2}>
        <div class="onboarding-intro">
          <div class="onboarding-title">{t().onboarding.prefTitle}</div>
          <div class="onboarding-subtitle">
            {t().onboarding.prefSubtitlePrefix}{' '}
            <span class="onboarding-mono">config.toml</span>
          </div>
        </div>

        <div class="onboarding-prefs-list">
          <div class="settings-row">
            <div class="settings-meta">
              <div class="settings-label">{t().onboarding.prefHotkeyLabel}</div>
              <div class="settings-desc">{t().onboarding.prefHotkeyDesc}</div>
            </div>
            <div class="settings-btn-pair">
              <button
                type="button"
                class="settings-reset-btn"
                onClick={() => props.onUpdateSettings({ hotkey: 'Command+Space' })}
              >
                ⌘ Space
              </button>
              <button
                type="button"
                class="settings-reset-btn"
                onClick={() => props.onUpdateSettings({ hotkey: 'Option+Space' })}
              >
                ⌥ Space
              </button>
              <button
                ref={recorderBtnEl}
                type="button"
                class="hotkey-recorder tabular"
                classList={{ recording: recording() }}
                onClick={() => (recording() ? stopRecording() : startRecording())}
              >
                {recording()
                  ? recordHint() || t().settings.hotkeyPressKeys
                  : formatHotkeyDisplay(props.settings.hotkey)}
              </button>
            </div>
          </div>

          <div class="settings-row">
            <div class="settings-meta">
              <div class="settings-label">{t().onboarding.prefAppearanceLabel}</div>
              <div class="settings-desc">{t().onboarding.prefAppearanceDesc}</div>
            </div>
            <div class="segmented-group">
              <For each={t().settings.themeOptions}>
                {(opt) => (
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: props.settings.theme === opt.value }}
                    onClick={() => props.onUpdateSettings({ theme: opt.value })}
                  >
                    {opt.label}
                  </button>
                )}
              </For>
            </div>
          </div>

          <div class="settings-row">
            <div class="settings-meta">
              <div class="settings-label">{t().onboarding.prefLayoutLabel}</div>
              <div class="settings-desc">{t().onboarding.prefLayoutDesc}</div>
            </div>
            <div class="segmented-group">
              <For each={t().settings.layoutSizeOptions}>
                {(opt) => (
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: (props.settings.layout_size || 'default') === opt.value }}
                    onClick={() => props.onUpdateSettings({ layout_size: opt.value })}
                  >
                    {opt.label}
                  </button>
                )}
              </For>
            </div>
          </div>

          <div class="settings-row">
            <div class="settings-meta">
              <div class="settings-label">{t().onboarding.prefShuangpinLabel}</div>
              <div class="settings-desc">{t().onboarding.prefShuangpinDesc}</div>
            </div>
            <div class="segmented-group">
              <For each={t().settings.shuangpinOptions}>
                {(opt) => (
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: props.settings.shuangpin_scheme === opt.value }}
                    onClick={() => props.onUpdateSettings({ shuangpin_scheme: opt.value })}
                  >
                    {opt.label}
                  </button>
                )}
              </For>
            </div>
          </div>

          <div class="settings-row">
            <div class="settings-meta">
              <div class="settings-label">{t().onboarding.prefClipEnterLabel}</div>
              <div class="settings-desc">{t().onboarding.prefClipEnterDesc}</div>
            </div>
            <div class="segmented-group">
              <For each={t().settings.clipEnterOptions}>
                {(opt) => (
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{
                      active:
                        (props.settings.clipboard_enter_action === 'paste' ? 'paste' : 'copy') ===
                        opt.value,
                    }}
                    onClick={() => props.onUpdateSettings({ clipboard_enter_action: opt.value })}
                  >
                    {opt.label}
                  </button>
                )}
              </For>
            </div>
          </div>
        </div>

        <div class="onboarding-tip-row">
          <span>
            {t().onboarding.prefFooterTipPrefix} <span class="keycap">⌘,</span>{' '}
            {t().onboarding.prefFooterTipSuffix}
          </span>
        </div>
      </Show>

      {/* Step 3: Quick Start */}
      <Show when={props.step === 3}>
        <div class="onboarding-intro">
          <div class="onboarding-title">{t().onboarding.guideTitle}</div>
          <div class="onboarding-subtitle">
            {t().onboarding.guideSubtitlePrefix}{' '}
            <span class="keycap">{formatHotkeyDisplay(props.settings.hotkey)}</span>{' '}
            {t().onboarding.guideSubtitleSuffix}
          </div>
        </div>

        <div class="onboarding-grid">
          <For each={t().onboarding.guideCards}>
            {(card) => (
              <div class="onboarding-card">
                <div class="onboarding-card-head">
                  <span class="onboarding-card-title">{card.title}</span>
                  <span class="keycap">{card.keycap}</span>
                </div>
                <div class="onboarding-card-desc">{card.desc}</div>
              </div>
            )}
          </For>
        </div>

        <div class="onboarding-shortcut-strip">
          <For each={t().onboarding.shortcuts}>
            {(sc) => (
              <span class="onboarding-shortcut-item">
                <span class="keycap">{sc.key}</span> {sc.label}
              </span>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
