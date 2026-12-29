import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AccountStatus,
  BootstrapState,
  ExecuteResponse,
  FooterFeedbackEvent,
  HiddenResetPayload,
  PendingDeviceFlow,
  RootQueryResponse,
  SecondaryAction,
  SettingsPatch,
  SettingsSnapshot,
  SplitListItem,
  SplitPreviewResponse,
  StreamEvent,
  SyncConfigPatch,
  SyncStatusSnapshot,
  SystemPermissionsStatus,
  UninstallAppRow,
  UninstallPlan,
  UninstallResult,
  UpdateHandoffPayload,
  UpdateStatus,
  UsageStatsReport,
  WakePayload,
} from '../types/ipc';

export function assetUrl(path: string | null): string | null {
  if (!path) return null;
  const slash = path.lastIndexOf('/');
  const filename = slash >= 0 ? path.slice(slash + 1) : path;
  if (filename.endsWith('.png') && path.includes('/beck/icons/')) {
    return `beckicon://localhost/${encodeURIComponent(filename)}`;
  }
  try {
    return convertFileSrc(path);
  } catch {
    return null;
  }
}

export const api = {
  getBootstrapState: () => invoke<BootstrapState>('get_bootstrap_state'),
  queryRoot: (query: string) => invoke<RootQueryResponse>('query_root', { query }),
  executeRootItem: (
    itemId: string,
    secondary: boolean,
    manualArgs?: Record<string, string>,
    rawQuery?: string,
  ) =>
    invoke<ExecuteResponse>('execute_root_item', {
      itemId,
      secondary,
      manualArgs: manualArgs ?? null,
      rawQuery: rawQuery ?? null,
    }),
  executeCalcAction: (value: string, inject: boolean) =>
    invoke<string>('execute_calc_action', { value, inject }),
  executeFallback: (kind: 'web' | 'ai', query: string) =>
    invoke<ExecuteResponse>('execute_fallback', { kind, query }),
  querySplitItems: (source: string, query: string, kindFilter?: string | null) =>
    invoke<SplitListItem[]>('query_split_items', {
      source,
      query,
      kindFilter: kindFilter ?? null,
    }),
  getSplitPreview: (source: string, itemId: string) =>
    invoke<SplitPreviewResponse | null>('get_split_preview', { source, itemId }),
  executeSplitItem: (source: string, itemId: string, copyOnly: boolean) =>
    invoke<string>('execute_split_item', { source, itemId, copyOnly }),
  getSecondaryActions: (source: string, itemId: string) =>
    invoke<SecondaryAction[]>('get_secondary_actions', { source, itemId }),
  executeSecondaryAction: (
    source: string,
    itemId: string,
    actionId: string,
    extra?: string,
  ) =>
    invoke<string>('execute_secondary_action', {
      source,
      itemId,
      actionId,
      extra: extra ?? null,
    }),
  streamRetryOrFollowup: (
    promptId: string,
    previousOutput: string | null,
    followupInstruction: string | null,
    useFallback: boolean,
  ) =>
    invoke<ExecuteResponse>('stream_retry_or_followup', {
      promptId,
      previousOutput,
      followupInstruction,
      useFallback,
    }),
  streamFinishAction: (text: string, replaceSelection: boolean) =>
    invoke<string>('stream_finish_action', { text, replaceSelection }),
  cancelActiveStream: () => invoke<boolean>('cancel_active_stream'),
  panelResize: (height: number) => invoke<void>('panel_resize', { height }),
  setPanelCustomSize: (width: number, height: number) =>
    invoke<void>('set_panel_custom_size', { width, height }),
  panelHide: () => invoke<void>('panel_hide'),
  revealInitialPanel: () => invoke<void>('reveal_initial_panel'),
  panelReadyFlush: () => invoke<string>('panel_ready_flush'),
  setPanelTheme: (dark: boolean) => invoke<void>('set_panel_theme', { dark }),
  openConfigFile: () => invoke<void>('open_config_file'),
  copyTextSilent: (text: string) => invoke<void>('copy_text_silent', { text }),
  getSettings: () => invoke<SettingsSnapshot>('get_settings'),
  updateSettings: (patch: SettingsPatch) => invoke<SettingsSnapshot>('update_settings', { patch }),
  getSyncStatus: () => invoke<SyncStatusSnapshot>('get_sync_status'),
  updateSyncConfig: (patch: SyncConfigPatch) =>
    invoke<SyncStatusSnapshot>('update_sync_config', { patch }),
  saveS3Credentials: (accessKey: string, secretKey: string) =>
    invoke<string>('save_s3_credentials', { accessKey, secretKey }),
  setupSyncPassphrase: (passphrase: string) =>
    invoke<string>('setup_sync_passphrase', { passphrase }),
  triggerSyncNow: () => invoke<string>('trigger_sync_now'),
  getUsageStats: (year: number | null) => invoke<UsageStatsReport>('get_usage_stats', { year }),
  recordShortcut: (key: string, label: string) =>
    invoke<void>('record_shortcut', { key, label }).catch(() => {}),
  exportUsageStats: (year: number | null) => invoke<string>('export_usage_stats', { year }),
  exportWrappedPng: (year: number | null, pngBase64: string) =>
    invoke<string>('export_wrapped_png', { year, pngBase64 }),
  listUninstallableApps: (query: string) =>
    invoke<UninstallAppRow[]>('list_uninstallable_apps', { query }),
  inspectUninstallPlan: (appId: string) =>
    invoke<UninstallPlan | null>('inspect_uninstall_plan', { appId }),
  executeUninstallApp: (appId: string, selectedPaths: string[]) =>
    invoke<UninstallResult>('execute_uninstall_app', { appId, selectedPaths }),
  updaterGetStatus: () => invoke<UpdateStatus>('updater_get_status'),
  updaterCheckNow: () => invoke<UpdateStatus>('updater_check_now'),
  updaterDownloadUpdate: () => invoke<UpdateStatus>('updater_download_update'),
  updaterCommitRestart: (appState: Record<string, unknown>) =>
    invoke<void>('updater_commit_restart', { appState }),
  updaterTakeHandoff: () => invoke<UpdateHandoffPayload | null>('updater_take_handoff'),
  openExternalUrl: (url: string) => invoke<void>('open_external_url', { url }),
  getPermissionsStatus: () => invoke<SystemPermissionsStatus>('get_permissions_status'),
  requestAccessibilityPermission: () =>
    invoke<SystemPermissionsStatus>('request_accessibility_permission'),
  openAccessibilitySettings: () => invoke<void>('open_accessibility_settings'),
  openKeyboardShortcutsSettings: () => invoke<void>('open_keyboard_shortcuts_settings'),
  openLoginItemsSettings: () => invoke<void>('open_login_items_settings'),
  completeOnboarding: () => invoke<void>('complete_onboarding'),
  accountGetStatus: () => invoke<AccountStatus>('account_get_status'),
  accountConnectServer: (serverUrl: string) =>
    invoke<AccountStatus>('account_connect_server', { serverUrl }),
  accountDisconnectServer: () => invoke<AccountStatus>('account_disconnect_server'),
  accountSignOut: () => invoke<AccountStatus>('account_sign_out'),
  accountStartBrowserSignIn: () => invoke<string>('account_start_browser_sign_in'),
  accountStartDeviceSignIn: () => invoke<PendingDeviceFlow>('account_start_device_sign_in'),
  accountCancelDeviceSignIn: () => invoke<AccountStatus>('account_cancel_device_sign_in'),
  accountLoginWithRecoveryKey: (handle: string, recoveryKey: string) =>
    invoke<AccountStatus>('account_login_with_recovery_key', { handle, recoveryKey }),
  accountUnlockWithRecoveryKey: (recoveryKey: string) =>
    invoke<AccountStatus>('account_unlock_with_recovery_key', { recoveryKey }),
  accountRefreshStatus: () => invoke<AccountStatus>('account_refresh_status'),
  accountRevokeSession: (sessionId: string) =>
    invoke<AccountStatus>('account_revoke_session', { sessionId }),
  accountSetSyncPaused: (paused: boolean) =>
    invoke<AccountStatus>('account_set_sync_paused', { paused }),
  accountSyncNow: () => invoke<AccountStatus>('account_sync_now'),
};

