export type CatalogKind =
  | 'app'
  | 'window'
  | 'system'
  | 'port'
  | 'clipboard'
  | 'snippet'
  | 'quicklink'
  | 'prompt'
  | 'script'
  | 'builtin';

export type LanguagePref = 'system' | 'en' | 'zh';
export type LayoutSize = 'compact' | 'default' | 'large';

export interface BootstrapState {
  language: LanguagePref | string;
  theme: string;
  layout_size: LayoutSize | string;
  interface_font: string;
  text_font: string;
  hotkey: string;
  shuangpin_scheme: string;
  clipboard_enter_action: 'paste' | 'copy' | string;
  config_path: string;
  onboarding_completed: boolean;
  frontmost_app: string | null;
  has_selection: boolean;
  selection_chars: number;
}

export interface SystemPermissionsStatus {
  accessibility_trusted: boolean;
  event_tap_active: boolean;
}

export interface CalcResult {
  input_normalized: string;
  category_label: string;
  result_primary: string;
  detail_secondary: string | null;
  warning: string | null;
}

export interface ProjectedItem {
  id: string;
  kind: CatalogKind;
  badge: string;
  title: string;
  subtitle: string;
  pinned_alias: string | null;
  icon_path: string | null;
  color_hex: string | null;
  arg_slots: string[];
  danger_secondary: boolean;
  requires_confirmation?: boolean;
}

export interface FallbackRow {
  id: string;
  kind: 'web' | 'ai';
  title: string;
  subtitle: string;
  badge: string;
}

export interface RootQueryResponse {
  calc: CalcResult | null;
  items: ProjectedItem[];
  fallback_rows: FallbackRow[];
  is_port_mode: boolean;
}

export interface SettingsSnapshot {
  language: LanguagePref | string;
  theme: 'system' | 'dark' | 'light' | string;
  layout_size: LayoutSize | string;
  interface_font: string;
  text_font: string;
  hotkey: string;
  shuangpin_scheme: 'xiaohe' | 'microsoft' | 'none' | string;
  retention_days: number;
  clipboard_enter_action: 'paste' | 'copy' | string;
  launch_at_login: boolean;
  launch_at_login_status: 'enabled' | 'requires_approval' | 'disabled' | 'unavailable' | string;
  config_path: string;
}

export interface SettingsPatch {
  language?: LanguagePref | string;
  theme?: string;
  layout_size?: LayoutSize | string;
  interface_font?: string;
  text_font?: string;
  hotkey?: string;
  shuangpin_scheme?: string;
  retention_days?: number;
  clipboard_enter_action?: 'paste' | 'copy' | string;
  launch_at_login?: boolean;
}

export type SyncMode = 'off' | 'git' | 's3';

export interface SyncStatusSnapshot {
  mode: SyncMode | string;
  device_id: string;
  last_sync_ms: number | null;
  last_error: string | null;
  git_remote: string;
  git_branch: string;
  git_repo_initialized: boolean;
  s3_endpoint: string;
  s3_region: string;
  s3_bucket: string;
  s3_prefix: string;
  s3_has_credentials: boolean;
  s3_has_master_key: boolean;
  s3_pending_ops: number;
}

export interface SyncConfigPatch {
  mode?: SyncMode;
  git_remote?: string;
  git_branch?: string;
  s3_endpoint?: string;
  s3_region?: string;
  s3_bucket?: string;
  s3_prefix?: string;
}

export interface RankedStat {
  id: string;
  title: string;
  category: string;
  count: number;
  icon_path?: string | null;
  icon_data_uri?: string | null;
}

export interface CategoryStat {
  category: string;
  count: number;
  percentage: number;
}

export interface MonthStat {
  month: number;
  wakes: number;
  actions: number;
}

export interface DayStat {
  date: string;
  count: number;
}

export interface UsageStatsReport {
  year: number | null;
  available_years: number[];
  first_used_date: string | null;
  days_since_install: number;
  total_wakes: number;
  total_actions: number;
  apps_launched: number;
  commands_run: number;
  unique_apps_used: number;
  aliases_count: number;
  active_days: number;
  current_streak_days: number;
  longest_streak_days: number;
  peak_hour: number;
  busiest_weekday: number;
  busiest_month: number;
  actions_per_day: number;
  hourly_distribution: number[];
  weekday_distribution: number[];
  monthly_activity: MonthStat[];
  daily_heatmap: DayStat[];
  category_breakdown: CategoryStat[];
  top_apps: RankedStat[];
  top_items: RankedStat[];
  top_aliases: RankedStat[];
  top_wake_sources?: RankedStat[];
  top_shortcuts?: RankedStat[];
  avg_query_len?: number;
  instant_action_pct?: number;
  late_night_events?: number;
  peak_day_date?: string | null;
  peak_day_count?: number;
  clipboard_actions?: number;
  processes_killed?: number;
  apps_uninstalled?: number;
  estimated_time_saved_secs: number;
}

export interface UninstallAppRow {
  id: string;
  name: string;
  subtitle: string;
  bundle_id: string | null;
  icon_path: string | null;
  is_protected: boolean;
}

export interface UninstallFileItem {
  path: string;
  display_path: string;
  category: string;
  byte_size: number;
  size_label: string;
  selected: boolean;
}

