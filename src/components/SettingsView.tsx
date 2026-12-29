import { For, Show, createEffect, createSignal, onCleanup, onMount } from 'solid-js';
import type {
  AccountStatus,
  SettingsPatch,
  SettingsSnapshot,
  SyncConfigPatch,
  SyncStatusSnapshot,
  SystemPermissionsStatus,
  UpdateStatus,
} from '../types/ipc';
import { api } from '../lib/tauri';
import { createScrollIndicator, isImeComposing } from '../lib/ui';
import {
  formatHeldModifiers,
  formatHotkeyDisplay,
  keyEventToSpec,
} from '../lib/hotkey';
import { t } from '../lib/i18n';
import { UpdatePill } from './UpdatePill';

interface SettingsViewProps {
  settings: SettingsSnapshot;
  syncStatus: SyncStatusSnapshot | null;
  accountStatus: AccountStatus | null;
  permissions: SystemPermissionsStatus;
  updateStatus?: UpdateStatus;
  onUpdate: (patch: SettingsPatch) => void;
  onUpdateSync: (patch: SyncConfigPatch) => void;
  onSaveS3Credentials: (accessKey: string, secretKey: string) => Promise<void>;
  onSetupPassphrase: (passphrase: string) => Promise<void>;
  onTriggerSync: () => void;
  onAccountStatusChange: (status: AccountStatus) => void;
  onFeedback: (msg: string, isError?: boolean) => void;
  onOpenConfigFile: () => void;
  onCopyConfigPath: () => void;
  onRequestAccessibility: () => void;
  onOpenAccessibilitySettings: () => void;
  onOpenLoginItemsSettings: () => void;
  onOpenOnboarding: () => void;
  onCheckUpdates?: () => void;
  onTriggerUpdate?: () => void;
  onRecordingChange: (recording: boolean) => void;
}

function formatDeviceLabel(deviceId: string): string {
  const short = deviceId.replace(/^dev-/, '').slice(0, 8);
  return t().settings.syncDeviceLabel(short);
}

function formatSyncTime(ms: number | null): string {
  const c = t().common;
  if (!ms) return c.never;
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (diffSec < 60) return c.justNow;
  if (diffSec < 3600) return c.minutesAgo(Math.floor(diffSec / 60));
  if (diffSec < 86400) return c.hoursAgo(Math.floor(diffSec / 3600));
  return c.daysAgo(Math.floor(diffSec / 86400));
}

const RETENTION_OPTIONS = [7, 30, 90, 365] as const;

