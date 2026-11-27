import { For, Show, createEffect, createSignal, onCleanup, onMount } from 'solid-js';
import type { SettingsPatch, SettingsSnapshot } from '../types/ipc';
import { createScrollIndicator, isImeComposing } from '../lib/ui';

interface SettingsViewProps {
  settings: SettingsSnapshot;
  onUpdate: (patch: SettingsPatch) => void;
  onOpenConfigFile: () => void;
  onCopyConfigPath: () => void;
  onRecordingChange: (recording: boolean) => void;
}

const DEFAULT_UI_FONT = 'Avenir Next';
const DEFAULT_TEXT_FONT = 'SF Mono';

const THEME_OPTIONS = [
  { value: 'system', label: 'System' },
  { value: 'dark', label: 'Dark' },
  { value: 'light', label: 'Light' },
] as const;

const SHUANGPIN_OPTIONS = [
  { value: 'xiaohe', label: 'Xiaohe' },
  { value: 'microsoft', label: 'Microsoft' },
  { value: 'none', label: 'Off' },
] as const;

const RETENTION_OPTIONS = [7, 30, 90, 365] as const;

const INTERFACE_FONT_PRESETS = [
  'Avenir Next',
  'SF Pro Text',
  'Inter',
  'Helvetica Neue',
  'PingFang SC',
  '-apple-system',
];

const TEXT_FONT_PRESETS = [
  'SF Mono',
  'JetBrains Mono',
  'Menlo',
  'Fira Code',
  'Avenir Next',
  'New York',
  'Georgia',
];

function formatHotkeyDisplay(spec: string): string {
  return spec
    .split('+')
    .map((p) => {
      switch (p.trim().toLowerCase()) {
        case 'cmd':
        case 'command':
          return '⌘';
        case 'opt':
        case 'option':
        case 'alt':
          return '⌥';
        case 'ctrl':
        case 'control':
          return '⌃';
        case 'shift':
          return '⇧';
        case 'space':
          return 'Space';
        default:
          return p.trim().toUpperCase();
      }
    })
    .join(' ');
}

function formatHeldModifiers(e: KeyboardEvent): string {
  const syms: string[] = [];
  if (e.ctrlKey) syms.push('⌃');
  if (e.altKey) syms.push('⌥');
  if (e.shiftKey) syms.push('⇧');
  if (e.metaKey) syms.push('⌘');
  return syms.length > 0 ? `${syms.join(' ')} …` : '';
}

function keyEventToSpec(e: KeyboardEvent): string | null {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push('Control');
  if (e.altKey) mods.push('Option');
  if (e.shiftKey) mods.push('Shift');
  if (e.metaKey) mods.push('Command');
  if (mods.length === 0) return null;

  const code = e.code;
  let keyName: string | null = null;
  if (code === 'Space') {
    keyName = 'Space';
  } else if (code === 'Tab') {
    keyName = 'Tab';
  } else if (code.startsWith('Key') && code.length === 4) {
    keyName = code.slice(3).toUpperCase();
  } else if (code.startsWith('Digit') && code.length === 6) {
    keyName = code.slice(5);
  } else if (/^F([1-9]|1[0-2])$/.test(code)) {
    keyName = code;
  } else {
    const map: Record<string, string> = {
      Minus: '-',
      Equal: '=',
      Semicolon: ';',
      Comma: ',',
      Period: '.',
      Slash: '/',
      Backquote: '`',
    };
    keyName = map[code] ?? null;
  }

  if (!keyName) return null;
  return [...mods, keyName].join('+');
}

