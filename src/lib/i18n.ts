import { createMemo, createSignal } from 'solid-js';
import type { LanguagePref, ProjectedItem } from '../types/ipc';

export type Locale = 'en' | 'zh';

function detectSystemLocale(): Locale {
  if (typeof navigator === 'undefined') return 'en';
  const langs = [navigator.language, ...(navigator.languages ?? [])].filter(Boolean);
  for (const lang of langs) {
    if (lang.toLowerCase().startsWith('zh')) return 'zh';
  }
  return 'en';
}

export function normalizeLanguagePref(pref: string | undefined | null): LanguagePref {
  const v = (pref ?? '').trim().toLowerCase();
  if (v === 'zh' || v === 'zh-cn' || v === 'zh-hans') return 'zh';
  if (v === 'en' || v === 'en-us') return 'en';
  return 'system';
}

const [languagePrefSignal, setLanguagePrefSignal] = createSignal<LanguagePref>('system');

export const languagePref = languagePrefSignal;

export function setLanguagePref(pref: string | undefined | null): void {
  const norm = normalizeLanguagePref(pref);
  setLanguagePrefSignal(norm);
  if (typeof document !== 'undefined') {
    document.documentElement.lang = norm === 'zh' || (norm === 'system' && detectSystemLocale() === 'zh')
      ? 'zh-CN'
      : 'en';
  }
}

export const locale = createMemo<Locale>(() => {
  const pref = languagePrefSignal();
  if (pref === 'zh') return 'zh';
  if (pref === 'en') return 'en';
  return detectSystemLocale();
});

interface BuiltinCopy {
  title: string;
  subtitle: string;
  badge?: string;
}

