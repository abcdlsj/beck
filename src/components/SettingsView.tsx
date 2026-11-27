import { For, createEffect, createSignal, onCleanup, onMount } from 'solid-js';
import type { SettingsPatch, SettingsSnapshot } from '../types/ipc';

interface SettingsViewProps {
  settings: SettingsSnapshot;
  onUpdate: (patch: SettingsPatch) => void;
  onOpenConfigFile: () => void;
  onRecordingChange: (recording: boolean) => void;
}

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
  const [uiFontDraft, setUiFontDraft] = createSignal(props.settings.interface_font);
  const [textFontDraft, setTextFontDraft] = createSignal(props.settings.text_font);

  createEffect(() => {
    setUiFontDraft(props.settings.interface_font);
    setTextFontDraft(props.settings.text_font);
  });

  const stopRecording = () => {
    setRecording(false);
    props.onRecordingChange(false);
  };

  const startRecording = () => {
    setRecording(true);
    props.onRecordingChange(true);
  };

  const commitUiFont = () => {
    const val = uiFontDraft().trim();
    if (val && val !== props.settings.interface_font) {
      props.onUpdate({ interface_font: val });
    }
  };

  const commitTextFont = () => {
    const val = textFontDraft().trim();
    if (val && val !== props.settings.text_font) {
      props.onUpdate({ text_font: val });
    }
  };

  const handleRecordKeyDown = (e: KeyboardEvent) => {
    if (!recording()) return;
    e.preventDefault();
    e.stopPropagation();

    if (e.key === 'Escape') {
      stopRecording();
      return;
    }

    if (['Meta', 'Alt', 'Control', 'Shift'].includes(e.key)) {
      return;
    }

    const spec = keyEventToSpec(e);
    if (spec) {
      stopRecording();
      props.onUpdate({ hotkey: spec });
    }
  };

  onMount(() => {
    window.addEventListener('keydown', handleRecordKeyDown, true);
    onCleanup(() => {
      window.removeEventListener('keydown', handleRecordKeyDown, true);
      props.onRecordingChange(false);
    });
  });

  return (
    <div class="settings-stage scroll-area">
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
          type="button"
          class="hotkey-recorder tabular"
          classList={{ recording: recording() }}
          onClick={() => (recording() ? stopRecording() : startRecording())}
        >
          {recording() ? 'Press shortcut… (Esc to cancel)' : formatHotkeyDisplay(props.settings.hotkey)}
        </button>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">Interface Font</div>
          <div class="settings-desc">Font family for launcher UI, search bar, lists, and labels</div>
        </div>
        <div class="font-input-group">
          <input
            class="settings-font-input"
            list="beck-ui-fonts"
            value={uiFontDraft()}
            onInput={(e) => setUiFontDraft(e.currentTarget.value)}
            onChange={commitUiFont}
            onBlur={commitUiFont}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.stopPropagation();
                commitUiFont();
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
          <input
            class="settings-font-input"
            list="beck-text-fonts"
            style={{ 'font-family': 'var(--font-text)' }}
            value={textFontDraft()}
            onInput={(e) => setTextFontDraft(e.currentTarget.value)}
            onChange={commitTextFont}
            onBlur={commitTextFont}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.stopPropagation();
                commitTextFont();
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
          <div class="settings-desc">Double-pinyin index for Chinese app & command search</div>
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
        <button type="button" class="settings-action-btn" onClick={props.onOpenConfigFile}>
          Open File
        </button>
      </div>
    </div>
  );
}