export function onUpdaterStatus(cb: (status: UpdateStatus) => void): Promise<UnlistenFn> {
  return listen<UpdateStatus>('updater-status', (ev) => cb(ev.payload));
}

export function onWake(cb: (payload: WakePayload) => void): Promise<UnlistenFn> {
  return listen<WakePayload>('beck:wake', (ev) => cb(ev.payload));
}

export function onHidden(cb: (payload: HiddenResetPayload) => void): Promise<UnlistenFn> {
  return listen<HiddenResetPayload>('beck:hidden', (ev) => cb(ev.payload));
}

export function onStream(cb: (ev: StreamEvent) => void): Promise<UnlistenFn> {
  return listen<StreamEvent>('beck:stream', (ev) => cb(ev.payload));
}

export function onFeedback(cb: (ev: FooterFeedbackEvent) => void): Promise<UnlistenFn> {
  return listen<FooterFeedbackEvent>('beck:feedback', (ev) => cb(ev.payload));
}

export function onCatalogUpdated(cb: () => void): Promise<UnlistenFn> {
  return listen('beck:catalog-updated', () => cb());
}

export function onClipboardUpdated(cb: () => void): Promise<UnlistenFn> {
  return listen('beck:clipboard-updated', () => cb());
}

export function onAccountStatus(cb: (status: AccountStatus) => void): Promise<UnlistenFn> {
  return listen<AccountStatus>('beck://account-status', (ev) => cb(ev.payload));
}

export function onAccountSyncApplied(cb: (changed: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>('beck://account-sync-applied', (ev) => cb(ev.payload));
}