const EN = {
  common: {
    back: 'Back',
    cancel: 'Cancel',
    copy: 'Copy',
    paste: 'Paste',
    open: 'Open',
    run: 'Run',
    save: 'Save',
    skip: 'Skip',
    clear: 'Clear',
    reset: 'Reset',
    retry: 'Retry',
    stop: 'Stop',
    actions: 'Actions',
    settings: 'Settings',
    previous: 'Previous',
    continue: 'Continue',
    never: 'Never',
    justNow: 'just now',
    minutesAgo: (m: number) => `${m}m ago`,
    hoursAgo: (h: number) => `${h}h ago`,
    daysAgo: (d: number) => `${d}d ago`,
  },

  header: {
    searchPlaceholder: 'Search apps, commands, :port, or calculate…',
    clearTitle: 'Clear (Esc)',
    backToSearchTitle: 'Back to search (Esc)',
    stopStreamingTitle: 'Stop streaming (Esc)',
    finishOnboardingTitle: 'Finish & go to search (Esc)',
    filterPlaceholder: (title: string) => `Filter ${title.toLowerCase()}…`,
    followupPlaceholder: 'Follow-up instruction (↵ to send, empty ↵ to copy)…',
    uninstallBadge: 'Uninstall',
    uninstallPlaceholder: 'Filter applications to uninstall…',
    settingsTitle: 'Settings',
    welcomeTitle: 'Welcome to Beck',
    statsTitle: 'Stats & Wrapped',
    statsSubtitle: 'Local telemetry · state.db',
    slotPlaceholder: 'value',
  },

  root: {
    paramsTitle: (slots: string[]) => `Parameters: ${slots.join(', ')}`,
    noPortMatching: (q: string) => `No listening process matching ${q}`,
    noPortsDetected: 'No listening TCP/UDP ports detected',
    itemsCount: (n: number) => `${n} ${n === 1 ? 'item' : 'items'}`,
    portsCount: (n: number) => `${n} listening ${n === 1 ? 'port' : 'ports'}`,
    charsSelected: (app: string, n: number) => `${app} · ${n} chars selected`,
    confirmBadge: 'Confirm ↵',
    confirmPrompt: (title: string) => `Press ↵ again to confirm "${title}" · ⎋ cancel`,
    footer: {
      copyResult: 'Copy Result',
      inject: 'Inject',
      open: 'Open',
      reveal: 'Reveal',
      tile: 'Tile',
      fillArgs: 'Fill Args',
      insert: 'Insert',
      copyOnly: 'Copy Only',
      openUrl: 'Open URL',
      copyUrl: 'Copy URL',
      run: 'Run',
      confirmRun: 'Confirm',
      send: 'Send',
      replaceSelection: 'Replace Selection',
      settingsHint: '⌘, or ⎋ to return',
      statsHint: 'Stored locally in state.db',
      slotsHint: '⇥ next · ⌫ cancel',
      uninstallHint: (n: number) => `${n} apps · Trash is reversible`,
      moveToTrash: 'Move to Trash',
      confirmTrash: 'Confirm Trash',
      onboardingSummary: (step: number, total: number) =>
        `Step ${step} of ${total} · ← → switch · ⎋ skip`,
      startUsingBeck: 'Start Using Beck',
    },
  },

  split: {
    clipboardTitle: 'Clipboard History',
    snippetsTitle: 'Snippets',
    processesTitle: 'Kill Process',
    processesPlaceholder: 'Filter by name, PID, or path…',
    processesCount: (n: number) => `${n} ${n === 1 ? 'process' : 'processes'}`,
    terminate: 'Terminate',
    forceKill: 'Force Kill',
    noEntries: 'No matching entries',
    nothingSelected: 'Nothing selected',
    pinned: 'Pinned',
    imageUnavailable: 'Image preview unavailable',
    copyColor: (label: string) => `Copy ${label}`,
    metaSource: 'Source',
    metaRecorded: 'Recorded',
    metaSize: 'Size',
    metaPid: 'PID',
    metaMemory: 'Memory',
    metaThreads: 'Threads',
    filters: {
      all: 'All',
      pinned: 'Pinned',
      text: 'Text',
      image: 'Image',
      url: 'Link',
      color: 'Color',
    },
    filterTabTip: 'Tab to switch filter',
  },

  stream: {
    errorHint: 'Retry with fallback model or check provider settings.',
    retryBtn: 'Retry ⌘R',
    settingsBtn: 'Settings ⌘,',
    waiting: 'Waiting for response…',
    latest: 'Latest',
    charsSummary: (provider: string, chars: number, secs: string) =>
      `${provider} · ${chars} chars · ${secs}s`,
  },

  popover: {
    aliasPrompt: 'Pin shortcut alias (always ranks first):',
    aliasPlaceholder: 'e.g. c, tr, cb',
    filterPlaceholder: 'Filter actions…',
    noActions: 'No matching actions',
  },

  onboarding: {
    steps: [
      { id: 'language', label: '1. Language' },
      { id: 'permissions', label: '2. Permissions' },
      { id: 'preferences', label: '3. Preferences' },
      { id: 'guide', label: '4. Quick Start' },
    ],
    langTitle: 'Choose Your Language / 选择界面语言',
    langSubtitle:
      'Pick the display language for Beck. You can switch anytime in Settings (⌘,).',
    langSystem: 'Follow macOS System Language',
    langZhTitle: '简体中文',
    langZhDesc: '地道中文界面，支持拼音首字母与双拼应用搜索',
    langEnTitle: 'English',
    langEnDesc: 'Crisp macOS-native English interface & keyboard workflows',

    permTitle: 'Enable macOS Accessibility',
    permSubtitle:
      'Lets Beck intercept your wake shortcut ahead of Chrome & fullscreen apps, read selected text for AI, paste snippets, and tile windows.',
    permCardTitle: 'Accessibility Permission',
    permBadgeReady: 'Granted · High-Priority Active',
    permBadgeAttaching: 'Granted · Attaching Tap…',
    permBadgeNeeded: 'Action Needed',
    permDescGranted:
      'High-priority event tap is active — Beck will wake reliably even in Chrome.',
    permDescNeeded:
      'Enable Beck in System Settings → Privacy & Security → Accessibility. Status updates automatically.',
    permGrantBtn: 'Grant Access',
    permOpenSettingsBtn: 'Open Settings',
    permCards: [
      {
        title: 'High-Priority Hotkey',
        desc: 'Intercepts your wake shortcut before Chrome, web apps, or fullscreen views swallow it.',
      },
      {
        title: 'Selection & Cursor Paste',
        desc: 'Captures selected text for AI prompts and pastes snippets or results directly at cursor.',
      },
      {
        title: 'Window Tiling',
        keycap: 'left',
        desc: 'Snap and resize the frontmost window with instant commands like left, right, or max.',
      },
      {
        title: 'Silent Snippets',
        keycap: ';date',
        desc: 'Type short trigger keywords anywhere to expand timestamps, templates, or signatures.',
      },
    ],
    permTipSpotlightPrefix: 'Using',
    permTipSpotlightSuffix:
      "? Disable Spotlight's shortcut in macOS Keyboard Shortcuts to avoid conflicts.",
    permKeyboardShortcutsBtn: 'Keyboard Shortcuts…',

    prefTitle: 'Tailor Core Preferences',
    prefSubtitlePrefix: 'Pick your wake shortcut, look, and typing defaults. Saved live to',
    prefHotkeyLabel: 'Global Wake Hotkey',
    prefHotkeyDesc: 'Click to record any modifier + key combo, or pick a preset',
    prefAppearanceLabel: 'Appearance',
    prefAppearanceDesc: 'Follow macOS or lock to Dark / Light theme',
    prefLayoutLabel: 'Window & Text Size',
    prefLayoutDesc: 'Scale panel dimensions and typography together for comfortable reading',
    prefShuangpinLabel: 'Chinese Shuangpin',
    prefShuangpinDesc: 'Fuzzy-search Chinese apps & commands with Pinyin initials or Shuangpin',
    prefClipEnterLabel: 'Clipboard Enter (↵)',
    prefClipEnterDesc: 'Choose whether Enter copies silently or pastes straight into your active app',
    prefFooterTipPrefix: 'Fonts, clipboard retention, and Git / S3 sync are always available in',
    prefFooterTipSuffix: 'Settings.',

    guideTitle: 'Quick Start Cheat Sheet',
    guideSubtitlePrefix: 'Press',
    guideSubtitleSuffix: 'anywhere to summon Beck. Here are the fastest ways to use it:',
    guideCards: [
      {
        title: 'Apps & Quicklinks',
        keycap: '⌘1–8',
        desc: 'Fuzzy-search apps (English / Pinyin) or type gh / mdn. Hold ⌘ to jump straight to rows 1–8.',
      },
      {
        title: 'Inline Calc & Ports',
        keycap: ':3000',
        desc: 'Compute 128*24, parse #0f172a, generate uuid / now, or type :port to inspect & kill processes.',
      },
      {
        title: 'Clipboard & Snippets',
        keycap: 'cb',
        desc: 'Type cb to search text, images & colors with preview, or sn to browse parameterized snippets.',
      },
      {
        title: 'Windows, AI & Uninstall',
        keycap: 'explain',
        desc: 'Type left / max to tile windows, select text before waking Beck for AI, or uninstall to clean leftovers.',
      },
    ],
    shortcuts: [
      { key: '↵', label: 'Run' },
      { key: '⌘↵', label: 'Secondary' },
      { key: '⌘K', label: 'Actions & Alias' },
      { key: '⌘,', label: 'Settings' },
      { key: '⎋', label: 'Back' },
      { key: '⌘⎋', label: 'Hide' },
    ],
  },

  settings: {
    languageLabel: 'Language',
    languageDesc: 'Choose English, Simplified Chinese, or follow macOS',
    languageOptions: [
      { value: 'system', label: 'System' },
      { value: 'en', label: 'English' },
      { value: 'zh', label: '简体中文' },
    ],
    appearanceLabel: 'Appearance',
    appearanceDesc: 'Switch between System, Dark, and Light themes',
    themeOptions: [
      { value: 'system', label: 'System' },
      { value: 'dark', label: 'Dark' },
      { value: 'light', label: 'Light' },
    ],
    layoutSizeLabel: 'Window & Text Size',
    layoutSizeDesc: 'Choose a balanced preset for panel dimensions and typography scale',
    layoutSizeOptions: [
      { value: 'compact', label: 'Compact' },
      { value: 'default', label: 'Default' },
      { value: 'large', label: 'Large' },
    ],
    interfaceFontLabel: 'Interface Font',
    interfaceFontDesc: 'Search bar, list titles, menus, and settings',
    textFontLabel: 'Content & Mono Font',
    textFontDesc: 'Clipboard previews, AI output, and code blocks',
    resetFontTitle: (f: string) => `Reset to ${f}`,
    hotkeyLabel: 'Global Wake Hotkey',
    hotkeyDesc: 'Click to record any modifier + key combo (Esc cancels)',
    hotkeyPressKeys: 'Press keys…',
    hotkeyIncludeMod: 'Include ⌘ ⌥ ⌃ or ⇧',
    launchAtLoginLabel: 'Launch at Login',
    launchAtLoginDesc: 'Automatically start Beck in the background when you sign in to macOS',
    launchAtLoginOptions: [
      { value: true, label: 'On' },
      { value: false, label: 'Off' },
    ],
    launchAtLoginApprovalBadge: 'Approval Needed',
    launchAtLoginOpenSettingsBtn: 'Login Items',
    shuangpinLabel: 'Chinese Shuangpin Scheme',
    shuangpinDesc: 'Controls Chinese app & command fuzzy matching alongside full Pinyin',
    shuangpinOptions: [
      { value: 'xiaohe', label: 'Xiaohe' },
      { value: 'microsoft', label: 'Microsoft' },
      { value: 'none', label: 'Off' },
    ],
    retentionLabel: 'Clipboard Retention',
    retentionDesc: 'Auto-prune unpinned clipboard history older than selected days',
    clipEnterLabel: 'Clipboard Enter Action',
    clipEnterDesc: 'Choose whether ↵ copies to clipboard or pastes into the active app',
    clipEnterOptions: [
      { value: 'copy', label: 'Copy' },
      { value: 'paste', label: 'Paste' },
    ],
    permissionsLabel: 'Accessibility & Setup Guide',
    permissionsDesc:
      'Required for high-priority global hotkey over Chrome, selection capture, pasting & tiling',
    permissionsGrantedTap: 'Granted · High-Priority',
    permissionsGranted: 'Granted',
    permissionsNotGranted: 'Not Granted',
    permissionsBtn: 'Permissions',
    grantAccessBtn: 'Grant Access',
    setupGuideBtn: 'Setup Guide',
    configFileLabel: 'Configuration File',
    copyPathBtn: 'Copy Path',
    openFileBtn: 'Open File',
    updatesLabel: 'Software Updates',
    updatesChecking: 'Checking for updates…',
    updatesDownloading: (v: string, pct: number) => `Downloading v${v} (${pct}%)…`,
    updatesVerifying: (v: string) => `Verifying signature for v${v}…`,
    updatesReady: (v: string) => `v${v} verified and ready to restart`,
    updatesInstalling: (v: string) => `Saving state & restarting into v${v}…`,
    updatesFailed: (err?: string) => (err ? `Update failed: ${err}` : 'Update failed'),
    updatesAvailableApply: (v: string) => `v${v} available — signed seamless update ready`,
    updatesAvailableWeb: (v: string) => `v${v} available on GitHub Releases`,
    updatesCurrent: (v: string) =>
      v ? `Running Beck v${v} · Up to date` : 'Signed auto-updates enabled',
    updatesCheckBtn: 'Check Now',
    updatesCheckingBtn: 'Checking…',
    updatesRestartBtn: 'Restart Now',
    updatesRetryBtn: 'Retry Update',
    updatesInstallBtn: (v: string) => `Update to v${v}`,
    updatesViewReleaseBtn: 'View Release',
    syncSectionTitle: 'Cross-Device Sync',
    syncDeviceLabel: (short: string) => `Device ID · ${short}`,
    syncModeLabel: 'Sync Mode',
    syncModes: [
      { value: 'off', label: 'Off' },
      { value: 'git', label: 'Git' },
      { value: 's3', label: 'S3 / R2 (E2EE)' },
    ],
    syncDescOff: 'Local-only storage (no network sync)',
    syncDescGit: (last: string) => `Plain-text ~/.config/beck/ via Git · Last sync ${last}`,
    syncDescS3: (last: string, pending: number) =>
      `Encrypted clipboard & config sync · Last sync ${last} · ${pending} pending`,
    syncNowBtn: 'Sync Now',
    syncingBtn: 'Syncing…',
    syncGitRepoLabel: 'Git Repository',
    syncGitReady: 'Initialized',
    syncGitUninit: 'Not Initialized',
    syncGitDesc: 'Auto-pushes edits in ~/.config/beck/ (excludes local.toml)',
    syncS3Label: 'S3 / Cloudflare R2 (End-to-End Encrypted)',
    syncS3KeysReady: 'Keys Ready',
    syncS3KeysMissing: 'Keys Missing',
    syncS3KeyReady: 'Master Key Ready',
    syncS3KeyMissing: 'Passphrase Needed',
    syncS3Desc: 'Encrypts clipboard & config locally with AES-256-GCM before upload',
    syncS3EndpointPh: 'Endpoint (e.g. https://<id>.r2.cloudflarestorage.com)',
    syncS3BucketPh: 'Bucket name',
    syncS3RegionPh: 'Region (auto / us-east-1)',
    syncS3PrefixPh: 'Prefix (beck/)',
    syncS3AkPh: 'S3 Access Key (saved to Keychain)',
    syncS3SkPh: 'S3 Secret Key',
    syncS3SaveKeysBtn: 'Save Keys',
    syncS3PassPh: 'Master Sync Passphrase (Argon2id · same across all Macs)',
    syncS3UpdatePassBtn: 'Verify / Update',
    syncS3SetPassBtn: 'Set Passphrase',
  },

  stats: {
    loading: 'Loading local stats…',
    wrappedTab: 'Wrapped',
    detailsTab: 'Details',
    allTime: 'All Time',
    exportPng: 'Export PNG',
    exportingPng: 'Exporting…',
    exportJson: 'Export JSON',
    wakes: 'Wakes',
    actions: 'Actions',
    activeDays: 'Active Days',
    bestStreak: 'Best Streak',
    streakNow: (d: number) => `Streak · now ${d}d`,
    streakTitle: (d: number) => `Current streak: ${d}d`,
    timeSaved: 'Time Saved',
    topApps: 'Top Applications',
    topAppsEmpty: 'Launch apps through Beck to populate rankings',
    byCategory: 'By Category',
    byCategoryEmpty: 'No actions recorded yet',
    hourlyActivity: 'Hourly Activity (24h)',
    hourlyHover: (hr: string, count: number) => `${hr}:00 · ${count} events`,
    hourlyPeak: (hr: string, day: string) => `Peak ${hr}:00 · Busiest ${day}`,
    weekdays: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'],
    durationSec: (s: number) => `${s}s`,
    durationMin: (m: number) => `${m}m`,
    durationHr: (h: number, m: number) => (m > 0 ? `${h}h ${m}m` : `${h}h`),
    categories: {
      app: 'Apps',
      clipboard: 'Clipboard',
      snippet: 'Snippets',
      quicklink: 'Quicklinks',
      prompt: 'AI Prompts',
      script: 'Scripts',
      window: 'Windows',
      system: 'System',
      port: 'Ports',
      builtin: 'Commands',
      launcher: 'Launcher',
    } as Record<string, string>,
  },

  uninstall: {
    noApps: 'No matching applications',
    scanning: 'Scanning ~/Library leftovers…',
    selectApp: 'Select an application',
    runningWillQuit: 'Running · will quit',
    protected: 'Protected',
    itemsCount: (n: number) => `${n} items`,
    protectedFallback: 'Protected macOS system application cannot be uninstalled.',
    selectAll: 'Select All',
    deselectAll: 'Deselect All',
    confirmHint: 'Press ⌘↵ again or click · ⎋ cancel',
    selectedMovesToTrash: (count: number, total: number) =>
      `${count}/${total} · moves to Trash`,
    movingToTrash: 'Moving to Trash…',
    confirmTrashBtn: (count: number, size: string) => `Confirm Trash (${count} · ${size})`,
    moveToTrashBtn: (size: string) => `Move to Trash (${size})`,
  },

  updatePill: {
    downloading: (v: string, pct: number) => `Downloading v${v} (${pct}%)`,
    verifying: (v: string) => `Verifying signature for v${v}…`,
    ready: (v: string) => `v${v} ready — click to save & restart cleanly`,
    installing: (v: string) => `Saving state & restarting into v${v}…`,
    error: (err?: string) =>
      err ? `Update failed: ${err} — click to retry` : 'Update failed — click to retry',
    availableApply: (v: string) => `Update to v${v} — click to download & restart`,
    availableWeb: (v: string) => `v${v} available — click to open GitHub release`,
  },

  feedback: {
    languageUpdated: (label: string) => `Language: ${label}`,
    appearanceUpdated: (label: string) => `Appearance: ${label}`,
    layoutSizeUpdated: (label: string) => `Layout size: ${label}`,
    uiFontUpdated: (f: string) => `Interface font: ${f}`,
    textFontUpdated: (f: string) => `Text font: ${f}`,
    hotkeyUpdated: (hk: string) => `Hotkey updated: ${hk}`,
    launchAtLoginEnabled: 'Launch at Login: On',
    launchAtLoginDisabled: 'Launch at Login: Off',
    launchAtLoginRequiresApproval: 'Approve Beck in System Settings → Login Items',
    shuangpinUpdated: (label: string) => `Shuangpin: ${label}`,
    retentionUpdated: (d: number) => `Retention: ${d}d`,
    clipEnterUpdated: (label: string) => `Clipboard ↵: ${label}`,
    syncSaved: 'Sync settings saved',
    copiedConfigPath: 'Copied config path',
    accessibilityAlreadyGranted: 'Accessibility permission already granted',
    accessibilityEnableHint: 'Enable Beck in System Settings → Accessibility',
    onboardingReady: 'All set — press your hotkey anytime',
    streamCancelled: 'Stream cancelled',
    actionCancelled: 'Action cancelled',
    emptyingTrash: 'Emptying Trash…',
    ejectingDisks: 'Ejecting disks…',
    trashCancelled: 'Trash confirmation cancelled',
    updatedTo: (v: string) => `Updated to v${v}`,
    exportedStats: (file: string) => `Exported JSON & copied path: ${file}`,
  },

  builtins: {} as Record<string, BuiltinCopy>,
  badges: {} as Record<string, string>,
};

