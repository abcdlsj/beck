import { For, createSignal, onCleanup, onMount } from 'solid-js';
import type { SettingsPatch, SettingsSnapshot } from '../types/ipc';

interface SettingsViewProps {
  settings: SettingsSnapshot;
  onUpdate: (patch: SettingsPatch) => void;
  onOpenConfigFile: () => void;
  onRecordingChange: (recording: boolean) => void;
}

const THEME_OPTIONS = [
  { value: 'system', label: '跟随系统 · System' },
  { value: 'dark', label: '夜间 · Dark' },
  { value: 'light', label: '日间 · Light' },
] as const;

const SHUANGPIN_OPTIONS = [
  { value: 'xiaohe', label: '小鹤双拼' },
  { value: 'microsoft', label: '微软双拼' },
  { value: 'none', label: '关闭' },
] as const;

const RETENTION_OPTIONS = [7, 30, 90, 365] as const;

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

  const stopRecording = () => {
    setRecording(false);
    props.onRecordingChange(false);
  };

  const startRecording = () => {
    setRecording(true);
    props.onRecordingChange(true);
  };

  const handleRecordKeyDown = (e: KeyboardEvent) => {
    if (!recording()) return;
    e.preventDefault();
    e.stopPropagation();

    if (e.key === 'Escape') {
      stopRecording();
      return;
    }

    // Ignore bare modifier presses until an actual key is pressed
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
          <div class="settings-label">外观模式 · Appearance</div>
          <div class="settings-desc">实时切换日间 / 夜间 / 跟随 macOS 系统外观</div>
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
          <div class="settings-label">全局唤醒快捷键 · Hotkey</div>
          <div class="settings-desc">点击右侧按键框后按下组合键（需至少含 ⌘ / ⌥ / ⌃）</div>
        </div>
        <button
          type="button"
          class="hotkey-recorder tabular"
          classList={{ recording: recording() }}
          onClick={() => (recording() ? stopRecording() : startRecording())}
        >
          {recording() ? '按下组合键… (Esc 取消)' : formatHotkeyDisplay(props.settings.hotkey)}
        </button>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">双拼检索方案 · Shuangpin</div>
          <div class="settings-desc">免切输入法拼音首字母与双拼直达中文应用</div>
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
          <div class="settings-label">剪贴板历史保留 · Retention</div>
          <div class="settings-desc">未置顶的剪贴板记录超过天数后自动清理</div>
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
                {days} 天
              </button>
            )}
          </For>
        </div>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">纯文本配置文件 · config.toml</div>
          <div class="settings-desc settings-path tabular">{props.settings.config_path}</div>
        </div>
        <button type="button" class="settings-action-btn" onClick={props.onOpenConfigFile}>
          编辑文件
        </button>
      </div>
    </div>
  );
}
