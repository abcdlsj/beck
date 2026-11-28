import { For, Show, createEffect, createSignal, onCleanup, onMount } from 'solid-js';
import type {
  SettingsPatch,
  SettingsSnapshot,
  SyncConfigPatch,
  SyncStatusSnapshot,
  UpdateStatus,
} from '../types/ipc';
import { createScrollIndicator, isImeComposing } from '../lib/ui';
import { UpdatePill } from './UpdatePill';

interface SettingsViewProps {
  settings: SettingsSnapshot;
  syncStatus: SyncStatusSnapshot | null;
  updateStatus?: UpdateStatus;
  onUpdate: (patch: SettingsPatch) => void;
  onUpdateSync: (patch: SyncConfigPatch) => void;
  onSaveS3Credentials: (accessKey: string, secretKey: string) => Promise<void>;
  onSetupPassphrase: (passphrase: string) => Promise<void>;
  onTriggerSync: () => void;
  onOpenConfigFile: () => void;
  onCopyConfigPath: () => void;
  onCheckUpdates?: () => void;
  onTriggerUpdate?: () => void;
  onRecordingChange: (recording: boolean) => void;
}

function formatDeviceLabel(deviceId: string): string {
  const short = deviceId.replace(/^dev-/, '').slice(0, 8);
  return `Device ID · ${short}`;
}