export function SettingsView(props: SettingsViewProps) {
  const [recording, setRecording] = createSignal(false);
  const [recordHint, setRecordHint] = createSignal('');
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
  const [showAccountConnect, setShowAccountConnect] = createSignal(false);
  const [accountServerUrl, setAccountServerUrl] = createSignal('');
  const [showRecoveryLogin, setShowRecoveryLogin] = createSignal(false);
  const [recoveryHandle, setRecoveryHandle] = createSignal('');
  const [recoveryKeyInput, setRecoveryKeyInput] = createSignal('');
  const [vaultUnlockKey, setVaultUnlockKey] = createSignal('');
  const [accountBusy, setAccountBusy] = createSignal(false);

  const runAccountOp = async (fn: () => Promise<AccountStatus>, successMsg?: string) => {
    if (accountBusy()) return;
    setAccountBusy(true);
    try {
      const next = await fn();
      props.onAccountStatusChange(next);
      if (successMsg) props.onFeedback(successMsg);
    } catch (err) {
      props.onFeedback(String(err), true);
    } finally {
      setAccountBusy(false);
    }
  };

  let stageEl: HTMLDivElement | undefined;
  let recorderBtnEl: HTMLButtonElement | undefined;
  const scrollInd = createScrollIndicator();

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

  return (
    <div
      ref={stageEl}
      class="settings-stage scroll-area"
      onScroll={() => scrollInd.onScroll(stageEl)}
    >
      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">{t().settings.languageLabel}</div>
          <div class="settings-desc">{t().settings.languageDesc}</div>
        </div>
        <div class="segmented-group">
          <For each={t().settings.languageOptions}>
            {(opt) => (
              <button
                type="button"
                class="segmented-btn"
                classList={{ active: props.settings.language === opt.value }}
                onClick={() => props.onUpdate({ language: opt.value })}
              >
                {opt.label}
              </button>
            )}
          </For>
        </div>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">{t().settings.appearanceLabel}</div>
          <div class="settings-desc">{t().settings.appearanceDesc}</div>
        </div>
        <div class="segmented-group">
          <For each={t().settings.themeOptions}>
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
          <div class="settings-label">{t().settings.layoutSizeLabel}</div>
          <div class="settings-desc">{t().settings.layoutSizeDesc}</div>
        </div>
        <div class="segmented-group">
          <For each={t().settings.layoutSizeOptions}>
            {(opt) => (
              <button
                type="button"
                class="segmented-btn"
                classList={{ active: (props.settings.layout_size || 'default') === opt.value }}
                onClick={() => props.onUpdate({ layout_size: opt.value })}
              >
                {opt.label}
              </button>
            )}
          </For>
        </div>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">{t().settings.hotkeyLabel}</div>
          <div class="settings-desc">{t().settings.hotkeyDesc}</div>
        </div>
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

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">
            {t().settings.launchAtLoginLabel}
            <Show when={props.settings.launch_at_login_status === 'requires_approval'}>
              <span class="sync-pill">{t().settings.launchAtLoginApprovalBadge}</span>
            </Show>
          </div>
          <div class="settings-desc">{t().settings.launchAtLoginDesc}</div>
        </div>
        <div class="settings-btn-pair">
          <Show when={props.settings.launch_at_login_status === 'requires_approval'}>
            <button
              type="button"
              class="settings-action-btn"
              onClick={props.onOpenLoginItemsSettings}
            >
              {t().settings.launchAtLoginOpenSettingsBtn}
            </button>
          </Show>
          <div class="segmented-group">
            <For each={t().settings.launchAtLoginOptions}>
              {(opt) => (
                <button
                  type="button"
                  class="segmented-btn"
                  classList={{ active: props.settings.launch_at_login === opt.value }}
                  onClick={() => props.onUpdate({ launch_at_login: opt.value })}
                >
                  {opt.label}
                </button>
              )}
            </For>
          </div>
        </div>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">{t().settings.shuangpinLabel}</div>
          <div class="settings-desc">{t().settings.shuangpinDesc}</div>
        </div>
        <div class="segmented-group">
          <For each={t().settings.shuangpinOptions}>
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
          <div class="settings-label">{t().settings.retentionLabel}</div>
          <div class="settings-desc">{t().settings.retentionDesc}</div>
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
          <div class="settings-label">{t().settings.clipEnterLabel}</div>
          <div class="settings-desc">{t().settings.clipEnterDesc}</div>
        </div>
        <div class="segmented-group">
          <For each={t().settings.clipEnterOptions}>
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
          <div class="settings-label">
            {t().settings.permissionsLabel}
            <span
              class="sync-pill"
              classList={{
                ready:
                  props.permissions.accessibility_trusted && props.permissions.event_tap_active,
              }}
            >
              {props.permissions.accessibility_trusted && props.permissions.event_tap_active
                ? t().settings.permissionsGrantedTap
                : props.permissions.accessibility_trusted
                  ? t().settings.permissionsGranted
                  : t().settings.permissionsNotGranted}
            </span>
          </div>
          <div class="settings-desc">{t().settings.permissionsDesc}</div>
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
                {t().settings.permissionsBtn}
              </button>
            }
          >
            <button
              type="button"
              class="settings-action-btn"
              onClick={props.onRequestAccessibility}
            >
              {t().settings.grantAccessBtn}
            </button>
          </Show>
          <button type="button" class="settings-action-btn" onClick={props.onOpenOnboarding}>
            {t().settings.setupGuideBtn}
          </button>
        </div>
      </div>

      <div class="settings-row">
        <div class="settings-meta">
          <div class="settings-label">{t().settings.configFileLabel}</div>
          <div class="settings-desc settings-path tabular">{props.settings.config_path}</div>
        </div>
        <div class="settings-btn-pair">
          <button type="button" class="settings-action-btn" onClick={props.onCopyConfigPath}>
            {t().settings.copyPathBtn}
          </button>
          <button type="button" class="settings-action-btn" onClick={props.onOpenConfigFile}>
            {t().settings.openFileBtn}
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
            const d = t().settings;
            switch (s.state) {
              case 'checking':
                return d.updatesChecking;
              case 'downloading':
                return d.updatesDownloading(s.latest ?? '', Math.max(0, Math.min(99, s.progress || 0)));
              case 'verifying':
                return d.updatesVerifying(s.latest ?? '');
              case 'ready_to_restart':
                return d.updatesReady(s.latest ?? '');
              case 'flushing':
              case 'installing':
                return d.updatesInstalling(s.latest ?? '');
              case 'error':
                return d.updatesFailed(s.error);
              case 'available':
                return s.can_apply
                  ? d.updatesAvailableApply(s.latest ?? '')
                  : d.updatesAvailableWeb(s.latest ?? '');
              default:
                return d.updatesCurrent(s.current ?? '');
            }
          };
          return (
            <div class="settings-row">
              <div class="settings-meta">
                <div class="settings-label">
                  {t().settings.updatesLabel}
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
                  {upd().state === 'checking'
                    ? t().settings.updatesCheckingBtn
                    : t().settings.updatesCheckBtn}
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
              <span>{t().settings.syncSectionTitle}</span>
              <span
                class="settings-device-tag tabular"
                title={sync().device_id}
              >
                {formatDeviceLabel(sync().device_id)}
              </span>
            </div>

            <div class="settings-row">
              <div class="settings-meta">
                <div class="settings-label">
                  {t().settings.syncModeLabel}
                  <Show when={sync().mode === 's3'}>
                    <span class="sync-pill" classList={{ ready: sync().s3_has_credentials }}>
                      {sync().s3_has_credentials
                        ? t().settings.syncS3KeysReady
                        : t().settings.syncS3KeysMissing}
                    </span>
                    <span class="sync-pill" classList={{ ready: sync().s3_has_master_key }}>
                      {sync().s3_has_master_key
                        ? t().settings.syncS3KeyReady
                        : t().settings.syncS3KeyMissing}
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
                      ? t().settings.syncDescOff
                      : sync().mode === 'git'
                        ? !sync().git_repo_initialized
                          ? t().settings.syncGitDesc
                          : t().settings.syncDescGit(formatSyncTime(sync().last_sync_ms))
                        : t().settings.syncDescS3(
                            formatSyncTime(sync().last_sync_ms),
                            sync().s3_pending_ops,
                          )}
                </div>
              </div>
              <div class="settings-btn-pair">
                <Show when={sync().mode !== 'off'}>
                  <button
                    type="button"
                    class="settings-action-btn"
                    onClick={() => props.onTriggerSync()}
                  >
                    {t().settings.syncNowBtn}
                  </button>
                </Show>
                <div class="segmented-group">
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: sync().mode === 'off' }}
                    onClick={() => props.onUpdateSync({ mode: 'off' })}
                  >
                    {t().settings.syncModes[0].label}
                  </button>
                  <button
                    type="button"
                    class="segmented-btn"
                    classList={{ active: sync().mode === 'git' }}
                    onClick={() => props.onUpdateSync({ mode: 'git' })}
                  >
                    {t().settings.syncModes[1].label}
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
                    placeholder={t().settings.syncS3EndpointPh}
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
                    placeholder={t().settings.syncS3BucketPh}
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
                    placeholder={t().settings.syncS3RegionPh}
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
                    placeholder={t().settings.syncS3PrefixPh}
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
                    placeholder={t().settings.syncS3AkPh}
                    value={s3AccessKey()}
                    onInput={(e) => setS3AccessKey(e.currentTarget.value)}
                    onKeyDown={(e) => e.stopPropagation()}
                  />
                  <input
                    class="settings-sync-input"
                    type="password"
                    placeholder={t().settings.syncS3SkPh}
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
                    {t().settings.syncS3SaveKeysBtn}
                  </button>
                </div>
                <div class="sync-secret-row">
                  <input
                    class="settings-sync-input"
                    type="password"
                    placeholder={t().settings.syncS3PassPh}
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
                    {sync().s3_has_master_key
                      ? t().settings.syncS3UpdatePassBtn
                      : t().settings.syncS3SetPassBtn}
                  </button>
                </div>
              </div>
            </Show>
          </>
        )}
      </Show>

      <Show
        when={props.accountStatus?.configured || showAccountConnect()}
        fallback={
          <Show when={props.accountStatus !== null}>
            <div class="account-footer-bar">
              <button
                type="button"
                class="account-footer-trigger"
                onClick={() => {
                  setAccountServerUrl(props.accountStatus?.serverUrl ?? '');
                  setShowAccountConnect(true);
                }}
              >
                {t().settings.accountConnectTrigger}
              </button>
            </div>
          </Show>
        }
      >
        <div class="settings-section-head">
          <span>{t().settings.accountSectionTitle}</span>
          <span class="settings-device-tag">
            {t().settings.accountNamespaceTag(props.accountStatus?.namespace || 'default')}
          </span>
        </div>

        <Show
          when={props.accountStatus?.configured ? props.accountStatus : null}
          fallback={
            <div class="sync-config-panel">
              <div class="sync-secret-row">
                <input
                  type="text"
                  class="settings-sync-input"
                  value={accountServerUrl()}
                  onInput={(e) => setAccountServerUrl(e.currentTarget.value)}
                  placeholder={t().settings.accountServerPh}
                />
                <button
                  type="button"
                  class="settings-action-btn"
                  disabled={accountBusy() || !accountServerUrl().trim()}
                  onClick={() => {
                    const url = accountServerUrl().trim();
                    void runAccountOp(
                      async () => {
                        const res = await api.accountConnectServer(url);
                        setShowAccountConnect(false);
                        return res;
                      },
                      t().settings.accountConnectedFeedback,
                    );
                  }}
                >
                  {t().settings.accountConnectBtn}
                </button>
                <button
                  type="button"
                  class="settings-action-btn"
                  disabled={accountBusy()}
                  onClick={() => setShowAccountConnect(false)}
                >
                  {t().settings.accountCancelBtn}
                </button>
              </div>
            </div>
          }
        >
          {(acct) => (
            <>
              <div class="settings-row">
                <div class="settings-meta">
                  <div class="settings-label">
                    {t().settings.accountServerLabel}
                    <span class="sync-pill">{acct().serverUrl}</span>
                  </div>
                  <Show when={acct().lastError}>
                    <div class="settings-desc settings-desc-error">{acct().lastError}</div>
                  </Show>
                </div>
                <div class="account-btn-group">
                  <button
                    type="button"
                    class="settings-action-btn"
                    disabled={accountBusy()}
                    onClick={() => void runAccountOp(() => api.accountRefreshStatus())}
                  >
                    {t().settings.accountRefreshBtn}
                  </button>
                  <button
                    type="button"
                    class="settings-action-btn"
                    disabled={accountBusy()}
                    onClick={() =>
                      void runAccountOp(
                        async () => {
                          const res = await api.accountDisconnectServer();
                          setShowAccountConnect(false);
                          return res;
                        },
                        t().settings.accountDisconnectedFeedback,
                      )
                    }
                  >
                    {t().settings.accountDisconnectBtn}
                  </button>
                </div>
              </div>

              <Show
                when={acct().signedIn}
                fallback={
                  <>
                    <div class="settings-row">
                      <div class="settings-meta">
                        <div class="settings-label">{t().settings.accountSignInLabel}</div>
                        <div class="settings-desc">{t().settings.accountSignInDesc}</div>
                      </div>
                      <div class="account-btn-group">
                        <button
                          type="button"
                          class="settings-action-btn"
                          disabled={accountBusy()}
                          onClick={() => {
                            if (accountBusy()) return;
                            setAccountBusy(true);
                            void api
                              .accountStartBrowserSignIn()
                              .then(() => api.accountGetStatus())
                              .then((s) => props.onAccountStatusChange(s))
                              .catch((err) => props.onFeedback(String(err), true))
                              .finally(() => setAccountBusy(false));
                          }}
                        >
                          {t().settings.accountBrowserBtn}
                        </button>
                        <button
                          type="button"
                          class="settings-action-btn"
                          disabled={accountBusy()}
                          onClick={() =>
                            void runAccountOp(async () => {
                              await api.accountStartDeviceSignIn();
                              return api.accountGetStatus();
                            })
                          }
                        >
                          {t().settings.accountDeviceBtn}
                        </button>
                        <button
                          type="button"
                          class="settings-action-btn"
                          disabled={accountBusy()}
                          onClick={() => setShowRecoveryLogin((v) => !v)}
                        >
                          {t().settings.accountRecoveryToggleBtn}
                        </button>
                      </div>
                    </div>

                    <Show when={acct().pendingDevice}>
                      {(flow) => (
                        <div class="sync-config-panel">
                          <div class="account-device-card">
                            <Show when={flow().qrSvg}>
                              <img
                                class="account-qr-img"
                                src={`data:image/svg+xml;utf8,${encodeURIComponent(flow().qrSvg)}`}
                                alt="QR"
                              />
                            </Show>
                            <div class="account-device-info">
                              <div class="settings-desc">{t().settings.accountPendingDeviceTitle}</div>
                              <div class="account-code-mono">{flow().userCode}</div>
                              <div class="account-btn-group">
                                <button
                                  type="button"
                                  class="settings-action-btn"
                                  onClick={() =>
                                    void api
                                      .openExternalUrl(
                                        flow().verificationUriComplete || flow().verificationUri,
                                      )
                                      .catch((err) => props.onFeedback(String(err), true))
                                  }
                                >
                                  {t().settings.accountOpenVerifyBtn}
                                </button>
                                <button
                                  type="button"
                                  class="settings-action-btn"
                                  disabled={accountBusy()}
                                  onClick={() =>
                                    void runAccountOp(() => api.accountCancelDeviceSignIn())
                                  }
                                >
                                  {t().settings.accountCancelBtn}
                                </button>
                              </div>
                            </div>
                          </div>
                        </div>
                      )}
                    </Show>

                    <Show when={showRecoveryLogin()}>
                      <div class="sync-config-panel">
                        <div class="sync-grid-2">
                          <input
                            type="text"
                            class="settings-sync-input"
                            value={recoveryHandle()}
                            onInput={(e) => setRecoveryHandle(e.currentTarget.value)}
                            placeholder={t().settings.accountHandlePh}
                          />
                          <input
                            type="password"
                            class="settings-sync-input"
                            value={recoveryKeyInput()}
                            onInput={(e) => setRecoveryKeyInput(e.currentTarget.value)}
                            placeholder={t().settings.accountRecoveryPh}
                          />
                        </div>
                        <div class="sync-secret-row">
                          <button
                            type="button"
                            class="settings-action-btn"
                            disabled={
                              accountBusy() || !recoveryHandle().trim() || !recoveryKeyInput().trim()
                            }
                            onClick={() =>
                              void runAccountOp(async () => {
                                const res = await api.accountLoginWithRecoveryKey(
                                  recoveryHandle().trim(),
                                  recoveryKeyInput().trim(),
                                );
                                setRecoveryKeyInput('');
                                setShowRecoveryLogin(false);
                                return res;
                              })
                            }
                          >
                            {t().settings.accountRecoveryLoginBtn}
                          </button>
                        </div>
                      </div>
                    </Show>
                  </>
                }
              >
                <div class="settings-row">
                  <div class="settings-meta">
                    <div class="settings-label">
                      {acct().user
                        ? t().settings.accountSignedInAs(
                            acct().user!.displayName || acct().user!.handle,
                            acct().user!.handle,
                          )
                        : acct().deviceName}
                      <span class={`sync-pill ${acct().vaultUnlocked ? 'ready' : ''}`}>
                        {acct().vaultUnlocked
                          ? t().settings.accountVaultUnlocked
                          : acct().vaultInitialized
                            ? t().settings.accountVaultLocked
                            : t().settings.accountVaultPending}
                      </span>
                    </div>
                    <div class="settings-desc">
                      {t().settings.accountSyncMeta(
                        acct().revision,
                        acct().lastSyncAt || t().common.never,
                      )}
                    </div>
                  </div>
                  <div class="account-btn-group">
                    <button
                      type="button"
                      class="settings-action-btn"
                      disabled={accountBusy() || !acct().vaultUnlocked || acct().syncPaused}
                      onClick={() =>
                        void runAccountOp(
                          () => api.accountSyncNow(),
                          t().settings.accountSyncedFeedback,
                        )
                      }
                    >
                      {t().settings.accountSyncNowBtn}
                    </button>
                    <button
                      type="button"
                      class="settings-action-btn"
                      disabled={accountBusy()}
                      onClick={() =>
                        void runAccountOp(() => api.accountSetSyncPaused(!acct().syncPaused))
                      }
                    >
                      {acct().syncPaused
                        ? t().settings.accountResumeBtn
                        : t().settings.accountPauseBtn}
                    </button>
                    <button
                      type="button"
                      class="settings-action-btn"
                      disabled={accountBusy()}
                      onClick={() =>
                        void runAccountOp(
                          () => api.accountSignOut(),
                          t().settings.accountSignedOutFeedback,
                        )
                      }
                    >
                      {t().settings.accountSignOutBtn}
                    </button>
                  </div>
                </div>

                <Show when={!acct().vaultUnlocked}>
                  <div class="sync-config-panel">
                    <div class="sync-secret-row">
                      <input
                        type="password"
                        class="settings-sync-input"
                        value={vaultUnlockKey()}
                        onInput={(e) => setVaultUnlockKey(e.currentTarget.value)}
                        placeholder={t().settings.accountRecoveryPh}
                      />
                      <button
                        type="button"
                        class="settings-action-btn"
                        disabled={accountBusy() || !vaultUnlockKey().trim()}
                        onClick={() =>
                          void runAccountOp(async () => {
                            const res = await api.accountUnlockWithRecoveryKey(
                              vaultUnlockKey().trim(),
                            );
                            setVaultUnlockKey('');
                            return res;
                          })
                        }
                      >
                        {t().settings.accountUnlockBtn}
                      </button>
                    </div>
                  </div>
                </Show>

                <Show when={acct().sessions.length > 0}>
                  <div class="settings-row">
                    <div class="settings-meta">
                      <div class="settings-label">{t().settings.accountSessionsLabel}</div>
                    </div>
                  </div>
                  <div class="account-sessions-list">
                    <For each={acct().sessions}>
                      {(sess) => (
                        <div class="account-session-row">
                          <div class="account-session-meta">
                            <span class="account-session-name">
                              {sess.deviceName || sess.deviceId}
                              <Show when={sess.current}>
                                <span class="sync-pill ready">
                                  {t().settings.accountCurrentDevice}
                                </span>
                              </Show>
                            </span>
                            <span class="account-session-sub">
                              {sess.platform}
                              {sess.ip ? ` · ${sess.ip}` : ''}
                            </span>
                          </div>
                          <Show when={!sess.current}>
                            <button
                              type="button"
                              class="settings-action-btn"
                              disabled={accountBusy()}
                              onClick={() =>
                                void runAccountOp(() => api.accountRevokeSession(sess.id))
                              }
                            >
                              {t().settings.accountRevokeBtn}
                            </button>
                          </Show>
                        </div>
                      )}
                    </For>
                  </div>
                </Show>
              </Show>
            </>
          )}
        </Show>
      </Show>
    </div>
  );
}