export function SettingsView(props: SettingsViewProps) {
  const [recording, setRecording] = createSignal(false);
  const [recordHint, setRecordHint] = createSignal('');
  const [uiFontDraft, setUiFontDraft] = createSignal(props.settings.interface_font);
  const [textFontDraft, setTextFontDraft] = createSignal(props.settings.text_font);

  let stageEl: HTMLDivElement | undefined;
  let recorderBtnEl: HTMLButtonElement | undefined;
  const scrollInd = createScrollIndicator();
  let skipUiBlurCommit = false;
  let skipTextBlurCommit = false;

  createEffect(() => {
    setUiFontDraft(props.settings.interface_font);
    setTextFontDraft(props.settings.text_font);
  });

  const stopRecording = () => {
    setRecording(false);
    setRecordHint('');
    props.onRecordingChange(false);
  };

  const startRecording = () => {
    setRecordHint('');
    setRecording(true);
    props.onRecordingChange(true);
  };

  const commitUiFont = () => {
    if (skipUiBlurCommit) {
      skipUiBlurCommit = false;
      return;
    }
    const val = uiFontDraft().trim();
    if (!val) {
      setUiFontDraft(props.settings.interface_font);
      return;
    }
    if (val !== props.settings.interface_font) {
      props.onUpdate({ interface_font: val });
    }
  };

  const commitTextFont = () => {
    if (skipTextBlurCommit) {
      skipTextBlurCommit = false;
      return;
    }
    const val = textFontDraft().trim();
    if (!val) {
      setTextFontDraft(props.settings.text_font);
      return;
    }
    if (val !== props.settings.text_font) {
      props.onUpdate({ text_font: val });
    }
  };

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
      props.onUpdate({ hotkey: spec });
    } else {
      setRecordHint('Include ⌘ ⌥ ⌃ or ⇧');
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

  return (
    <div
      ref={stageEl}
      class="settings-stage scroll-area"
      onScroll={() => scrollInd.onScroll(stageEl)}
    >
      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">Appearance</div>
          <div class="settings-desc">Switch between System, Dark HUD, and Crisp Light</div>
        </div>
        <div class="segmented-group">
          <For each={THEME_OPTIONS}>
            {(opt) => (
              <button
                type="button"
                class="segmented-btn"
                classList={{ active: props.settings.theme === opt.value }}
                onClick={() => props.onUpdate({ theme: opt.value })}
              >
                {opt.label}
              </button>
            )}
          </For>
        </div>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">Global Hotkey</div>
          <div class="settings-desc">Click and press modifier + key (e.g. ⌥ Space or ⌘ Space)</div>
        </div>
        <button
          ref={recorderBtnEl}
          type="button"
          class="hotkey-recorder tabular"
          classList={{ recording: recording() }}
          onClick={() => (recording() ? stopRecording() : startRecording())}
        >
          {recording()
            ? recordHint() || 'Press shortcut… (⎋ cancel)'
            : formatHotkeyDisplay(props.settings.hotkey)}
        </button>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">Interface Font</div>
          <div class="settings-desc">Font family for launcher UI, search bar, lists, and labels</div>
        </div>
        <div class="font-input-group">
          <Show when={props.settings.interface_font !== DEFAULT_UI_FONT}>
            <button
              type="button"
              class="settings-reset-btn"
              title={`Reset to ${DEFAULT_UI_FONT}`}
              onClick={() => props.onUpdate({ interface_font: DEFAULT_UI_FONT })}
            >
              Reset
            </button>
          </Show>
          <input
            class="settings-font-input"
            list="beck-ui-fonts"
            value={uiFontDraft()}
            onInput={(e) => setUiFontDraft(e.currentTarget.value)}
            onChange={commitUiFont}
            onBlur={commitUiFont}
            onKeyDown={(e) => {
              if (isImeComposing(e)) return;
              if (e.key === 'Enter') {
                e.stopPropagation();
                commitUiFont();
                e.currentTarget.blur();
              } else if (e.key === 'Escape') {
                e.preventDefault();
                e.stopPropagation();
                skipUiBlurCommit = true;
                setUiFontDraft(props.settings.interface_font);
                e.currentTarget.blur();
              }
            }}
          />
          <datalist id="beck-ui-fonts">
            <For each={INTERFACE_FONT_PRESETS}>{(f) => <option value={f} />}</For>
          </datalist>
        </div>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">Text Font</div>
          <div class="settings-desc">Font family for preview body, Markdown canvas, and code blocks</div>
        </div>
        <div class="font-input-group">
          <Show when={props.settings.text_font !== DEFAULT_TEXT_FONT}>
            <button
              type="button"
              class="settings-reset-btn"
              title={`Reset to ${DEFAULT_TEXT_FONT}`}
              onClick={() => props.onUpdate({ text_font: DEFAULT_TEXT_FONT })}
            >
              Reset
            </button>
          </Show>
          <input
            class="settings-font-input"
            list="beck-text-fonts"
            style={{ 'font-family': 'var(--font-text)' }}
            value={textFontDraft()}
            onInput={(e) => setTextFontDraft(e.currentTarget.value)}
            onChange={commitTextFont}
            onBlur={commitTextFont}
            onKeyDown={(e) => {
              if (isImeComposing(e)) return;
              if (e.key === 'Enter') {
                e.stopPropagation();
                commitTextFont();
                e.currentTarget.blur();
              } else if (e.key === 'Escape') {
                e.preventDefault();
                e.stopPropagation();
                skipTextBlurCommit = true;
                setTextFontDraft(props.settings.text_font);
                e.currentTarget.blur();
              }
            }}
          />
          <datalist id="beck-text-fonts">
            <For each={TEXT_FONT_PRESETS}>{(f) => <option value={f} />}</For>
          </datalist>
        </div>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">Shuangpin Scheme</div>
          <div class="settings-desc">Double-pinyin index for Chinese app &amp; command search</div>
        </div>
        <div class="segmented-group">
          <For each={SHUANGPIN_OPTIONS}>
            {(opt) => (
              <button
                type="button"
                class="segmented-btn"
                classList={{ active: props.settings.shuangpin_scheme === opt.value }}
                onClick={() => props.onUpdate({ shuangpin_scheme: opt.value })}
              >
                {opt.label}
              </button>
            )}
          </For>
        </div>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">Clipboard Retention</div>
          <div class="settings-desc">Auto-expire unpinned clipboard items after N days</div>
        </div>
        <div class="segmented-group tabular">
          <For each={RETENTION_OPTIONS}>
            {(days) => (
              <button
                type="button"
                class="segmented-btn"
                classList={{ active: props.settings.retention_days === days }}
                onClick={() => props.onUpdate({ retention_days: days })}
              >
                {days}d
              </button>
            )}
          </For>
        </div>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">Configuration File</div>
          <div class="settings-desc settings-path tabular">{props.settings.config_path}</div>
        </div>
        <div class="settings-btn-pair">
          <button type="button" class="settings-action-btn" onClick={props.onCopyConfigPath}>
            Copy Path
          </button>
          <button type="button" class="settings-action-btn" onClick={props.onOpenConfigFile}>
            Open File
          </button>
        </div>
      </div>
    </div>
  );
}