export interface UninstallPlan {
  app_id: string;
  app_name: string;
  bundle_id: string | null;
  app_path: string;
  icon_path: string | null;
  is_running: boolean;
  is_protected: boolean;
  protected_reason: string | null;
  items: UninstallFileItem[];
  total_bytes: number;
  total_size_label: string;
}

export interface UninstallResult {
  trashed_count: number;
  freed_bytes: number;
  freed_size_label: string;
  errors: string[];
}

export type ExecuteResponse =
  | { kind: 'done'; hide_panel: boolean; feedback: string | null }
  | { kind: 'enter_split_inspector'; source: string; title: string }
  | { kind: 'enter_inline_slots'; item_id: string; title: string; slots: string[] }
  | { kind: 'enter_settings' }
  | { kind: 'enter_onboarding' }
  | { kind: 'enter_stats' }
  | { kind: 'enter_uninstall'; app_id: string | null }
  | {
      kind: 'enter_stream_canvas';
      run_id: string;
      prompt_id: string;
      title: string;
      context_badge: string;
      provider_label: string;
      output_mode: 'canvas' | 'replace_selection' | 'copy_and_close';
      has_fallback: boolean;
    };

export interface SplitListItem {
  id: string;
  title: string;
  subtitle: string;
  kind: string;
  color_hex: string | null;
  pinned: boolean;
  time_label: string;
}

export interface ParsedColor {
  r: number;
  g: number;
  b: number;
  a: number;
  hex: string;
  rgb: string;
  hsl: string;
  oklch: string;
}

export type SplitPreviewBody =
  | { preview_type: 'text'; content: string; language: string | null }
  | { preview_type: 'markdown'; content: string }
  | { preview_type: 'image'; data_uri: string; width: number; height: number; size_label: string }
  | { preview_type: 'color'; color: ParsedColor };

export interface SplitPreviewMeta {
  source_label: string;
  time_label: string;
  size_label: string;
}

export interface SplitPreviewResponse {
  id: string;
  body: SplitPreviewBody;
  meta: SplitPreviewMeta;
}

export interface SecondaryAction {
  id: string;
  title: string;
  shortcut: string | null;
  danger: boolean;
}

export interface WakePayload {
  language: LanguagePref | string;
  theme: string;
  layout_size: LayoutSize | string;
  interface_font: string;
  text_font: string;
  clipboard_enter_action: 'paste' | 'copy' | string;
  prebuffered: string;
  frontmost_app: string | null;
  has_selection: boolean;
  selection_chars: number;
  preserve_state: boolean;
  applied_height: number;
  initial_root: RootQueryResponse | null;
}

export interface HiddenResetPayload {
  initial_root: RootQueryResponse;
  applied_height: number;
  layout_size: LayoutSize | string;
}

export interface FooterFeedbackEvent {
  message: string;
  is_error: boolean;
}

export type StreamEvent =
  | { type: 'started'; run_id: string; title: string; context_badge: string; provider_label: string }
  | { type: 'chunk'; run_id: string; delta: string }
  | { type: 'script_item'; run_id: string; item: { id: string; title: string; subtitle?: string } }
  | { type: 'done'; run_id: string; elapsed_ms: number; total_chars: number }
  | { type: 'error'; run_id: string; message: string; status_code: number | null; exit_code: number | null }
  | { type: 'cancelled'; run_id: string };

export type ViewMode =
  | 'root'
  | 'split'
  | 'canvas'
  | 'slots'
  | 'settings'
  | 'onboarding'
  | 'stats'
  | 'uninstall';

export type UpdatePhase =
  | 'idle'
  | 'checking'
  | 'available'
  | 'downloading'
  | 'verifying'
  | 'ready_to_restart'
  | 'flushing'
  | 'installing'
  | 'error';

export interface UpdateStatus {
  current: string;
  latest?: string;
  available: boolean;
  state: UpdatePhase;
  progress: number;
  can_apply: boolean;
  release_url?: string;
  notes?: string;
  error?: string;
}

export interface WindowGeometry {
  visible: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
  maximized: boolean;
  fullscreen: boolean;
}

export interface UpdateHandoffPayload {
  schema_version: number;
  from_version: string;
  to_version: string;
  created_at_ms: number;
  ttl_ms: number;
  window?: WindowGeometry;
  app_state: Record<string, unknown>;
}

export interface AccountUser {
  id: string;
  email: string;
  handle: string;
  displayName: string;
  plan: string;
  isOwner: boolean;
  status: string;
}

export interface AccountSession {
  id: string;
  deviceId: string;
  deviceName: string;
  platform: string;
  ip: string;
  createdAt: string;
  lastUsedAt: string;
  current: boolean;
}

export interface PendingDeviceFlow {
  deviceCode: string;
  userCode: string;
  verificationUri: string;
  verificationUriComplete: string;
  qrSvg: string;
  expiresAtMs: number;
  intervalSecs: number;
}

export interface AccountStatus {
  configured: boolean;
  serverUrl: string;
  appId: string;
  namespace: string;
  signedIn: boolean;
  vaultUnlocked: boolean;
  vaultInitialized: boolean;
  syncPaused: boolean;
  includeSecrets: boolean;
  syncing: boolean;
  pendingSync: boolean;
  revision: number;
  lastSyncAt: string;
  lastError: string;
  deviceId: string;
  deviceName: string;
  user: AccountUser | null;
  pendingDevice: PendingDeviceFlow | null;
  sessions: AccountSession[];
}