function formatSyncTime(ms: number | null): string {
  if (!ms) return 'Never';
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (diffSec < 60) return 'just now';
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
  return `${Math.floor(diffSec / 86400)}d ago`;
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

const CLIPBOARD_ENTER_OPTIONS = [
  { value: 'copy', label: 'Copy' },
  { value: 'paste', label: 'Paste' },
] as const;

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
  const [gitRemote, setGitRemote] = createSignal('origin');
  const [gitBranch, setGitBranch] = createSignal('main');
  const [s3Endpoint, setS3Endpoint] = createSignal('');
  const [s3Bucket, setS3Bucket] = createSignal('');
  const [s3Region, setS3Region] = createSignal('auto');
  const [s3Prefix, setS3Prefix] = createSignal('beck/');
  const [s3AccessKey, setS3AccessKey] = createSignal('');
  const [s3SecretKey, setS3SecretKey] = createSignal('');
  const [syncPassphrase, setSyncPassphrase] = createSignal('');
  const [syncBusy, setSyncBusy] = createSignal(false);

  let stageEl: HTMLDivElement | undefined;
  let recorderBtnEl: HTMLButtonElement | undefined;
  const scrollInd = createScrollIndicator();
  let skipUiBlurCommit = false;
  let skipTextBlurCommit = false;

  createEffect(() => {
    setUiFontDraft(props.settings.interface_font);
    setTextFontDraft(props.settings.text_font);
  });

  createEffect(() => {
    const s = props.syncStatus;
    if (!s) return;
    setGitRemote(s.git_remote || 'origin');
    setGitBranch(s.git_branch || 'main');
    setS3Endpoint(s.s3_endpoint);
    setS3Bucket(s.s3_bucket);
    setS3Region(s.s3_region || 'auto');
    setS3Prefix(s.s3_prefix || 'beck/');
  });

  const commitGitFields = () => {
    const s = props.syncStatus;
    if (!s) return;
    const patch: SyncConfigPatch = {};
    if (gitRemote().trim() && gitRemote().trim() !== s.git_remote) {
      patch.git_remote = gitRemote().trim();
    }
    if (gitBranch().trim() && gitBranch().trim() !== s.git_branch) {
      patch.git_branch = gitBranch().trim();
    }
    if (Object.keys(patch).length > 0) {
      props.onUpdateSync(patch);
    }
  };

  const commitS3Fields = () => {
    const s = props.syncStatus;
    if (!s) return;
    const patch: SyncConfigPatch = {};
    if (s3Endpoint().trim() !== s.s3_endpoint) patch.s3_endpoint = s3Endpoint().trim();
    if (s3Bucket().trim() !== s.s3_bucket) patch.s3_bucket = s3Bucket().trim();
    if (s3Region().trim() !== s.s3_region) patch.s3_region = s3Region().trim();
    if (s3Prefix().trim() !== s.s3_prefix) patch.s3_prefix = s3Prefix().trim();
    if (Object.keys(patch).length > 0) {
      props.onUpdateSync(patch);
    }
  };

  const handleSaveCredentials = async () => {
    if (!s3AccessKey().trim() || !s3SecretKey().trim() || syncBusy()) return;
    setSyncBusy(true);
    try {
      await props.onSaveS3Credentials(s3AccessKey(), s3SecretKey());
      setS3AccessKey('');
      setS3SecretKey('');
    } finally {
      setSyncBusy(false);
    }
  };

  const handleSetupPassphrase = async () => {
    if (!syncPassphrase().trim() || syncBusy()) return;
    commitS3Fields();
    setSyncBusy(true);
    try {
      await props.onSetupPassphrase(syncPassphrase());
      setSyncPassphrase('');
    } finally {
      setSyncBusy(false);
    }
  };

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
          <div class="settings-label">Clipboard Enter Action</div>
          <div class="settings-desc">Choose whether ↵ copies to clipboard or pastes to the active app</div>
        </div>
        <div class="segmented-group">
          <For each={CLIPBOARD_ENTER_OPTIONS}>
            {(opt) => (
              <button
                type="button"
                class="segmented-btn"
                classList={{ active: props.settings.clipboard_enter_action === opt.value }}
                onClick={() => props.onUpdate({ clipboard_enter_action: opt.value })}
              >
                {opt.label}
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

      <Show when={props.updateStatus}>
        {(upd) => {
          const isCheckingOrBusy = () => {
            const st = upd().state;
            return (
              st === 'checking' ||
              st === 'downloading' ||
              st === 'verifying' ||
              st === 'flushing' ||
              st === 'installing'
            );
          };
          const statusDesc = () => {
            const s = upd();
            switch (s.state) {
              case 'checking':
                return 'Checking for updates…';
              case 'downloading':
                return `Downloading v${s.latest ?? ''} (${Math.max(0, Math.min(99, s.progress || 0))}%)…`;
              case 'verifying':
                return `Verifying signature for v${s.latest ?? ''}…`;
              case 'ready_to_restart':
                return `v${s.latest ?? ''} verified and ready to restart`;
              case 'flushing':
              case 'installing':
                return `Saving state & restarting into v${s.latest ?? ''}…`;
              case 'error':
                return s.error ? `Update failed: ${s.error}` : 'Update failed';
              case 'available':
                return s.can_apply
                  ? `v${s.latest ?? ''} available — signed seamless update ready`
                  : `v${s.latest ?? ''} available on GitHub Releases`;
              default:
                return s.current ? `Running Beck v${s.current} · Up to date` : 'Signed auto-updates enabled';
            }
          };
          return (
            <div class="settings-row">
              <div class="settings-meta">
                <div class="settings-label">
                  Software Updates
                  <Show when={upd().current}>
                    <span class="sync-pill tabular">v{upd().current}</span>
                  </Show>
                </div>
                <div
                  class="settings-desc tabular"
                  classList={{ 'settings-desc-error': upd().state === 'error' }}
                >
                  {statusDesc()}
                </div>
              </div>
              <div class="settings-btn-pair">
                <UpdatePill
                  status={upd()}
                  onActivate={() => props.onTriggerUpdate?.()}
                />
                <button
                  type="button"
                  class="settings-action-btn"
                  disabled={isCheckingOrBusy()}
                  onClick={() => props.onCheckUpdates?.()}
                >
                  {upd().state === 'checking' ? 'Checking…' : 'Check for Updates'}
                </button>
              </div>
            </div>
          );
        }}
      </Show>

      <Show when={props.syncStatus}>
        {(sync) => (
          <>
            <div class="settings-section-head">
              <span>Cross-Device Sync</span>
              <span
                class="settings-device-tag tabular"
                title={`Unique sync device ID: ${sync().device_id}`}
              >
                {formatDeviceLabel(sync().device_id)}
              </span>
            </div>

            <div class="settings-row">
              <div class="settings-meta">
                <div class="settings-label">
                  Sync Backend
                  <Show when={sync().mode === 's3'}>
                    <span class="sync-pill" classList={{ ready: sync().s3_has_credentials }}>
                      {sync().s3_has_credentials ? 'Keys OK' : 'No Keys'}
                    </span>
                    <span class="sync-pill" classList={{ ready: sync().s3_has_master_key }}>
                      {sync().s3_has_master_key ? 'Vault OK' : 'No Passphrase'}
                    </span>
                  </Show>
                </div>
                <div
                  class="settings-desc tabular"
                  classList={{ 'settings-desc-error': !!sync().last_error }}
                >
                  {sync().last_error
                    ? sync().last_error
                    : sync().mode === 'off'
                      ? 'Local only · pick Git (config) or S3/R2 (all-in-one E2EE)'
                      : sync().mode === 'git'
                        ? !sync().git_repo_initialized
                          ? 'Run `git init` in ~/.config/beck (local.toml auto-ignored)'
                          : `Git ${sync().git_remote}/${sync().git_branch} · Last synced ${formatSyncTime(sync().last_sync_ms)}`
                        : `S3/R2 E2EE (config + state) · Last synced ${formatSyncTime(sync().last_sync_ms)} · ${sync().s3_pending_ops} pending`}
                </div>
              </div>
              <div class="settings-btn-pair">
                <Show when={sync().mode !== 'off'}>
                  <button
                    type="button"
                    class="settings-action-btn"
                    onClick={() => props.onTriggerSync()}
                  >
                    Sync Now
                  </button>
                </Show>
                <div class="segmented-group">
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: sync().mode === 'off' }}
                    onClick={() => props.onUpdateSync({ mode: 'off' })}
                  >
                    Off
                  </button>
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: sync().mode === 'git' }}
                    onClick={() => props.onUpdateSync({ mode: 'git' })}
                  >
                    Git
                  </button>
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: sync().mode === 's3' }}
                    onClick={() => props.onUpdateSync({ mode: 's3' })}
                  >
                    S3 / R2
                  </button>
                </div>
              </div>
            </div>

            <Show when={sync().mode === 'git'}>
              <div class="sync-config-panel">
                <div class="sync-grid-2">
                  <input
                    class="settings-sync-input"
                    placeholder="Remote (origin)"
                    value={gitRemote()}
                    onInput={(e) => setGitRemote(e.currentTarget.value)}
                    onBlur={commitGitFields}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === 'Enter') {
                        commitGitFields();
                        e.currentTarget.blur();
                      }
                    }}
                  />
                  <input
                    class="settings-sync-input"
                    placeholder="Branch (main)"
                    value={gitBranch()}
                    onInput={(e) => setGitBranch(e.currentTarget.value)}
                    onBlur={commitGitFields}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === 'Enter') {
                        commitGitFields();
                        e.currentTarget.blur();
                      }
                    }}
                  />
                </div>
              </div>
            </Show>

            <Show when={sync().mode === 's3'}>
              <div class="sync-config-panel">
                <div class="sync-grid-2">
                  <input
                    class="settings-sync-input"
                    placeholder="Endpoint (e.g. https://<id>.r2.cloudflarestorage.com)"
                    value={s3Endpoint()}
                    onInput={(e) => setS3Endpoint(e.currentTarget.value)}
                    onBlur={commitS3Fields}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === 'Enter') {
                        commitS3Fields();
                        e.currentTarget.blur();
                      }
                    }}
                  />
                  <input
                    class="settings-sync-input"
                    placeholder="Bucket name"
                    value={s3Bucket()}
                    onInput={(e) => setS3Bucket(e.currentTarget.value)}
                    onBlur={commitS3Fields}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === 'Enter') {
                        commitS3Fields();
                        e.currentTarget.blur();
                      }
                    }}
                  />
                </div>
                <div class="sync-grid-2">
                  <input
                    class="settings-sync-input"
                    placeholder="Region (auto / us-east-1)"
                    value={s3Region()}
                    onInput={(e) => setS3Region(e.currentTarget.value)}
                    onBlur={commitS3Fields}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === 'Enter') {
                        commitS3Fields();
                        e.currentTarget.blur();
                      }
                    }}
                  />
                  <input
                    class="settings-sync-input"
                    placeholder="Prefix (beck/)"
                    value={s3Prefix()}
                    onInput={(e) => setS3Prefix(e.currentTarget.value)}
                    onBlur={commitS3Fields}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === 'Enter') {
                        commitS3Fields();
                        e.currentTarget.blur();
                      }
                    }}
                  />
                </div>
                <div class="sync-secret-row">
                  <input
                    class="settings-sync-input"
                    type="password"
                    placeholder="S3 Access Key (saved to Keychain)"
                    value={s3AccessKey()}
                    onInput={(e) => setS3AccessKey(e.currentTarget.value)}
                    onKeyDown={(e) => e.stopPropagation()}
                  />
                  <input
                    class="settings-sync-input"
                    type="password"
                    placeholder="S3 Secret Key"
                    value={s3SecretKey()}
                    onInput={(e) => setS3SecretKey(e.currentTarget.value)}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === 'Enter') void handleSaveCredentials();
                    }}
                  />
                  <button
                    type="button"
                    class="settings-action-btn"
                    disabled={syncBusy() || !s3AccessKey().trim() || !s3SecretKey().trim()}
                    onClick={() => void handleSaveCredentials()}
                  >
                    Save Keys
                  </button>
                </div>
                <div class="sync-secret-row">
                  <input
                    class="settings-sync-input"
                    type="password"
                    placeholder="Master Sync Passphrase (Argon2id · same across all Macs)"
                    value={syncPassphrase()}
                    onInput={(e) => setSyncPassphrase(e.currentTarget.value)}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === 'Enter') void handleSetupPassphrase();
                    }}
                  />
                  <button
                    type="button"
                    class="settings-action-btn"
                    disabled={syncBusy() || syncPassphrase().trim().length < 6}
                    onClick={() => void handleSetupPassphrase()}
                  >
                    {sync().s3_has_master_key ? 'Verify / Update' : 'Set Passphrase'}
                  </button>
                </div>
              </div>
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}