const ZH: typeof EN = {
  common: {
    back: '返回',
    cancel: '取消',
    copy: '复制',
    paste: '粘贴',
    open: '打开',
    run: '执行',
    save: '保存',
    skip: '跳过',
    clear: '清空',
    reset: '重置',
    retry: '重试',
    stop: '停止',
    actions: '操作',
    settings: '设置',
    previous: '上一步',
    continue: '继续',
    never: '从未',
    justNow: '刚刚',
    minutesAgo: (m: number) => `${m} 分钟前`,
    hoursAgo: (h: number) => `${h} 小时前`,
    daysAgo: (d: number) => `${d} 天前`,
  },

  header: {
    searchPlaceholder: '搜索应用、命令、:端口 或直接计算…',
    clearTitle: '清空 (Esc)',
    backToSearchTitle: '返回搜索 (Esc)',
    stopStreamingTitle: '停止生成 (Esc)',
    finishOnboardingTitle: '完成引导并开始搜索 (Esc)',
    filterPlaceholder: (title: string) => `筛选${title}…`,
    followupPlaceholder: '输入追问指令（↵ 发送，留空按 ↵ 复制结果）…',
    uninstallBadge: '卸载应用',
    uninstallPlaceholder: '搜索要卸载的应用…',
    settingsTitle: '偏好设置',
    welcomeTitle: '欢迎使用 Beck',
    statsTitle: '使用统计',
    statsSubtitle: '纯本地统计 · state.db',
    slotPlaceholder: '输入参数',
  },

  root: {
    paramsTitle: (slots: string[]) => `参数：${slots.join('、')}`,
    noPortMatching: (q: string) => `未找到匹配 ${q} 的监听进程`,
    noPortsDetected: '当前未检测到监听中的 TCP/UDP 端口',
    itemsCount: (n: number) => `共 ${n} 项`,
    portsCount: (n: number) => `${n} 个监听端口`,
    charsSelected: (app: string, n: number) => `${app} · 已选中 ${n} 字符`,
    confirmBadge: '确认 ↵',
    confirmPrompt: (title: string) => `再按 ↵ 确认「${title}」· ⎋ 取消`,
    footer: {
      copyResult: '复制结果',
      inject: '粘贴到光标',
      open: '打开',
      reveal: '在访达中显示',
      tile: '分屏',
      fillArgs: '填写参数',
      insert: '插入',
      copyOnly: '仅复制',
      openUrl: '打开链接',
      copyUrl: '复制链接',
      run: '执行',
      confirmRun: '确认执行',
      send: '发送',
      replaceSelection: '替换选中内容',
      settingsHint: '按 ⌘, 或 ⎋ 返回',
      statsHint: '仅保存在本地 state.db',
      slotsHint: '⇥ 下一参数 · ⌫ 取消',
      uninstallHint: (n: number) => `共 ${n} 个应用 · 移至废纸篓可撤销`,
      moveToTrash: '移至废纸篓',
      confirmTrash: '确认移至废纸篓',
      onboardingSummary: (step: number, total: number) =>
        `第 ${step} / ${total} 步 · ← → 切换 · ⎋ 跳过`,
      startUsingBeck: '开始使用 Beck',
    },
  },

  split: {
    clipboardTitle: '剪贴板历史',
    snippetsTitle: '文本片段',
    processesTitle: '结束进程',
    processesPlaceholder: '按进程名、PID 或路径筛选…',
    processesCount: (n: number) => `共 ${n} 个进程`,
    terminate: '温和终止',
    forceKill: '强制结束',
    noEntries: '没有匹配记录',
    nothingSelected: '未选中任何条目',
    pinned: '已置顶',
    imageUnavailable: '无法加载图片预览',
    copyColor: (label: string) => `复制 ${label}`,
    metaSource: '来源',
    metaRecorded: '记录时间',
    metaSize: '大小',
    metaPid: '进程 ID',
    metaMemory: '内存占用',
    metaThreads: '线程数',
    filters: {
      all: '全部',
      pinned: '置顶',
      text: '文本',
      image: '图片',
      url: '链接',
      color: '色值',
    },
    filterTabTip: '按 Tab 切换类型筛选',
  },

  stream: {
    errorHint: '可切换备选模型重试，或检查 AI 提供商配置。',
    retryBtn: '重试 ⌘R',
    settingsBtn: '设置 ⌘,',
    waiting: '正在等待响应…',
    latest: '跳到底部',
    charsSummary: (provider: string, chars: number, secs: string) =>
      `${provider} · ${chars} 字 · ${secs}s`,
  },

  popover: {
    aliasPrompt: '绑定快捷别名（搜索时永久置顶）：',
    aliasPlaceholder: '例如 c、tr、cb',
    filterPlaceholder: '筛选操作…',
    noActions: '无匹配操作',
  },

  onboarding: {
    steps: [
      { id: 'language', label: '1. 语言' },
      { id: 'permissions', label: '2. 权限' },
      { id: 'preferences', label: '3. 偏好' },
      { id: 'guide', label: '4. 上手' },
    ],
    langTitle: '选择界面语言 / Choose Language',
    langSubtitle: '选择 Beck 的界面显示语言，之后随时可在「偏好设置（⌘,）」中切换。',
    langSystem: '跟随 macOS 系统语言',
    langZhTitle: '简体中文',
    langZhDesc: '原生 macOS 中文措辞，内置拼音首字母与双拼搜索支持',
    langEnTitle: 'English',
    langEnDesc: 'Crisp macOS-native English interface & keyboard workflows',

    permTitle: '开启 macOS 辅助功能权限',
    permSubtitle:
      '让 Beck 在 Chrome、全屏应用或网页中也能优先响应全局快捷键，并支持选区读取、光标粘贴与窗口分屏。',
    permCardTitle: '辅助功能权限',
    permBadgeReady: '已授权 · 高优先级拦截生效中',
    permBadgeAttaching: '已授权 · 正在挂载钩子…',
    permBadgeNeeded: '尚未开启',
    permDescGranted: '底层事件钩子已就绪，在 Chrome 等任意应用中都能稳定唤起 Beck。',
    permDescNeeded:
      '请在「系统设置 → 隐私与安全性 → 辅助功能」中勾选 Beck，开启后状态会自动更新。',
    permGrantBtn: '前往授权',
    permOpenSettingsBtn: '打开系统设置',
    permCards: [
      {
        title: '高优先级全局唤起',
        desc: '抢在 Chrome、网页或全屏应用之前拦截快捷键，告别按键被吞。',
      },
      {
        title: '选区读取与光标注入',
        desc: '自动获取选中文本交给 AI 处理，并将片段或结果直接粘贴回光标处。',
      },
      {
        title: '窗口快速分屏',
        keycap: 'left',
        desc: '输入 left、right、max 或「左半屏」即可瞬间对齐前台窗口。',
      },
      {
        title: '静默文本片段',
        keycap: ';date',
        desc: '在任意输入框键入 ;date 等缩写，自动展开日期、签名或常用模板。',
      },
    ],
    permTipSpotlightPrefix: '如果使用',
    permTipSpotlightSuffix: '，建议在系统键盘快捷键中关闭「聚焦搜索（Spotlight）」避免冲突。',
    permKeyboardShortcutsBtn: '打开键盘快捷键…',

    prefTitle: '配置常用偏好',
    prefSubtitlePrefix: '按你的习惯调整唤醒快捷键、界面外观与剪贴板行为，改动会实时写入',
    prefHotkeyLabel: '全局唤醒快捷键',
    prefHotkeyDesc: '点击录制任意修饰键组合，或直接选用下方常用方案',
    prefAppearanceLabel: '界面外观',
    prefAppearanceDesc: '跟随系统自动切换，或固定为深色 / 浅色主题',
    prefLayoutLabel: '窗口与字号布局',
    prefLayoutDesc: '联动调整面板尺寸与字号大小，兼顾视野与阅读舒适度',
    prefShuangpinLabel: '中文双拼方案',
    prefShuangpinDesc: '在全拼与首字母之外，额外支持按双拼检索中文应用与命令',
    prefClipEnterLabel: '剪贴板回车行为（↵）',
    prefClipEnterDesc: '决定在剪贴板历史中按回车时是静默复制，还是直接粘贴到当前应用',
    prefFooterTipPrefix: '字体、剪贴板保留天数及 Git / S3 跨设备同步随时可在',
    prefFooterTipSuffix: '偏好设置中调整。',

    guideTitle: '快速上手指南',
    guideSubtitlePrefix: '在任意界面按下',
    guideSubtitleSuffix: '即可唤起 Beck，试试这些最常用的高效操作：',
    guideCards: [
      {
        title: '应用与快捷链接',
        keycap: '⌘1–8',
        desc: '支持中英文与拼音首字母模糊搜索，输入 gh / mdn 快速跳转；长按 ⌘ 可按序号直达。',
      },
      {
        title: '内联计算与端口管理',
        keycap: ':3000',
        desc: '直接算 128*24、解析色值 #0f172a、生成 uuid / now，或输入 :端口 查看并结束进程。',
      },
      {
        title: '剪贴板与文本片段',
        keycap: 'cb',
        desc: '输入 cb 检索文本、图片与颜色历史（带实时预览）；输入 sn 浏览并插入带参模板。',
      },
      {
        title: '窗口分屏、AI 与卸载',
        keycap: 'explain',
        desc: '输入 left / max 快速分屏；选中文本后唤起 Beck 直接调用 AI；输入 uninstall 彻底清理残留。',
      },
    ],
    shortcuts: [
      { key: '↵', label: '执行' },
      { key: '⌘↵', label: '备选操作' },
      { key: '⌘K', label: '更多操作与别名' },
      { key: '⌘,', label: '偏好设置' },
      { key: '⎋', label: '返回' },
      { key: '⌘⎋', label: '隐藏面板' },
    ],
  },

  settings: {
    languageLabel: '界面语言',
    languageDesc: '选择简体中文、English，或跟随 macOS 系统语言',
    languageOptions: [
      { value: 'system', label: '跟随系统' },
      { value: 'zh', label: '简体中文' },
      { value: 'en', label: 'English' },
    ],
    appearanceLabel: '界面外观',
    appearanceDesc: '切换跟随系统、深色或浅色主题',
    themeOptions: [
      { value: 'system', label: '跟随系统' },
      { value: 'dark', label: '深色' },
      { value: 'light', label: '浅色' },
    ],
    layoutSizeLabel: '窗口与字号布局',
    layoutSizeDesc: '联动缩放面板尺寸与全局字号，无需繁琐微调',
    layoutSizeOptions: [
      { value: 'compact', label: '紧凑' },
      { value: 'default', label: '默认' },
      { value: 'large', label: '较大' },
    ],
    interfaceFontLabel: '界面字体',
    interfaceFontDesc: '用于搜索框、列表标题、菜单与设置界面',
    textFontLabel: '正文与等宽字体',
    textFontDesc: '用于剪贴板预览、AI 输出与代码块',
    resetFontTitle: (f: string) => `恢复默认字体 ${f}`,
    hotkeyLabel: '全局唤醒快捷键',
    hotkeyDesc: '点击录制新的修饰键组合（按 Esc 取消）',
    hotkeyPressKeys: '请按下组合键…',
    hotkeyIncludeMod: '需包含 ⌘ ⌥ ⌃ 或 ⇧',
    launchAtLoginLabel: '开机自动启动',
    launchAtLoginDesc: '登录 macOS 时在后台自动启动 Beck',
    launchAtLoginOptions: [
      { value: true, label: '开启' },
      { value: false, label: '关闭' },
    ],
    launchAtLoginApprovalBadge: '需系统批准',
    launchAtLoginOpenSettingsBtn: '登录项设置',
    shuangpinLabel: '中文双拼方案',
    shuangpinDesc: '与全拼及首字母搜索协同生效，便于中文应用快速检索',
    shuangpinOptions: [
      { value: 'xiaohe', label: '小鹤双拼' },
      { value: 'microsoft', label: '微软双拼' },
      { value: 'none', label: '关闭' },
    ],
    retentionLabel: '剪贴板保留时长',
    retentionDesc: '自动清理超过指定天数且未置顶的历史记录',
    clipEnterLabel: '剪贴板回车行为',
    clipEnterDesc: '选择按 ↵ 时仅复制到剪贴板，还是直接粘贴到前台应用',
    clipEnterOptions: [
      { value: 'copy', label: '仅复制' },
      { value: 'paste', label: '直接粘贴' },
    ],
    permissionsLabel: '辅助功能与使用引导',
    permissionsDesc: '用于 Chrome 高优先级全局唤起、选区读取、自动粘贴与窗口分屏',
    permissionsGrantedTap: '已授权 · 高优先级',
    permissionsGranted: '已授权',
    permissionsNotGranted: '未授权',
    permissionsBtn: '查看权限',
    grantAccessBtn: '前往授权',
    setupGuideBtn: '使用引导',
    configFileLabel: '配置文件',
    copyPathBtn: '复制路径',
    openFileBtn: '打开文件',
    updatesLabel: '软件更新',
    updatesChecking: '正在检查更新…',
    updatesDownloading: (v: string, pct: number) => `正在下载 v${v}（${pct}%）…`,
    updatesVerifying: (v: string) => `正在校验 v${v} 数字签名…`,
    updatesReady: (v: string) => `v${v} 已校验就绪，点击即可无缝重启更新`,
    updatesInstalling: (v: string) => `正在保存状态并重启至 v${v}…`,
    updatesFailed: (err?: string) => (err ? `更新失败：${err}` : '更新失败'),
    updatesAvailableApply: (v: string) => `发现新版本 v${v} · 支持已签名无缝更新`,
    updatesAvailableWeb: (v: string) => `GitHub Releases 已发布新版本 v${v}`,
    updatesCurrent: (v: string) =>
      v ? `当前版本 Beck v${v} · 已是最新` : '已启用签名自动更新',
    updatesCheckBtn: '检查更新',
    updatesCheckingBtn: '检查中…',
    updatesRestartBtn: '立即重启',
    updatesRetryBtn: '重试更新',
    updatesInstallBtn: (v: string) => `更新至 v${v}`,
    updatesViewReleaseBtn: '查看发布页',
    syncSectionTitle: '跨设备同步',
    syncDeviceLabel: (short: string) => `设备标识 · ${short}`,
    syncModeLabel: '同步方式',
    syncModes: [
      { value: 'off', label: '关闭' },
      { value: 'git', label: 'Git' },
      { value: 's3', label: 'S3 / R2 端到端加密' },
    ],
    syncDescOff: '仅本地存储，不发起网络同步',
    syncDescGit: (last: string) => `通过 Git 同步纯文本 ~/.config/beck/ · 上次同步 ${last}`,
    syncDescS3: (last: string, pending: number) =>
      `端到端加密同步剪贴板与配置 · 上次同步 ${last} · ${pending} 条待推送`,
    syncNowBtn: '立即同步',
    syncingBtn: '同步中…',
    syncGitRepoLabel: 'Git 仓库',
    syncGitReady: '已初始化',
    syncGitUninit: '未初始化',
    syncGitDesc: '自动推送 ~/.config/beck/ 的配置变更（忽略 local.toml）',
    syncS3Label: 'S3 / Cloudflare R2（端到端加密）',
    syncS3KeysReady: '凭证已配置',
    syncS3KeysMissing: '缺少凭证',
    syncS3KeyReady: '主密钥就绪',
    syncS3KeyMissing: '需设置口令',
    syncS3Desc: '上传前在本地以 AES-256-GCM 加密所有剪贴板与配置数据',
    syncS3EndpointPh: 'Endpoint（如 https://<id>.r2.cloudflarestorage.com）',
    syncS3BucketPh: '存储桶名称（Bucket）',
    syncS3RegionPh: '区域（auto / us-east-1）',
    syncS3PrefixPh: '路径前缀（beck/）',
    syncS3AkPh: 'S3 Access Key（存入系统钥匙串）',
    syncS3SkPh: 'S3 Secret Key',
    syncS3SaveKeysBtn: '保存密钥',
    syncS3PassPh: '同步主口令（Argon2id · 多台 Mac 保持一致）',
    syncS3UpdatePassBtn: '验证 / 更新',
    syncS3SetPassBtn: '设置口令',
  },

  stats: {
    loading: '正在加载本地统计…',
    wrappedTab: '年度总结',
    detailsTab: '明细统计',
    allTime: '全部时间',
    exportPng: '导出海报 PNG',
    exportingPng: '正在导出…',
    exportJson: '导出 JSON',
    wakes: '唤起次数',
    actions: '执行操作',
    activeDays: '活跃天数',
    bestStreak: '最长连续',
    streakNow: (d: number) => `连续 · 当前 ${d} 天`,
    streakTitle: (d: number) => `当前已连续使用 ${d} 天`,
    timeSaved: '预计节省',
    topApps: '最常用应用',
    topAppsEmpty: '通过 Beck 启动应用后会自动生成排行',
    byCategory: '按功能分类',
    byCategoryEmpty: '暂无操作记录',
    hourlyActivity: '24 小时活跃分布',
    hourlyHover: (hr: string, count: number) => `${hr}:00 · ${count} 次交互`,
    hourlyPeak: (hr: string, day: string) => `高峰时段 ${hr}:00 · 最活跃 ${day}`,
    weekdays: ['周一', '周二', '周三', '周四', '周五', '周六', '周日'],
    durationSec: (s: number) => `${s} 秒`,
    durationMin: (m: number) => `${m} 分钟`,
    durationHr: (h: number, m: number) => (m > 0 ? `${h} 小时 ${m} 分` : `${h} 小时`),
    categories: {
      app: '应用',
      clipboard: '剪贴板',
      snippet: '文本片段',
      quicklink: '快捷链接',
      prompt: 'AI 指令',
      script: '脚本',
      window: '窗口分屏',
      system: '系统指令',
      port: '端口进程',
      builtin: '内置命令',
      launcher: '唤起面板',
    },
  },

  uninstall: {
    noApps: '没有匹配的应用',
    scanning: '正在扫描 ~/Library 残留文件…',
    selectApp: '选择一个应用以检查残留文件',
    runningWillQuit: '运行中 · 将先退出',
    protected: '系统保护',
    itemsCount: (n: number) => `${n} 项`,
    protectedFallback: '受 macOS 系统完整性保护（SIP），无法卸载该应用。',
    selectAll: '全选',
    deselectAll: '取消全选',
    confirmHint: '再次按 ⌘↵ 或点击确认 · ⎋ 取消',
    selectedMovesToTrash: (count: number, total: number) =>
      `已选 ${count}/${total} 项 · 将移至废纸篓`,
    movingToTrash: '正在移至废纸篓…',
    confirmTrashBtn: (count: number, size: string) => `确认移至废纸篓（${count} 项 · ${size}）`,
    moveToTrashBtn: (size: string) => `移至废纸篓（${size}）`,
  },

  updatePill: {
    downloading: (v: string, pct: number) => `正在下载 v${v}（${pct}%）`,
    verifying: (v: string) => `正在校验 v${v} 签名…`,
    ready: (v: string) => `v${v} 已就绪，点击保存状态并平滑重启`,
    installing: (v: string) => `正在保存状态并重启至 v${v}…`,
    error: (err?: string) => (err ? `更新失败：${err}，点击重试` : '更新失败，点击重试'),
    availableApply: (v: string) => `更新至 v${v} · 点击下载并自动重启`,
    availableWeb: (v: string) => `有新版本 v${v} · 点击打开 GitHub 发布页`,
  },

  feedback: {
    languageUpdated: (label: string) => `界面语言：${label}`,
    appearanceUpdated: (label: string) => `界面外观：${label}`,
    layoutSizeUpdated: (label: string) => `布局尺寸：${label}`,
    uiFontUpdated: (f: string) => `界面字体：${f}`,
    textFontUpdated: (f: string) => `正文字体：${f}`,
    hotkeyUpdated: (hk: string) => `唤醒快捷键已更新：${hk}`,
    launchAtLoginEnabled: '开机自动启动：已开启',
    launchAtLoginDisabled: '开机自动启动：已关闭',
    launchAtLoginRequiresApproval: '请在「系统设置 → 登录项」中允许 Beck',
    shuangpinUpdated: (label: string) => `双拼方案：${label}`,
    retentionUpdated: (d: number) => `剪贴板保留：${d} 天`,
    clipEnterUpdated: (label: string) => `剪贴板回车：${label}`,
    syncSaved: '同步配置已保存',
    copiedConfigPath: '已复制配置文件路径',
    accessibilityAlreadyGranted: '辅助功能权限已开启',
    accessibilityEnableHint: '请在「系统设置 → 辅助功能」中勾选 Beck',
    onboardingReady: '配置完成，随时按下快捷键唤起 Beck',
    streamCancelled: '已停止生成',
    actionCancelled: '已取消操作',
    emptyingTrash: '正在清空废纸篓…',
    ejectingDisks: '正在推出磁盘…',
    trashCancelled: '已取消移至废纸篓',
    updatedTo: (v: string) => `已更新至 v${v}`,
    exportedStats: (file: string) => `已导出统计 JSON 并复制路径：${file}`,
  },

  builtins: {
    'builtin:clipboard': {
      title: '剪贴板历史',
      subtitle: '检索文本、图片、链接、文件与色值',
    },
    'builtin:snippets': {
      title: '文本片段',
      subtitle: '浏览并插入常用模板与带参短语',
    },
    'builtin:settings': {
      title: '偏好设置',
      subtitle: '语言、外观、全局快捷键、双拼与同步配置',
    },
    'builtin:onboarding': {
      title: '使用引导与上手指南',
      subtitle: '语言选择、辅助功能权限、偏好设置与高频用法',
    },
    'builtin:stats': {
      title: '使用统计与年度总结',
      subtitle: '本地使用频率、连续天数、最常用应用与 JSON 导出',
    },
    'builtin:uninstall': {
      title: '卸载应用',
      subtitle: '扫描应用本体与 ~/Library 残留并安全移至废纸篓',
    },
    'builtin:kill-process': {
      title: '结束进程',
      subtitle: '搜索运行中的进程并发送 SIGTERM / SIGKILL 终止',
    },
    'builtin:open-config': {
      title: '在编辑器中打开 config.toml',
      subtitle: '编辑纯文本配置文件 ~/.config/beck/config.toml',
    },
    'builtin:quit': {
      title: '退出 Beck',
      subtitle: '结束后台常驻进程',
    },
    'builtin:sync': {
      title: '立即同步',
      subtitle: '通过 Git 或 S3/R2 端到端加密跨设备同步',
    },
    'builtin:reload': {
      title: '重新加载配置',
      subtitle: '重新读取 config.toml、片段、AI 指令与脚本',
    },
    'win:left': {
      title: '左半屏',
      subtitle: '将前台窗口贴靠至屏幕左半部分',
    },
    'win:right': {
      title: '右半屏',
      subtitle: '将前台窗口贴靠至屏幕右半部分',
    },
    'win:top': {
      title: '上半屏',
      subtitle: '将前台窗口贴靠至屏幕上半部分',
    },
    'win:bottom': {
      title: '下半屏',
      subtitle: '将前台窗口贴靠至屏幕下半部分',
    },
    'win:center75': {
      title: '居中（75%）',
      subtitle: '将前台窗口居中并缩放至屏幕 75%',
    },
    'win:max': {
      title: '最大化',
      subtitle: '将前台窗口铺满当前屏幕可用区域',
    },
    'win:next-display': {
      title: '移至下一显示器',
      subtitle: '将前台窗口移动到下一个屏幕',
    },
    'win:prev-display': {
      title: '移至上一显示器',
      subtitle: '将前台窗口移动到上一个屏幕',
    },
    'sys:empty-trash': {
      title: '清空废纸篓',
      subtitle: '永久删除废纸篓中的全部项目',
    },
    'sys:open-trash': {
      title: '打开废纸篓',
      subtitle: '在访达中打开废纸篓文件夹',
    },
    'sys:toggle-hidden-files': {
      title: '显示 / 隐藏文件',
      subtitle: '切换访达中以点开头的隐藏文件显示状态',
    },
    'sys:eject-all-disks': {
      title: '推出全部磁盘',
      subtitle: '安全推出所有已挂载的外置磁盘与映像',
    },
    'sys:relaunch-finder': {
      title: '重启访达',
      subtitle: '重新启动 macOS 访达（Finder）',
    },
    'sys:lock-screen': {
      title: '锁定屏幕',
      subtitle: '立即锁定当前 macOS 会话',
    },
    'sys:sleep': {
      title: '睡眠',
      subtitle: '让这台 Mac 立即进入睡眠状态',
    },
    'sys:sleep-displays': {
      title: '关闭显示器',
      subtitle: '立即熄屏并保持系统后台运行',
    },
    'sys:screen-saver': {
      title: '启动屏幕保护程序',
      subtitle: '立即激活 macOS 屏幕保护',
    },
    'sys:restart': {
      title: '重新启动',
      subtitle: '重新启动这台 Mac',
    },
    'sys:shut-down': {
      title: '关机',
      subtitle: '关闭这台 Mac 电源',
    },
    'sys:log-out': {
      title: '退出登录',
      subtitle: '注销当前 macOS 用户会话',
    },
    'sys:toggle-appearance': {
      title: '切换系统深浅色',
      subtitle: '在 macOS 深色与浅色外观之间切换',
    },
    'sys:toggle-mute': {
      title: '静音 / 取消静音',
      subtitle: '切换系统音频输出静音状态',
    },
    'sys:toggle-desktop-icons': {
      title: '切换桌面图标显隐',
      subtitle: '隐藏或恢复显示桌面上的文件与图标',
    },
    'sys:toggle-dock-autohide': {
      title: '切换程序坞自动隐藏',
      subtitle: '开启或关闭 macOS 程序坞（Dock）自动隐藏',
    },
  },

  badges: {
    App: '应用',
    Window: '窗口',
    System: '系统',
    Port: '端口',
    Clipboard: '剪贴板',
    Snippet: '片段',
    Link: '链接',
    AI: 'AI',
    Script: '脚本',
    Command: '命令',
    Web: '网页',
  },
};

export const t = createMemo(() => (locale() === 'zh' ? ZH : EN));

export function localizeProjectedItem(item: ProjectedItem): ProjectedItem {
  const dict = t();
  const mapped = dict.builtins[item.id];
  const badge = dict.badges[item.badge] ?? item.badge;
  if (!mapped && badge === item.badge) return item;
  return {
    ...item,
    title: mapped?.title ?? item.title,
    subtitle: mapped?.subtitle ?? item.subtitle,
    badge,
  };
}

export function localizeBadge(badge: string): string {
  return t().badges[badge] ?? badge;
}
