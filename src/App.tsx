import {
  Show,
  batch,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
  untrack,
} from 'solid-js';
import {
  api,
  onAccountStatus,
  onAccountSyncApplied,
  onCatalogUpdated,
  onClipboardUpdated,
  onFeedback,
  onHidden,
  onStream,
  onWake,
} from './lib/tauri';
import {
  createCoalescedScheduler,
  createDebouncer,
  isImeComposing,
} from './lib/ui';
import { locale, localizeProjectedItem, setLanguagePref, t } from './lib/i18n';
import type {
  AccountStatus,
  CalcResult,
  ExecuteResponse,
  FallbackRow,
  ProjectedItem,
  SecondaryAction,
  SettingsPatch,
  SettingsSnapshot,
  SplitListItem,
  SplitPreviewResponse,
  SyncConfigPatch,
  SyncStatusSnapshot,
  SystemPermissionsStatus,
  UninstallAppRow,
  UninstallPlan,
  UsageStatsReport,
  ViewMode,
} from './types/ipc';
import { HeaderBar } from './components/HeaderBar';
import { RootList } from './components/RootList';
import {
  CLIPBOARD_FILTER_KINDS,
  SplitInspector,
  type ClipboardFilterKind,
} from './components/SplitInspector';
import { StreamCanvas } from './components/StreamCanvas';
import { ActionPopover } from './components/ActionPopover';
import { FooterBar } from './components/FooterBar';
import { SettingsView } from './components/SettingsView';
import { ONBOARDING_STEP_COUNT, OnboardingView } from './components/OnboardingView';
import { StatsView, type StatsTab } from './components/StatsView';
import { UninstallView } from './components/UninstallView';
import { renderWrappedPosterPng } from './lib/wrapped';
import { useAutoUpdate } from './state/useAutoUpdate';

const LAYOUT_METRICS = {
  compact: { header: 52, footer: 30, row: 40, calc: 72, maxStage: 358, minPanel: 300 },
  default: { header: 56, footer: 34, row: 44, calc: 80, maxStage: 414, minPanel: 340 },
  large: { header: 62, footer: 38, row: 50, calc: 88, maxStage: 476, minPanel: 384 },
} as const;
const CMD_HOLD_DELAY_MS = 150;

function normalizeLayoutSize(size: string | undefined | null): 'compact' | 'default' | 'large' {
  if (size === 'compact' || size === 'large') return size;
  return 'default';
}

export default function App() {
  const [mode, setMode] = createSignal<ViewMode>('root');
  const [cmdHeld, setCmdHeld] = createSignal(false);

  // Context metadata
  const [frontmostApp, setFrontmostApp] = createSignal<string | null>(null);
  const [selectionChars, setSelectionChars] = createSignal(0);

  // Root mode state
  const [rootQuery, setRootQuery] = createSignal('');
  const [savedRootQuery, setSavedRootQuery] = createSignal('');
  const [calc, setCalc] = createSignal<CalcResult | null>(null);
  const [rootItems, setRootItems] = createSignal<ProjectedItem[]>([]);
  const [fallbackRows, setFallbackRows] = createSignal<FallbackRow[]>([]);
  const [isPortMode, setIsPortMode] = createSignal(false);
  const [rootIdx, setRootIdx] = createSignal(0);
  const [armedConfirmId, setArmedConfirmId] = createSignal<string | null>(null);

  // Split inspector state (Mode 2)
  const [splitSource, setSplitSource] = createSignal('clipboard');
  const [splitTitle, setSplitTitle] = createSignal('Clipboard History');
  const [splitQuery, setSplitQuery] = createSignal('');
  const [clipFilter, setClipFilter] = createSignal<ClipboardFilterKind>('all');
  const [splitItems, setSplitItems] = createSignal<SplitListItem[]>([]);
  const [splitIdx, setSplitIdx] = createSignal(0);
  const [splitPreview, setSplitPreview] = createSignal<SplitPreviewResponse | null>(null);

  // Stream canvas state (Mode 3)
  const [canvasRunId, setCanvasRunId] = createSignal('');
  const [canvasPromptId, setCanvasPromptId] = createSignal('');
  const [canvasBadge, setCanvasBadge] = createSignal('');
  const [canvasProvider, setCanvasProvider] = createSignal('');
  const [canvasContent, setCanvasContent] = createSignal('');
  const [canvasStreaming, setCanvasStreaming] = createSignal(false);
  const [canvasFirstToken, setCanvasFirstToken] = createSignal(false);
  const [canvasError, setCanvasError] = createSignal<string | null>(null);
  const [canvasFollowup, setCanvasFollowup] = createSignal('');
  const [canvasOutputMode, setCanvasOutputMode] = createSignal<
    'canvas' | 'replace_selection' | 'copy_and_close'
  >('canvas');
  const [canvasElapsedMs, setCanvasElapsedMs] = createSignal(0);
  const [canvasUsingFallback, setCanvasUsingFallback] = createSignal(false);

  // Inline slots state (Mode 4)
  const [slotItemId, setSlotItemId] = createSignal('');
  const [slotTitle, setSlotTitle] = createSignal('');
  const [slotNames, setSlotNames] = createSignal<string[]>([]);
  const [slotValues, setSlotValues] = createSignal<Record<string, string>>({});
  const [focusedSlotIdx, setFocusedSlotIdx] = createSignal(0);
  const [slotFocusTick, setSlotFocusTick] = createSignal(0);

  // Inline settings state
  const [settings, setSettings] = createSignal<SettingsSnapshot>({
    language: 'system',
    theme: 'system',
    layout_size: 'default',
    interface_font: 'SF Pro Text',
    text_font: 'JetBrains Mono',
    hotkey: 'Option+Space',
    shuangpin_scheme: 'xiaohe',
    retention_days: 30,
    clipboard_enter_action: 'copy',
    launch_at_login: false,
    launch_at_login_status: 'disabled',
    config_path: '~/.config/beck/config.toml',
  });
  const [syncStatus, setSyncStatus] = createSignal<SyncStatusSnapshot | null>(null);
  const [accountStatus, setAccountStatus] = createSignal<AccountStatus | null>(null);
  const [permissions, setPermissions] = createSignal<SystemPermissionsStatus>({
    accessibility_trusted: false,
    event_tap_active: false,
  });
  const [onboardingStep, setOnboardingStep] = createSignal(0);
  const [onboardingCompleted, setOnboardingCompleted] = createSignal(true);
  const [recordingHotkey, setRecordingHotkey] = createSignal(false);

  // Local Stats & Wrapped view state
  const [statsYear, setStatsYear] = createSignal<number | null>(new Date().getFullYear());
  const [statsTab, setStatsTab] = createSignal<StatsTab>('wrapped');
  const [exportingWrappedPng, setExportingWrappedPng] = createSignal(false);
  const [statsReport, setStatsReport] = createSignal<UsageStatsReport | null>(null);

  // Uninstall Applications view state
  const [uninstQuery, setUninstQuery] = createSignal('');
  const [uninstApps, setUninstApps] = createSignal<UninstallAppRow[]>([]);
  const [uninstIdx, setUninstIdx] = createSignal(0);
  const [uninstPlan, setUninstPlan] = createSignal<UninstallPlan | null>(null);
  const [uninstLoading, setUninstLoading] = createSignal(false);
  const [uninstChecked, setUninstChecked] = createSignal<Record<string, boolean>>({});
  const [uninstConfirmArmed, setUninstConfirmArmed] = createSignal(false);
  const [uninstExecuting, setUninstExecuting] = createSignal(false);

  // ⌘K Secondary action popover
  const [popoverOpen, setPopoverOpen] = createSignal(false);
  const [popoverActions, setPopoverActions] = createSignal<SecondaryAction[]>([]);

  // Silent 2s footer feedback (Zero Toast Noise)
  let feedbackSeq = 0;
  const [feedback, setFeedback] = createSignal<{
    message: string;
    isError: boolean;
    seq: number;
  } | null>(null);
  let feedbackTimer: number | undefined;
  let elapsedInterval: number | undefined;
  let cmdHoldTimer: number | undefined;
  let streamStartTs = 0;
  let lastResizedKey = '';

  let headerInputEl: HTMLInputElement | undefined;
  let previewScrollEl: HTMLDivElement | undefined;
  let canvasScrollEl: HTMLDivElement | undefined;

  const clearCmdHold = () => {
    window.clearTimeout(cmdHoldTimer);
    cmdHoldTimer = undefined;
    setCmdHeld(false);
  };

  const showFeedback = (message: string, isError = false) => {
    setFeedback({ message, isError, seq: ++feedbackSeq });
    window.clearTimeout(feedbackTimer);
    feedbackTimer = window.setTimeout(() => setFeedback(null), 2200);
  };

  const updater = useAutoUpdate({
    getBlockingReason: () => {
      if (canvasStreaming()) return 'AI response is still streaming';
      if (uninstExecuting()) return 'Application uninstall in progress';
      return null;
    },
    captureAppState: () => ({
      panel_visible: true,
      mode: mode(),
      root_query: rootQuery(),
      saved_root_query: savedRootQuery(),
      split_source: splitSource(),
      split_title: splitTitle(),
      split_query: splitQuery(),
    }),
    onFeedback: showFeedback,
  });

  let lastPanelDark: boolean | null = null;
  let lastAppliedFontsKey = '';

  const applyTheme = (pref: string) => {
    const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
    const dark = pref === 'dark' || (pref !== 'light' && prefersDark);
    const nextTheme = dark ? 'dark' : 'light';
    if (document.documentElement.dataset.theme !== nextTheme) {
      document.documentElement.dataset.theme = nextTheme;
    }
    if (lastPanelDark !== dark) {
      lastPanelDark = dark;
      void api.setPanelTheme(dark);
    }
  };

  const applyLayoutSize = (size: string | undefined | null) => {
    const norm = normalizeLayoutSize(size);
    if (document.documentElement.dataset.layout !== norm) {
      document.documentElement.dataset.layout = norm;
    }
  };

  const applyFonts = (interfaceFont: string, textFont: string) => {
    const fontsKey = `${interfaceFont}\0${textFont}`;
    if (fontsKey === lastAppliedFontsKey) return;
    lastAppliedFontsKey = fontsKey;
    const quote = (f: string) =>
      f.startsWith('-') || f.includes(',') ? f : `"${f.replace(/"/g, '')}"`;
    const uiRaw = (interfaceFont || 'SF Pro Text').trim();
    const uiLower = uiRaw.toLowerCase();
    // macOS WKWebView only exposes Apple SF Pro via `-apple-system` / `system-ui` (not quoted "SF Pro Text")
    const uiStack =
      uiLower === 'sf pro text' ||
      uiLower === 'sf pro' ||
      uiLower === '-apple-system' ||
      uiLower === 'system-ui'
        ? '-apple-system, BlinkMacSystemFont, "PingFang SC", "Helvetica Neue", sans-serif'
        : `${quote(uiRaw)}, -apple-system, BlinkMacSystemFont, "PingFang SC", sans-serif`;

    const textRaw = (textFont || 'JetBrains Mono').trim();
    const textLower = textRaw.toLowerCase();
    const jbStack =
      '"JetBrains Mono", "JetBrainsMono Nerd Font Mono", "JetBrainsMono Nerd Font", "JetBrainsMonoNL Nerd Font"';
    const textStack =
      textLower === 'jetbrains mono' || textLower === 'jetbrainsmono'
        ? `${jbStack}, ui-monospace, Menlo, "PingFang SC", monospace`
        : textLower === 'sf mono' || textLower === 'ui-monospace'
          ? `ui-monospace, "SF Mono", Menlo, "PingFang SC", monospace`
          : `${quote(textRaw)}, ${jbStack}, ui-monospace, Menlo, "PingFang SC", monospace`;
    const monoStack =
      textLower === 'jetbrains mono' || textLower === 'jetbrainsmono'
        ? `${jbStack}, ui-monospace, Menlo, monospace`
        : textLower === 'sf mono' || textLower === 'ui-monospace'
          ? `ui-monospace, "SF Mono", Menlo, monospace`
          : `${quote(textRaw)}, ${jbStack}, ui-monospace, Menlo, monospace`;

    document.documentElement.style.setProperty('--font-ui', uiStack);
    document.documentElement.style.setProperty('--font-text', textStack);
    document.documentElement.style.setProperty('--font-mono', monoStack);
  };

  // Compute exact dynamic panel height anchored from top preset ratio
  const desiredHeight = createMemo(() => {
    const metrics = LAYOUT_METRICS[normalizeLayoutSize(settings().layout_size)];
    if (
      mode() === 'split' ||
      mode() === 'canvas' ||
      mode() === 'settings' ||
      mode() === 'onboarding' ||
      mode() === 'stats' ||
      mode() === 'uninstall'
    ) {
      return metrics.header + metrics.maxStage + metrics.footer;
    }
    const rows =
      rootItems().length > 0
        ? Math.min(rootItems().length, 8)
        : fallbackRows().length;
    const calcH = calc() ? metrics.calc : 0;
    const stageH = Math.min(metrics.maxStage, 12 + calcH + rows * metrics.row);
    const minH = popoverOpen() ? Math.max(metrics.minPanel, 320) : metrics.minPanel;
    return Math.max(minH, metrics.header + stageH + metrics.footer);
  });

  createEffect(() => {
    if (mode() === 'stats' && statsTab() === 'wrapped') {
      const key = 'wrapped:980x636';
      if (key === lastResizedKey) return;
      lastResizedKey = key;
      void api.setPanelCustomSize(980, 636);
      return;
    }
    const layout = normalizeLayoutSize(settings().layout_size);
    const h = desiredHeight();
    const key = `${layout}:${h}`;
    if (key === lastResizedKey) return;
    lastResizedKey = key;
    void api.panelResize(h);
  });

  // Query root catalog on every keystroke (<2ms backend)
  let rootQuerySeq = 0;
  const runRootQuery = async (q: string, preserveSelection = false) => {
    const seq = ++rootQuerySeq;
    const prevIdx = rootIdx();
    try {
      const res = await api.queryRoot(q);
      if (seq !== rootQuerySeq) return;
      setCalc(res.calc);
      setRootItems(res.items);
      setFallbackRows(res.fallback_rows);
      setIsPortMode(res.is_port_mode);
      if (preserveSelection) {
        const calcOffset = res.calc ? 1 : 0;
        const nextCount =
          res.items.length > 0 || calcOffset > 0
            ? calcOffset + res.items.length
            : res.fallback_rows.length;
        setRootIdx(nextCount > 0 ? Math.min(prevIdx, nextCount - 1) : 0);
      } else {
        setRootIdx(0);
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  // Query split items (clipboard / snippets / script)
  let splitQuerySeq = 0;
  let splitPreviewSeq = 0;
  const splitQueryDebouncer = createDebouncer(90);
  const splitPreviewDebouncer = createDebouncer(70);
  const uninstPlanDebouncer = createDebouncer(150);
  const scriptRefreshScheduler = createCoalescedScheduler(50);

  const runSplitQuery = async (
    source: string,
    q: string,
    preserveSelection = false,
    kindFilterOverride?: ClipboardFilterKind,
  ) => {
    const seq = ++splitQuerySeq;
    const prevIdx = splitIdx();
    const prevId = splitItems()[prevIdx]?.id;
    const kindFilter =
      source === 'clipboard' ? (kindFilterOverride ?? clipFilter()) : null;
    try {
      const items = await api.querySplitItems(source, q, kindFilter);
      if (seq !== splitQuerySeq) return;
      setSplitItems(items);
      // Follow the selected item when it moves (pinning sorts it to the top);
      // fall back to the same row only when it is gone, e.g. a killed process.
      const movedTo = prevId === undefined ? -1 : items.findIndex((item) => item.id === prevId);
      const nextIdx =
        preserveSelection && items.length > 0
          ? movedTo >= 0
            ? movedTo
            : Math.min(prevIdx, items.length - 1)
          : 0;
      setSplitIdx(nextIdx);
      if (!items[nextIdx]) {
        splitPreviewDebouncer.cancel();
        ++splitPreviewSeq;
        setSplitPreview(null);
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const applyClipFilter = (kind: ClipboardFilterKind) => {
    setClipFilter(kind);
    splitQueryDebouncer.flush(() => {
      void runSplitQuery('clipboard', splitQuery(), false, kind);
    });
    queueMicrotask(() => headerInputEl?.focus());
  };

  // Fetch preview whenever split selection index or item list changes (debounced during rapid navigation)
  createEffect(() => {
    if (mode() !== 'split') {
      splitPreviewDebouncer.cancel();
      return;
    }
    const items = splitItems();
    const idx = splitIdx();
    const item = items[idx];
    if (!item) {
      splitPreviewDebouncer.cancel();
      ++splitPreviewSeq;
      setSplitPreview(null);
      return;
    }
    const src = splitSource();
    const targetId = item.id;
    const fetchNow = () => {
      const reqSeq = ++splitPreviewSeq;
      void api
        .getSplitPreview(src, targetId)
        .then((prev) => {
          if (reqSeq !== splitPreviewSeq) return;
          if (mode() === 'split' && splitItems()[splitIdx()]?.id === targetId) {
            setSplitPreview(prev);
          }
        })
        .catch(() => {
          // ignore transient preview errors during fast navigation
        });
    };

    // Load immediately when opening into an empty preview; debounce while scrolling between items
    if (untrack(splitPreview) === null) {
      splitPreviewDebouncer.flush(fetchNow);
    } else {
      splitPreviewDebouncer.schedule(fetchNow);
    }
  });

  const hidePanelNow = () => {
    clearCmdHold();
    setArmedConfirmId(null);
    void api.panelHide();
  };

  const handleExecuteResponse = (res: ExecuteResponse) => {
    switch (res.kind) {
      case 'done':
        if (res.feedback) showFeedback(res.feedback);
        if (isPortMode() && !res.hide_panel) {
          void runRootQuery(rootQuery(), true);
        }
        break;
      case 'enter_split_inspector':
        splitQueryDebouncer.cancel();
        splitPreviewDebouncer.cancel();
        scriptRefreshScheduler.cancel();
        setSplitPreview(null);
        setSavedRootQuery(rootQuery());
        setSplitSource(res.source);
        setSplitTitle(res.title);
        setSplitQuery('');
        setClipFilter('all');
        setMode('split');
        void runSplitQuery(res.source, '', false, 'all');
        queueMicrotask(() => headerInputEl?.focus());
        break;
      case 'enter_inline_slots':
        setSavedRootQuery(rootQuery());
        setSlotItemId(res.item_id);
        setSlotTitle(res.title);
        setSlotNames(res.slots);
        setSlotValues({});
        setFocusedSlotIdx(0);
        setSlotFocusTick((t) => t + 1);
        setMode('slots');
        break;
      case 'enter_settings':
        void openSettingsView();
        break;
      case 'enter_onboarding':
        void openOnboardingView(0);
        break;
      case 'enter_stats':
        void openStatsView(new Date().getFullYear());
        break;
      case 'enter_uninstall':
        void openUninstallView(res.app_id);
        break;
      case 'enter_stream_canvas':
        setSavedRootQuery(rootQuery());
        setCanvasRunId(res.run_id);
        setCanvasPromptId(res.prompt_id);
        setCanvasBadge(res.context_badge);
        setCanvasProvider(res.provider_label);
        setCanvasContent('');
        setCanvasError(null);
        setCanvasFollowup('');
        setCanvasStreaming(true);
        setCanvasFirstToken(false);
        setCanvasOutputMode(res.output_mode);
        setCanvasElapsedMs(0);
        streamStartTs = performance.now();
        window.clearInterval(elapsedInterval);
        elapsedInterval = window.setInterval(() => {
          setCanvasElapsedMs(performance.now() - streamStartTs);
        }, 100);
        setMode('canvas');
        break;
    }
  };

  const totalRootCount = createMemo(() => {
    const calcOffset = calc() ? 1 : 0;
    if (rootItems().length > 0 || calcOffset > 0) {
      return calcOffset + rootItems().length;
    }
    return fallbackRows().length;
  });

  const selectedRootItem = createMemo(() => {
    const curCalc = calc();
    const idx = rootIdx();
    if (curCalc && idx === 0) return null;
    return rootItems()[curCalc ? idx - 1 : idx] ?? null;
  });

  // Automatically disarm two-step root confirmation if focus moves or mode changes
  createEffect(() => {
    const armed = armedConfirmId();
    if (!armed) return;
    if (mode() !== 'root' || selectedRootItem()?.id !== armed) {
      setArmedConfirmId(null);
    }
  });

  const currentSelectedAlias = createMemo(() => {
    if (mode() === 'root') {
      return selectedRootItem()?.pinned_alias ?? null;
    }
    if (mode() === 'split' && splitSource() === 'snippets') {
      return splitItems()[splitIdx()]?.time_label || null;
    }
    return null;
  });

  const canShowActions = createMemo(() => {
    if (mode() === 'root') {
      return selectedRootItem() !== null;
    }
    if (mode() === 'split') {
      return splitItems().length > 0;
    }
    return false;
  });

  const executeRootAt = async (idx: number, secondary: boolean) => {
    const curCalc = calc();
    if (curCalc && idx === 0) {
      try {
        await api.executeCalcAction(curCalc.result_primary, secondary);
      } catch (err) {
        showFeedback(String(err), true);
      }
      return;
    }

    const items = rootItems();
    if (items.length > 0) {
      const item = items[curCalc ? idx - 1 : idx];
      if (!item) return;
      if (item.requires_confirmation) {
        if (armedConfirmId() !== item.id) {
          setRootIdx(idx);
          setArmedConfirmId(item.id);
          window.clearTimeout(feedbackTimer);
          setFeedback(null);
          return;
        }
        setArmedConfirmId(null);
      } else {
        setArmedConfirmId(null);
      }
      if (item.id === 'sys:empty-trash') {
        showFeedback(t().feedback.emptyingTrash);
      } else if (item.id === 'sys:eject-all-disks') {
        showFeedback(t().feedback.ejectingDisks);
      }
      try {
        const res = await api.executeRootItem(item.id, secondary, undefined, rootQuery());
        handleExecuteResponse(res);
      } catch (err) {
        showFeedback(String(err), true);
      }
      return;
    }

    const fb = fallbackRows()[idx];
    if (fb) {
      try {
        const res = await api.executeFallback(fb.kind, rootQuery());
        handleExecuteResponse(res);
      } catch (err) {
        showFeedback(String(err), true);
      }
    }
  };

  const executeSplitAt = async (idx: number, secondary: boolean) => {
    const item = splitItems()[idx];
    if (!item) return;
    const source = splitSource();
    // For clipboard, ↵ follows user preference and ⌘↵ always executes the complementary action
    const copyOnly =
      source === 'clipboard'
        ? settings().clipboard_enter_action !== 'paste'
          ? !secondary
          : secondary
        : secondary;
    try {
      const msg = await api.executeSplitItem(source, item.id, copyOnly);
      if (source === 'processes') {
        showFeedback(msg);
        await runSplitQuery(source, splitQuery(), true);
        window.setTimeout(() => {
          if (mode() === 'split' && splitSource() === 'processes') {
            void runSplitQuery('processes', splitQuery(), true);
          }
        }, 250);
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const runDirectSecondaryAction = async (
    source: string,
    itemId: string,
    actionId: string,
    extra?: string,
  ) => {
    if (!itemId) return;
    if (actionId === 'uninstall_app') {
      void openUninstallView(itemId);
      return;
    }
    try {
      const msg = await api.executeSecondaryAction(source, itemId, actionId, extra);
      showFeedback(msg);
      if (mode() === 'split') {
        void runSplitQuery(splitSource(), splitQuery(), true);
        if (
          splitSource() === 'processes' &&
          (actionId === 'kill_term' || actionId === 'kill_force')
        ) {
          window.setTimeout(() => {
            if (mode() === 'split' && splitSource() === 'processes') {
              void runSplitQuery('processes', splitQuery(), true);
            }
          }, 250);
        }
      } else {
        void runRootQuery(rootQuery(), true);
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
    queueMicrotask(() => headerInputEl?.focus());
  };

  const openActionPopover = async () => {
    if (!canShowActions()) return;
    setArmedConfirmId(null);
    const source = mode() === 'split' ? splitSource() : 'root';
    const itemId =
      mode() === 'split'
        ? splitItems()[splitIdx()]?.id ?? ''
        : selectedRootItem()?.id ?? '';
    if (!itemId) return;
    const actions = await api.getSecondaryActions(source, itemId);
    if (actions.length === 0) return;
    setPopoverActions(actions);
    setPopoverOpen(true);
  };

  const handleSecondaryAction = async (act: SecondaryAction, extra?: string) => {
    setPopoverOpen(false);
    const source = mode() === 'split' ? splitSource() : 'root';
    const itemId =
      mode() === 'split'
        ? splitItems()[splitIdx()]?.id ?? ''
        : selectedRootItem()?.id ?? '';
    await runDirectSecondaryAction(source, itemId, act.id, extra);
  };

  let uninstPlanSeq = 0;
  let uninstSearchSeq = 0;
  const loadUninstallPlan = async (appId: string, force = false) => {
    if (!force && !uninstLoading() && uninstPlan()?.app_id === appId) {
      return;
    }
    const seq = ++uninstPlanSeq;
    setUninstLoading(true);
    setUninstConfirmArmed(false);
    try {
      const plan = await api.inspectUninstallPlan(appId);
      if (seq !== uninstPlanSeq) return;
      setUninstPlan(plan);
      const checked: Record<string, boolean> = {};
      if (plan) {
        for (const it of plan.items) {
          checked[it.path] = it.selected;
        }
      }
      setUninstChecked(checked);
    } catch (err) {
      if (seq === uninstPlanSeq) showFeedback(String(err), true);
    } finally {
      if (seq === uninstPlanSeq) setUninstLoading(false);
    }
  };

  const scheduleUninstallPlan = (appId: string, immediate = false, force = false) => {
    setUninstConfirmArmed(false);
    if (!force && !uninstLoading() && uninstPlan()?.app_id === appId) {
      uninstPlanDebouncer.cancel();
      return;
    }
    const run = () => {
      void loadUninstallPlan(appId, force);
    };
    if (immediate) {
      uninstPlanDebouncer.flush(run);
    } else {
      uninstPlanDebouncer.schedule(run);
    }
  };

  const runUninstallSearch = async (
    q: string,
    focusAppId?: string | null,
    immediatePlan = false,
    forcePlan = false,
  ) => {
    const seq = ++uninstSearchSeq;
    try {
      const rows = await api.listUninstallableApps(q);
      if (seq !== uninstSearchSeq) return;
      setUninstApps(rows);
      let idx = 0;
      if (focusAppId) {
        const clean = focusAppId.replace(/^app:/, '');
        const found = rows.findIndex((r) => r.id === clean);
        if (found >= 0) idx = found;
      }
      setUninstIdx(idx);
      if (rows[idx]) {
        scheduleUninstallPlan(rows[idx].id, immediatePlan, forcePlan);
      } else {
        uninstPlanDebouncer.cancel();
        ++uninstPlanSeq;
        setUninstLoading(false);
        setUninstPlan(null);
      }
    } catch (err) {
      if (seq === uninstSearchSeq) showFeedback(String(err), true);
    }
  };

  const openUninstallView = async (focusAppId: string | null) => {
    uninstPlanDebouncer.cancel();
    setUninstPlan(null);
    setSavedRootQuery(rootQuery());
    setPopoverOpen(false);
    setUninstQuery('');
    setUninstConfirmArmed(false);
    setMode('uninstall');
    await runUninstallSearch('', focusAppId, true, true);
    queueMicrotask(() => headerInputEl?.focus());
  };

  const handleUninstallToggleAll = (checked: boolean) => {
    const plan = uninstPlan();
    if (!plan || plan.is_protected) return;
    setUninstConfirmArmed(false);
    const next: Record<string, boolean> = {};
    for (const item of plan.items) {
      next[item.path] = checked;
    }
    setUninstChecked(next);
  };

  const handleUninstallConfirm = async () => {
    const plan = uninstPlan();
    if (!plan || plan.is_protected || uninstExecuting()) return;
    const paths = plan.items.filter((i) => uninstChecked()[i.path]).map((i) => i.path);
    if (paths.length === 0) return;

    if (!uninstConfirmArmed()) {
      setUninstConfirmArmed(true);
      return;
    }

    setUninstExecuting(true);
    try {
      const res = await api.executeUninstallApp(plan.app_id, paths);
      setUninstConfirmArmed(false);
      if (res.errors.length > 0) {
        showFeedback(
          `Trashed ${res.trashed_count} (${res.freed_size_label}); ${res.errors.length} failed`,
          true,
        );
      } else {
        showFeedback(`Moved ${res.trashed_count} items to Trash (${res.freed_size_label})`);
      }
      await runUninstallSearch(uninstQuery(), null, true, true);
    } catch (err) {
      showFeedback(String(err), true);
    } finally {
      setUninstExecuting(false);
    }
  };

  const openStatsView = async (year: number | null) => {
    setSavedRootQuery(rootQuery());
    setPopoverOpen(false);
    setStatsYear(year);
    setMode('stats');
    try {
      const report = await api.getUsageStats(year);
      setStatsReport(report);
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const handleExportStats = async () => {
    try {
      const path = await api.exportUsageStats(statsYear());
      showFeedback(t().feedback.exportedStats(path.split('/').pop() ?? path));
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const handleExportWrappedPng = async () => {
    const rep = statsReport();
    if (!rep || exportingWrappedPng()) return;
    setExportingWrappedPng(true);
    try {
      const dataUrl = await renderWrappedPosterPng(rep, locale() === 'zh');
      const path = await api.exportWrappedPng(statsYear(), dataUrl);
      showFeedback(t().feedback.exportedStats(path.split('/').pop() ?? path));
    } catch (err) {
      showFeedback(String(err), true);
    } finally {
      setExportingWrappedPng(false);
    }
  };

  const refreshSyncStatus = async () => {
    try {
      const status = await api.getSyncStatus();
      setSyncStatus(status);
    } catch {
      // keep current state
    }
  };

  const refreshPermissionsStatus = async () => {
    try {
      const st = await api.getPermissionsStatus();
      setPermissions(st);
    } catch {
      // keep current state
    }
  };

  const handleRequestAccessibility = async () => {
    try {
      const st = await api.requestAccessibilityPermission();
      setPermissions(st);
      if (st.accessibility_trusted) {
        showFeedback(t().feedback.accessibilityAlreadyGranted);
      } else {
        showFeedback(t().feedback.accessibilityEnableHint);
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const handleOpenAccessibilitySettings = async () => {
    try {
      await api.openAccessibilitySettings();
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const handleOpenKeyboardShortcuts = async () => {
    try {
      await api.openKeyboardShortcutsSettings();
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const openOnboardingView = async (initialStep = 0) => {
    try {
      const [snap, perms] = await Promise.all([
        api.getSettings(),
        api.getPermissionsStatus(),
      ]);
      setSettings(snap);
      setPermissions(perms);
    } catch {
      // keep current state
    }
    setSavedRootQuery(rootQuery());
    setPopoverOpen(false);
    setOnboardingStep(Math.max(0, Math.min(ONBOARDING_STEP_COUNT - 1, initialStep)));
    setMode('onboarding');
  };

  const finishOnboarding = async () => {
    if (!onboardingCompleted()) {
      setOnboardingCompleted(true);
      try {
        await api.completeOnboarding();
      } catch {
        // non-fatal
      }
    }
    exitSubViewToRoot();
    showFeedback(t().feedback.onboardingReady);
  };

  const openSettingsView = async () => {
    try {
      const [snap, sync, acct, perms] = await Promise.all([
        api.getSettings(),
        api.getSyncStatus(),
        api.accountGetStatus().catch(() => null),
        api.getPermissionsStatus(),
      ]);
      setSettings(snap);
      setSyncStatus(sync);
      if (acct) setAccountStatus(acct);
      setPermissions(perms);
    } catch {
      // keep current state
    }
    setSavedRootQuery(rootQuery());
    setPopoverOpen(false);
    setMode('settings');
  };

  const handleSyncConfigUpdate = async (patch: SyncConfigPatch) => {
    try {
      const next = await api.updateSyncConfig(patch);
      setSyncStatus(next);
      showFeedback(t().feedback.syncSaved);
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const handleSaveS3Credentials = async (accessKey: string, secretKey: string) => {
    try {
      const msg = await api.saveS3Credentials(accessKey, secretKey);
      showFeedback(msg);
      await refreshSyncStatus();
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const handleSetupPassphrase = async (passphrase: string) => {
    try {
      const msg = await api.setupSyncPassphrase(passphrase);
      showFeedback(msg);
      await refreshSyncStatus();
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const handleTriggerSync = async () => {
    try {
      const msg = await api.triggerSyncNow();
      showFeedback(msg);
      window.setTimeout(() => void refreshSyncStatus(), 1200);
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const handleSettingsUpdate = async (patch: SettingsPatch) => {
    try {
      const next = await api.updateSettings(patch);
      setSettings(next);
      if (patch.language) {
        setLanguagePref(next.language);
        const label =
          t().settings.languageOptions.find((o) => o.value === next.language)?.label ??
          next.language;
        showFeedback(t().feedback.languageUpdated(label));
      } else if (patch.theme) {
        applyTheme(next.theme);
        const label =
          t().settings.themeOptions.find((o) => o.value === next.theme)?.label ?? next.theme;
        showFeedback(t().feedback.appearanceUpdated(label));
      } else if (patch.layout_size) {
        applyLayoutSize(next.layout_size);
        const label =
          t().settings.layoutSizeOptions.find((o) => o.value === next.layout_size)?.label ??
          next.layout_size;
        showFeedback(t().feedback.layoutSizeUpdated(label));
      } else if (patch.interface_font) {
        applyFonts(next.interface_font, next.text_font);
        showFeedback(t().feedback.uiFontUpdated(next.interface_font));
      } else if (patch.text_font) {
        applyFonts(next.interface_font, next.text_font);
        showFeedback(t().feedback.textFontUpdated(next.text_font));
      } else if (patch.hotkey) {
        showFeedback(t().feedback.hotkeyUpdated(next.hotkey));
      } else if (patch.shuangpin_scheme) {
        const label =
          t().settings.shuangpinOptions.find((o) => o.value === next.shuangpin_scheme)?.label ??
          next.shuangpin_scheme;
        showFeedback(t().feedback.shuangpinUpdated(label));
      } else if (patch.retention_days) {
        showFeedback(t().feedback.retentionUpdated(next.retention_days));
      } else if (patch.clipboard_enter_action) {
        const label =
          next.clipboard_enter_action === 'paste'
            ? t().settings.clipEnterOptions[1].label
            : t().settings.clipEnterOptions[0].label;
        showFeedback(t().feedback.clipEnterUpdated(label));
      } else if (patch.launch_at_login !== undefined) {
        if (next.launch_at_login_status === 'requires_approval') {
          showFeedback(t().feedback.launchAtLoginRequiresApproval);
        } else if (next.launch_at_login) {
          showFeedback(t().feedback.launchAtLoginEnabled);
        } else {
          showFeedback(t().feedback.launchAtLoginDisabled);
        }
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const exitSubViewToRoot = () => {
    splitQueryDebouncer.cancel();
    splitPreviewDebouncer.cancel();
    uninstPlanDebouncer.cancel();
    scriptRefreshScheduler.cancel();
    const prevQuery = savedRootQuery();
    setUninstConfirmArmed(false);
    setMode('root');
    setRootQuery(prevQuery);
    void runRootQuery(prevQuery);
    queueMicrotask(() => {
      headerInputEl?.focus();
      headerInputEl?.setSelectionRange(prevQuery.length, prevQuery.length);
    });
  };

  // Strict 5-step deterministic Esc rollback stack (Section 6.4)
  const handleEsc = async () => {
    // 1. Secondary action popover open -> close popover only
    if (popoverOpen()) {
      setPopoverOpen(false);
      queueMicrotask(() => headerInputEl?.focus());
      return;
    }
    // 2. Active AI stream / script running -> cancel task, preserve partial output
    if (canvasStreaming()) {
      await api.cancelActiveStream();
      setCanvasStreaming(false);
      window.clearInterval(elapsedInterval);
      showFeedback(t().feedback.streamCancelled);
      return;
    }
    // 2b. Armed destructive Trash confirmation in Uninstall -> disarm safely first
    if (mode() === 'uninstall' && uninstConfirmArmed()) {
      setUninstConfirmArmed(false);
      showFeedback(t().feedback.trashCancelled);
      return;
    }
    // 2c. Armed destructive system command confirmation in Root -> disarm safely first
    if (mode() === 'root' && armedConfirmId()) {
      setArmedConfirmId(null);
      showFeedback(t().feedback.actionCancelled);
      return;
    }
    // 3. In sub-view (split / canvas / slots / settings / onboarding / stats / uninstall) -> return to root preserving prior query
    if (mode() === 'split' && splitSource() === 'clipboard') {
      if (splitQuery().length > 0) {
        setSplitQuery('');
        splitQueryDebouncer.flush(() => {
          void runSplitQuery('clipboard', '');
        });
        return;
      }
      if (clipFilter() !== 'all') {
        applyClipFilter('all');
        return;
      }
    }
    if (mode() === 'onboarding') {
      await finishOnboarding();
      return;
    }
    if (mode() !== 'root') {
      exitSubViewToRoot();
      return;
    }
    // 4. In root with non-empty query -> clear query
    if (rootQuery().length > 0) {
      setRootQuery('');
      void runRootQuery('');
      return;
    }
    // 5. In root with empty query -> hide panel immediately
    hidePanelNow();
  };

  const handleCanvasRetry = async (toggleFallback: boolean) => {
    const pid = canvasPromptId();
    if (!pid || pid.startsWith('script:')) return;
    const nextFallback = toggleFallback ? !canvasUsingFallback() : canvasUsingFallback();
    setCanvasUsingFallback(nextFallback);
    try {
      const res = await api.streamRetryOrFollowup(pid, null, null, nextFallback);
      handleExecuteResponse(res);
    } catch (err) {
      setCanvasError(String(err));
    }
  };

  const handleCanvasFollowup = async () => {
    const pid = canvasPromptId();
    const instr = canvasFollowup().trim();
    if (!pid || !instr) return;
    try {
      const res = await api.streamRetryOrFollowup(
        pid,
        canvasContent(),
        instr,
        canvasUsingFallback(),
      );
      handleExecuteResponse(res);
    } catch (err) {
      setCanvasError(String(err));
    }
  };

  const submitSlots = async (secondary: boolean) => {
    try {
      const res = await api.executeRootItem(
        slotItemId(),
        secondary,
        slotValues(),
        undefined,
      );
      handleExecuteResponse(res);
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const handleGlobalKeyDown = (e: KeyboardEvent) => {
    if (isImeComposing(e)) return;

    if (e.key === 'Meta') {
      if (!cmdHeld() && cmdHoldTimer === undefined) {
        cmdHoldTimer = window.setTimeout(() => {
          cmdHoldTimer = undefined;
          setCmdHeld(true);
        }, CMD_HOLD_DELAY_MS);
      }
      return;
    }

    // Cancel pending cmd-hold reveal when a quick ⌘ shortcut is pressed
    if (e.metaKey && cmdHoldTimer !== undefined) {
      window.clearTimeout(cmdHoldTimer);
      cmdHoldTimer = undefined;
    }

    // While recording a new hotkey in Settings, let SettingsView capture all keystrokes
    if (recordingHotkey()) return;

    // Global 1-step escape: ⌘ + Esc hides unconditionally from any depth
    if (e.key === 'Escape' && e.metaKey) {
      e.preventDefault();
      hidePanelNow();
      return;
    }

    // ⌘, toggles inline Settings view directly
    if (e.metaKey && e.key === ',') {
      e.preventDefault();
      void api.recordShortcut('⌘,', 'Settings');
      if (mode() === 'settings') {
        exitSubViewToRoot();
      } else {
        void openSettingsView();
      }
      return;
    }

    // ⌘K toggles bottom-right secondary action popover
    if (e.metaKey && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      void api.recordShortcut('⌘K', 'Actions');
      if (popoverOpen()) {
        setPopoverOpen(false);
        queueMicrotask(() => headerInputEl?.focus());
      } else {
        void openActionPopover();
      }
      return;
    }

    if (popoverOpen()) return;

    if (e.key === 'Escape') {
      e.preventDefault();
      void handleEsc();
      return;
    }

    // ⌘1..⌘8 quick execute in Root List (Section 5.5)
    if (mode() === 'root' && e.metaKey && !e.shiftKey && !e.altKey && e.key >= '1' && e.key <= '8') {
      e.preventDefault();
      const target = Number(e.key) - 1;
      if (target < totalRootCount()) {
        void api.recordShortcut(`⌘${e.key}`, 'Quick Launch');
        void executeRootAt(target, false);
      }
      return;
    }

    // Preview / Canvas / Uninstall page scrolling: Ctrl+U / Ctrl+D or Option+↑ / Option+↓
    const activeScroll =
      mode() === 'split' || mode() === 'uninstall'
        ? previewScrollEl
        : mode() === 'canvas'
          ? canvasScrollEl
          : undefined;
    if (activeScroll) {
      if ((e.ctrlKey && e.key === 'u') || (e.altKey && e.key === 'ArrowUp')) {
        e.preventDefault();
        activeScroll.scrollTop -= 120;
        return;
      }
      if ((e.ctrlKey && e.key === 'd') || (e.altKey && e.key === 'ArrowDown')) {
        e.preventDefault();
        activeScroll.scrollTop += 120;
        return;
      }
    }

    // Stream Canvas shortcuts
    if (mode() === 'canvas') {
      if (e.metaKey && e.key.toLowerCase() === 'r') {
        e.preventDefault();
        void handleCanvasRetry(true);
        return;
      }
      if (e.key === 'Enter' && !canvasStreaming() && canvasContent().length > 0) {
        // Plain Enter with empty follow-up input copies & closes; ⌘↵ replaces underlying selection
        if (e.metaKey || canvasFollowup().trim().length === 0) {
          e.preventDefault();
          void api.streamFinishAction(canvasContent(), e.metaKey);
          return;
        }
      }
      return;
    }

    // Multi-habit list navigation: ↑/↓, Ctrl+N/P, Ctrl+J/K (Section 6.4)
    const isDown =
      e.key === 'ArrowDown' || (e.ctrlKey && (e.key === 'n' || e.key === 'j'));
    const isUp =
      e.key === 'ArrowUp' || (e.ctrlKey && (e.key === 'p' || e.key === 'k'));

    if (mode() === 'root') {
      const count = totalRootCount();
      const sel = selectedRootItem();
      if (e.metaKey && e.key === 'Backspace' && sel?.kind === 'app') {
        e.preventDefault();
        void api.recordShortcut('⌘⌫', 'Uninstall');
        void openUninstallView(sel.id);
        return;
      }
      if (e.metaKey && e.shiftKey && e.key.toLowerCase() === 'c' && sel?.kind === 'app') {
        e.preventDefault();
        void runDirectSecondaryAction('root', sel.id, 'copy_path');
        return;
      }
      if (
        e.metaKey &&
        !e.shiftKey &&
        e.key.toLowerCase() === 'e' &&
        sel &&
        (sel.kind === 'prompt' || sel.kind === 'script' || sel.kind === 'snippet') &&
        sel.id !== 'builtin:snippets'
      ) {
        e.preventDefault();
        void runDirectSecondaryAction('root', sel.id, 'open_source');
        return;
      }
      if (isDown && count > 0) {
        e.preventDefault();
        setRootIdx((i) => (i + 1) % count);
      } else if (isUp && count > 0) {
        e.preventDefault();
        setRootIdx((i) => (i - 1 + count) % count);
      } else if (e.key === 'Enter' && count > 0) {
        e.preventDefault();
        void executeRootAt(rootIdx(), e.metaKey);
      }
    } else if (mode() === 'split') {
      const items = splitItems();
      const count = items.length;
      const curItem = items[splitIdx()];
      if (splitSource() === 'clipboard' && e.key === 'Tab') {
        e.preventDefault();
        const curIdx = CLIPBOARD_FILTER_KINDS.indexOf(clipFilter());
        const step = e.shiftKey ? -1 : 1;
        const nextKind =
          CLIPBOARD_FILTER_KINDS[
            (curIdx + step + CLIPBOARD_FILTER_KINDS.length) % CLIPBOARD_FILTER_KINDS.length
          ];
        applyClipFilter(nextKind);
        return;
      }
      if (curItem && splitSource() === 'clipboard') {
        if (e.metaKey && !e.shiftKey && e.key.toLowerCase() === 'p') {
          e.preventDefault();
          void runDirectSecondaryAction('clipboard', curItem.id, 'toggle_pin');
          return;
        }
        if (e.metaKey && !e.shiftKey && e.key.toLowerCase() === 'o' && curItem.kind === 'url') {
          e.preventDefault();
          void runDirectSecondaryAction('clipboard', curItem.id, 'open_url');
          return;
        }
        if (e.metaKey && e.key === 'Backspace') {
          e.preventDefault();
          void runDirectSecondaryAction('clipboard', curItem.id, 'delete');
          return;
        }
      }
      if (curItem && splitSource() === 'snippets') {
        if (e.metaKey && !e.shiftKey && e.key.toLowerCase() === 'e') {
          e.preventDefault();
          void runDirectSecondaryAction('snippets', curItem.id, 'open_source');
          return;
        }
      }
      if (splitSource() === 'processes' && e.metaKey && !e.shiftKey && e.key.toLowerCase() === 'r') {
        e.preventDefault();
        void runDirectSecondaryAction(
          'processes',
          curItem?.id ?? 'proc:0',
          'refresh_processes',
        );
        return;
      }
      if (isDown && count > 0) {
        e.preventDefault();
        setSplitIdx((i) => (i + 1) % count);
      } else if (isUp && count > 0) {
        e.preventDefault();
        setSplitIdx((i) => (i - 1 + count) % count);
      } else if (e.key === 'Enter' && count > 0) {
        e.preventDefault();
        void executeSplitAt(splitIdx(), e.metaKey);
      }
    } else if (mode() === 'uninstall') {
      const rows = uninstApps();
      if (isDown && rows.length > 0) {
        e.preventDefault();
        const next = (uninstIdx() + 1) % rows.length;
        setUninstIdx(next);
        scheduleUninstallPlan(rows[next].id, false);
      } else if (isUp && rows.length > 0) {
        e.preventDefault();
        const next = (uninstIdx() - 1 + rows.length) % rows.length;
        setUninstIdx(next);
        scheduleUninstallPlan(rows[next].id, false);
      } else if (e.key === 'Enter' && e.metaKey) {
        e.preventDefault();
        void handleUninstallConfirm();
      }
    } else if (mode() === 'onboarding') {
      const lastStep = ONBOARDING_STEP_COUNT - 1;
      if (e.key === 'ArrowRight' || (e.key === 'Tab' && !e.shiftKey)) {
        e.preventDefault();
        setOnboardingStep((s) => Math.min(lastStep, s + 1));
      } else if (e.key === 'ArrowLeft' || (e.key === 'Tab' && e.shiftKey)) {
        e.preventDefault();
        setOnboardingStep((s) => Math.max(0, s - 1));
      } else if (e.key === 'Enter' && !e.metaKey) {
        e.preventDefault();
        if (onboardingStep() < lastStep) {
          setOnboardingStep((s) => s + 1);
        } else {
          void finishOnboarding();
        }
      }
    }
  };

  const handleGlobalKeyUp = (e: KeyboardEvent) => {
    if (e.key === 'Meta') {
      clearCmdHold();
    }
  };

  onMount(async () => {
    // Hard anti-WebView lock: disable browser default context menu
    const preventContext = (e: MouseEvent) => e.preventDefault();
    const focusInputNow = () => {
      if (mode() === 'onboarding' || mode() === 'settings') {
        void refreshPermissionsStatus();
      }
      if (popoverOpen()) return;
      if (mode() === 'slots') {
        setSlotFocusTick((t) => t + 1);
      } else if (mode() !== 'settings' && mode() !== 'stats' && mode() !== 'onboarding') {
        headerInputEl?.focus();
      }
    };
    window.addEventListener('contextmenu', preventContext);
    window.addEventListener('keydown', handleGlobalKeyDown);
    window.addEventListener('keyup', handleGlobalKeyUp);
    window.addEventListener('blur', clearCmdHold);
    window.addEventListener('focus', focusInputNow);

    const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
    let themePref = 'system';
    const onThemeMedia = () => {
      if (themePref === 'system') applyTheme('system');
    };
    mediaQuery.addEventListener('change', onThemeMedia);

    const unWake = await onWake((payload) => {
      const nextLayout = normalizeLayoutSize(payload.layout_size);
      setLanguagePref(payload.language);
      themePref = payload.theme;
      applyTheme(payload.theme);
      applyLayoutSize(payload.layout_size);
      applyFonts(payload.interface_font, payload.text_font);
      clearCmdHold();

      // Sync resize dedup key with the exact pixel height Rust already applied before ordering front
      lastResizedKey = `${nextLayout}:${Math.round(payload.applied_height)}`;

      // Preserve the exact active window/view when beck was dismissed by clicking another app
      // or while the user is walking through Onboarding (e.g. returning from System Settings).
      if (payload.preserve_state || mode() === 'onboarding') {
        batch(() => {
          setSettings((prev) => ({
            ...prev,
            language: payload.language,
            theme: payload.theme,
            layout_size: payload.layout_size,
            interface_font: payload.interface_font,
            text_font: payload.text_font,
            clipboard_enter_action: payload.clipboard_enter_action,
          }));
          setFrontmostApp(payload.frontmost_app);
          setSelectionChars(payload.selection_chars);
        });
        if (mode() === 'onboarding' || mode() === 'settings') {
          void refreshPermissionsStatus();
        }
        void api.panelReadyFlush().then((extra) => {
          const typed = `${payload.prebuffered}${extra}`;
          if (typed && mode() === 'root') {
            const next = rootQuery() + typed;
            setRootQuery(next);
            void runRootQuery(next);
          }
          const focusCurrent = () => {
            if (popoverOpen()) return;
            if (mode() === 'slots') {
              setSlotFocusTick((t) => t + 1);
            } else if (mode() !== 'settings' && mode() !== 'stats' && mode() !== 'onboarding') {
              headerInputEl?.focus();
            }
          };
          queueMicrotask(focusCurrent);
          requestAnimationFrame(focusCurrent);
        });
        return;
      }

      splitQueryDebouncer.cancel();
      splitPreviewDebouncer.cancel();
      uninstPlanDebouncer.cancel();
      scriptRefreshScheduler.cancel();
      rootQuerySeq += 1;

      batch(() => {
        setSettings((prev) => ({
          ...prev,
          language: payload.language,
          theme: payload.theme,
          layout_size: payload.layout_size,
          interface_font: payload.interface_font,
          text_font: payload.text_font,
          clipboard_enter_action: payload.clipboard_enter_action,
        }));
        setFrontmostApp(payload.frontmost_app);
        setSelectionChars(payload.selection_chars);
        setPopoverOpen(false);
        setUninstConfirmArmed(false);
        setArmedConfirmId(null);
        setMode('root');
        setRootQuery(payload.prebuffered);
        if (payload.initial_root) {
          setCalc(payload.initial_root.calc);
          setRootItems(payload.initial_root.items);
          setFallbackRows(payload.initial_root.fallback_rows);
          setIsPortMode(payload.initial_root.is_port_mode);
          setRootIdx(0);
        }
      });

      const focusAndPlace = (len: number) => {
        headerInputEl?.focus();
        headerInputEl?.setSelectionRange(len, len);
      };
      queueMicrotask(() => focusAndPlace(payload.prebuffered.length));
      requestAnimationFrame(() => focusAndPlace(rootQuery().length));

      // Drain any characters typed during the few ms before WebView received wake
      void api.panelReadyFlush().then((extra) => {
        if (!extra && payload.initial_root) return;
        const initial = `${payload.prebuffered}${extra}`;
        setRootQuery(initial);
        void runRootQuery(initial);
        queueMicrotask(() => focusAndPlace(initial.length));
        requestAnimationFrame(() => focusAndPlace(initial.length));
      });
    });

    const unHidden = await onHidden((payload) => {
      if (mode() === 'onboarding') return;
      splitQueryDebouncer.cancel();
      splitPreviewDebouncer.cancel();
      uninstPlanDebouncer.cancel();
      scriptRefreshScheduler.cancel();
      rootQuerySeq += 1;
      lastResizedKey = `${normalizeLayoutSize(payload.layout_size)}:${Math.round(payload.applied_height)}`;
      batch(() => {
        setPopoverOpen(false);
        setUninstConfirmArmed(false);
        setArmedConfirmId(null);
        setMode('root');
        setRootQuery('');
        setCalc(payload.initial_root.calc);
        setRootItems(payload.initial_root.items);
        setFallbackRows(payload.initial_root.fallback_rows);
        setIsPortMode(payload.initial_root.is_port_mode);
        setRootIdx(0);
      });
    });

    const unCatalog = await onCatalogUpdated(() => {
      if (mode() === 'root') {
        void runRootQuery(rootQuery(), true);
      } else if (mode() === 'uninstall') {
        const focusedId = uninstApps()[uninstIdx()]?.id ?? null;
        void runUninstallSearch(uninstQuery(), focusedId);
      }
    });

    const unClipboard = await onClipboardUpdated(() => {
      if (mode() === 'split' && splitSource() === 'clipboard') {
        void runSplitQuery('clipboard', splitQuery(), true);
      }
      if (mode() === 'settings') {
        void refreshSyncStatus();
      }
    });

    const unStream = await onStream((ev) => {
      if (ev.type === 'script_item') {
        if (mode() === 'split' && splitSource() === 'script') {
          scriptRefreshScheduler.schedule(() => {
            if (mode() === 'split' && splitSource() === 'script') {
              void runSplitQuery('script', splitQuery(), true);
            }
          });
        }
        return;
      }
      if (ev.run_id !== canvasRunId()) return;

      if (ev.type === 'chunk') {
        if (!canvasFirstToken()) setCanvasFirstToken(true);
        setCanvasContent((prev) => prev + ev.delta);
      } else if (ev.type === 'done') {
        setCanvasStreaming(false);
        window.clearInterval(elapsedInterval);
        setCanvasElapsedMs(ev.elapsed_ms);

        // Honor prompt output modes (replace_selection / copy_and_close) automatically on finish
        if (canvasOutputMode() === 'replace_selection') {
          void api.streamFinishAction(canvasContent(), true);
        } else if (canvasOutputMode() === 'copy_and_close') {
          void api.streamFinishAction(canvasContent(), false);
        } else {
          queueMicrotask(() => headerInputEl?.focus());
        }
      } else if (ev.type === 'error') {
        setCanvasStreaming(false);
        window.clearInterval(elapsedInterval);
        const codeTag = ev.status_code
          ? ` [HTTP ${ev.status_code}]`
          : ev.exit_code !== null
            ? ` [exit ${ev.exit_code}]`
            : '';
        setCanvasError(`${ev.message}${codeTag}`);
      } else if (ev.type === 'cancelled') {
        setCanvasStreaming(false);
        window.clearInterval(elapsedInterval);
      }
    });

    const unFeedback = await onFeedback((ev) => {
      showFeedback(ev.message, ev.is_error);
      if (mode() === 'settings') {
        void refreshSyncStatus();
      }
    });

    const unAccountStatus = await onAccountStatus((status) => {
      setAccountStatus(status);
    });

    const unAccountSyncApplied = await onAccountSyncApplied((changed) => {
      if (changed) {
        void api
          .getSettings()
          .then((snap) => {
            setSettings(snap);
            setLanguagePref(snap.language);
            applyTheme(snap.theme);
            applyLayoutSize(snap.layout_size);
            applyFonts(snap.interface_font, snap.text_font);
          })
          .catch(() => {});
      }
    });

    // Bootstrap initial state
    let shouldRevealPanel = true;
    try {
      const [boot, handoff] = await Promise.all([
        api.getBootstrapState(),
        api.updaterTakeHandoff().catch(() => null),
      ]);
      setLanguagePref(boot.language);
      themePref = boot.theme;
      applyTheme(boot.theme);
      applyLayoutSize(boot.layout_size);
      applyFonts(boot.interface_font, boot.text_font);
      setSettings((prev) => ({
        ...prev,
        language: boot.language,
        theme: boot.theme,
        layout_size: boot.layout_size,
        interface_font: boot.interface_font,
        text_font: boot.text_font,
        hotkey: boot.hotkey,
        shuangpin_scheme: boot.shuangpin_scheme,
        clipboard_enter_action: boot.clipboard_enter_action,
        config_path: boot.config_path,
      }));
      setOnboardingCompleted(boot.onboarding_completed);
      setFrontmostApp(boot.frontmost_app);
      setSelectionChars(boot.selection_chars);
      void refreshPermissionsStatus();

      if (handoff) {
        const st = handoff.app_state ?? {};
        if (st.panel_visible === false) {
          shouldRevealPanel = false;
        }
        const restoredRoot = typeof st.root_query === 'string' ? st.root_query : '';
        const restoredSavedRoot =
          typeof st.saved_root_query === 'string' ? st.saved_root_query : restoredRoot;
        setRootQuery(restoredRoot);
        setSavedRootQuery(restoredSavedRoot);
        await runRootQuery(restoredRoot);

        const restoredMode = st.mode;
        if (restoredMode === 'settings') {
          await openSettingsView();
        } else if (restoredMode === 'onboarding') {
          await openOnboardingView(0);
        } else if (restoredMode === 'stats') {
          await openStatsView(new Date().getFullYear());
        } else if (restoredMode === 'uninstall') {
          await openUninstallView(null);
        } else if (
          restoredMode === 'split' &&
          typeof st.split_source === 'string' &&
          st.split_source
        ) {
          const splitQ = typeof st.split_query === 'string' ? st.split_query : '';
          setSplitSource(st.split_source);
          setSplitTitle(
            typeof st.split_title === 'string' && st.split_title
              ? st.split_title
              : 'Clipboard History',
          );
          setSplitQuery(splitQ);
          setMode('split');
          await runSplitQuery(st.split_source, splitQ);
        }
        showFeedback(t().feedback.updatedTo(handoff.to_version));
      } else {
        await runRootQuery('');
        if (!boot.onboarding_completed) {
          await openOnboardingView(0);
        }
      }
      if (mode() === 'root') {
        queueMicrotask(() => headerInputEl?.focus());
      }
    } catch {
      // Allow preview rendering in standalone Vite mode
    } finally {
      if (shouldRevealPanel) {
        const h = desiredHeight();
        lastResizedKey = `${normalizeLayoutSize(settings().layout_size)}:${h}`;
        await api.panelResize(h).catch(() => {});
        requestAnimationFrame(() => {
          void api.revealInitialPanel().catch(() => {});
        });
      }
    }

    onCleanup(() => {
      window.removeEventListener('contextmenu', preventContext);
      window.removeEventListener('keydown', handleGlobalKeyDown);
      window.removeEventListener('keyup', handleGlobalKeyUp);
      window.removeEventListener('blur', clearCmdHold);
      window.removeEventListener('focus', focusInputNow);
      mediaQuery.removeEventListener('change', onThemeMedia);
      window.clearInterval(elapsedInterval);
      window.clearTimeout(feedbackTimer);
      window.clearTimeout(cmdHoldTimer);
      splitQueryDebouncer.cancel();
      splitPreviewDebouncer.cancel();
      uninstPlanDebouncer.cancel();
      scriptRefreshScheduler.cancel();
      unWake();
      unHidden();
      unCatalog();
      unClipboard();
      unStream();
      unFeedback();
      unAccountStatus();
      unAccountSyncApplied();
    });
  });

  // Footer dynamic hints strictly matching real keybindings (Section 6.1)
  const footerInfo = createMemo(() => {
    const m = mode();
    const d = t();
    const f = d.root.footer;
    const c = d.common;
    if (m === 'split') {
      const count = splitItems().length;
      const src = splitSource();
      if (src === 'processes') {
        return {
          summary: d.split.processesCount(count),
          primary: count > 0 ? d.split.terminate : c.back,
          primaryKeycap: count > 0 ? '↵' : '⎋',
          secondary: count > 0 ? d.split.forceKill : null,
          secondaryKeycap: '⌘↵',
          danger: count > 0,
        };
      }
      const isClip = src === 'clipboard';
      const clipCopy = settings().clipboard_enter_action !== 'paste';
      return {
        summary: d.root.itemsCount(count),
        primary: count > 0 ? (isClip ? (clipCopy ? c.copy : c.paste) : f.insert) : c.back,
        primaryKeycap: count > 0 ? '↵' : '⎋',
        secondary:
          count > 0 ? (isClip ? (clipCopy ? c.paste : f.copyOnly) : f.copyOnly) : null,
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }
    if (m === 'canvas') {
      const chars = canvasContent().length;
      const secs = (canvasElapsedMs() / 1000).toFixed(1);
      const summary = d.stream.charsSummary(canvasProvider(), chars, secs);
      if (canvasStreaming()) {
        return {
          summary,
          primary: c.stop,
          primaryKeycap: '⎋',
          secondary: null,
          secondaryKeycap: '⌘↵',
          danger: false,
        };
      }
      if (canvasFollowup().trim().length > 0) {
        return {
          summary,
          primary: f.send,
          primaryKeycap: '↵',
          secondary: canvasContent().length > 0 ? f.replaceSelection : null,
          secondaryKeycap: '⌘↵',
          danger: false,
        };
      }
      return {
        summary,
        primary: canvasContent().length > 0 ? c.copy : c.back,
        primaryKeycap: canvasContent().length > 0 ? '↵' : '⎋',
        secondary: canvasContent().length > 0 ? f.replaceSelection : null,
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }
    if (m === 'settings') {
      return {
        summary: f.settingsHint,
        primary: c.back,
        primaryKeycap: '⎋',
        secondary: null,
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }
    if (m === 'onboarding') {
      const step = onboardingStep();
      const total = ONBOARDING_STEP_COUNT;
      const isLast = step >= total - 1;
      return {
        summary: f.onboardingSummary(step + 1, total),
        primary: isLast ? f.startUsingBeck : c.continue,
        primaryKeycap: '↵',
        secondary: step > 0 ? c.previous : c.skip,
        secondaryKeycap: step > 0 ? '←' : '⎋',
        danger: false,
      };
    }
    if (m === 'stats') {
      return {
        summary: f.statsHint,
        primary: c.back,
        primaryKeycap: '⎋',
        secondary: null,
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }
    if (m === 'uninstall') {
      const plan = uninstPlan();
      const canTrash =
        !!plan &&
        !plan.is_protected &&
        plan.items.some((i) => !!uninstChecked()[i.path]);
      return {
        summary: f.uninstallHint(uninstApps().length),
        primary: uninstConfirmArmed() ? c.cancel : c.back,
        primaryKeycap: '⎋',
        secondary: canTrash
          ? uninstConfirmArmed()
            ? f.confirmTrash
            : f.moveToTrash
          : null,
        secondaryKeycap: '⌘↵',
        danger: true,
      };
    }
    if (m === 'slots') {
      return {
        summary: f.slotsHint,
        primary: c.run,
        primaryKeycap: '↵',
        secondary: c.copy,
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }

    // Root mode
    const ctxText = frontmostApp()
      ? selectionChars() > 0
        ? d.root.charsSelected(frontmostApp()!, selectionChars())
        : `${frontmostApp()}`
      : 'beck';
    if (calc() && rootIdx() === 0) {
      return {
        summary: ctxText,
        primary: f.copyResult,
        primaryKeycap: '↵',
        secondary: f.inject,
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }
    if (isPortMode()) {
      const count = rootItems().length;
      return {
        summary: d.root.portsCount(count),
        primary: count > 0 ? 'SIGTERM' : c.clear,
        primaryKeycap: count > 0 ? '↵' : '⎋',
        secondary: count > 0 ? 'SIGKILL' : null,
        secondaryKeycap: '⌘↵',
        danger: true,
      };
    }
    const sel = selectedRootItem();
    if (sel) {
      if (armedConfirmId() === sel.id) {
        const locTitle = localizeProjectedItem(sel).title;
        return {
          summary: d.root.confirmPrompt(locTitle),
          summaryDanger: true,
          primary: f.confirmRun,
          primaryKeycap: '↵',
          primaryDanger: true,
          secondary: c.cancel,
          secondaryKeycap: '⎋',
          danger: false,
        };
      }
      switch (sel.kind) {
        case 'app':
          return {
            summary: ctxText,
            primary: f.open,
            primaryKeycap: '↵',
            secondary: f.reveal,
            secondaryKeycap: '⌘↵',
            danger: false,
          };
        case 'window':
          return {
            summary: ctxText,
            primary: f.tile,
            primaryKeycap: '↵',
            secondary: null,
            secondaryKeycap: '⌘↵',
            danger: false,
          };
        case 'snippet':
          if (sel.id === 'builtin:snippets') {
            return {
              summary: ctxText,
              primary: f.open,
              primaryKeycap: '↵',
              secondary: null,
              secondaryKeycap: '⌘↵',
              danger: false,
            };
          }
          return {
            summary: ctxText,
            primary: sel.arg_slots.length > 0 ? f.fillArgs : f.insert,
            primaryKeycap: '↵',
            secondary: sel.arg_slots.length > 0 ? null : c.copy,
            secondaryKeycap: '⌘↵',
            danger: false,
          };
        case 'quicklink':
          return {
            summary: ctxText,
            primary: sel.arg_slots.length > 0 ? f.fillArgs : f.openUrl,
            primaryKeycap: '↵',
            secondary: sel.arg_slots.length > 0 ? null : f.copyUrl,
            secondaryKeycap: '⌘↵',
            danger: false,
          };
        case 'clipboard':
          return {
            summary: ctxText,
            primary: f.open,
            primaryKeycap: '↵',
            secondary: null,
            secondaryKeycap: '⌘↵',
            danger: false,
          };
        default:
          return {
            summary: ctxText,
            primary: f.run,
            primaryKeycap: '↵',
            secondary: null,
            secondaryKeycap: '⌘↵',
            danger: false,
          };
      }
    }
    const fb = fallbackRows()[rootIdx()];
    if (fb) {
      return {
        summary: ctxText,
        primary: f.run,
        primaryKeycap: '↵',
        secondary: null,
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }
    return {
      summary: ctxText,
      primary: null,
      primaryKeycap: '↵',
      secondary: null,
      secondaryKeycap: '⌘↵',
      danger: false,
    };
  });

  const handleFooterPrimary = () => {
    const m = mode();
    if (m === 'onboarding') {
      if (onboardingStep() < ONBOARDING_STEP_COUNT - 1) {
        setOnboardingStep((s) => s + 1);
      } else {
        void finishOnboarding();
      }
      return;
    }
    if (m === 'settings' || m === 'stats') {
      exitSubViewToRoot();
      return;
    }
    if (m === 'uninstall') {
      void handleEsc();
      return;
    }
    if (m === 'canvas') {
      if (canvasStreaming()) {
        void handleEsc();
      } else if (canvasFollowup().trim().length > 0) {
        void handleCanvasFollowup();
      } else if (canvasContent().length > 0) {
        void api.streamFinishAction(canvasContent(), false);
      } else {
        exitSubViewToRoot();
      }
      return;
    }
    if (m === 'slots') {
      void submitSlots(false);
      return;
    }
    if (m === 'split') {
      if (splitItems().length > 0) {
        void executeSplitAt(splitIdx(), false);
      } else {
        exitSubViewToRoot();
      }
      return;
    }
    if (isPortMode() && rootItems().length === 0) {
      void handleEsc();
      return;
    }
    if (totalRootCount() > 0) {
      void executeRootAt(rootIdx(), false);
    }
  };

  const handleFooterSecondary = () => {
    const m = mode();
    if (m === 'onboarding') {
      if (onboardingStep() > 0) {
        setOnboardingStep((s) => s - 1);
      } else {
        void finishOnboarding();
      }
    } else if (m === 'uninstall') {
      void handleUninstallConfirm();
    } else if (m === 'canvas' && !canvasStreaming() && canvasContent().length > 0) {
      void api.streamFinishAction(canvasContent(), true);
    } else if (m === 'slots') {
      void submitSlots(true);
    } else if (m === 'split' && splitItems().length > 0) {
      void executeSplitAt(splitIdx(), true);
    } else if (m === 'root' && armedConfirmId()) {
      void handleEsc();
    } else if (m === 'root' && totalRootCount() > 0) {
      void executeRootAt(rootIdx(), true);
    }
  };

  return (
    <main class="panel-shell">
      <HeaderBar
        mode={mode()}
        query={
          mode() === 'split'
            ? splitQuery()
            : mode() === 'uninstall'
              ? uninstQuery()
              : rootQuery()
        }
        onQueryChange={(val) => {
          if (mode() === 'split') {
            setSplitQuery(val);
            const src = splitSource();
            if (src === 'clipboard' && val.trim().length > 0) {
              splitQueryDebouncer.schedule(() => {
                void runSplitQuery(src, val);
              });
            } else {
              splitQueryDebouncer.flush(() => {
                void runSplitQuery(src, val);
              });
            }
          } else if (mode() === 'uninstall') {
            setUninstQuery(val);
            void runUninstallSearch(val);
          } else {
            setArmedConfirmId(null);
            setRootQuery(val);
            void runRootQuery(val);
          }
        }}
        onBack={() => void handleEsc()}
        onboardingStep={onboardingStep()}
        onOnboardingStepChange={setOnboardingStep}
        splitTitle={
          splitSource() === 'clipboard'
            ? t().split.clipboardTitle
            : splitSource() === 'snippets'
              ? t().split.snippetsTitle
              : splitSource() === 'processes'
                ? t().split.processesTitle
                : splitTitle()
        }
        splitPlaceholder={
          splitSource() === 'processes' ? t().split.processesPlaceholder : undefined
        }
        canvasBadge={canvasBadge()}
        isStreaming={canvasStreaming()}
        waitingFirstToken={canvasStreaming() && !canvasFirstToken()}
        elapsedSec={(canvasElapsedMs() / 1000).toFixed(1)}
        followup={canvasFollowup()}
        onFollowupChange={setCanvasFollowup}
        onFollowupSubmit={() => void handleCanvasFollowup()}
        slotTitle={slotTitle()}
        slotNames={slotNames()}
        slotValues={slotValues()}
        focusedSlotIdx={focusedSlotIdx()}
        slotFocusTick={slotFocusTick()}
        onSlotFocus={setFocusedSlotIdx}
        onSlotChange={(name, val) =>
          setSlotValues((prev) => ({ ...prev, [name]: val }))
        }
        onSlotExitBack={exitSubViewToRoot}
        onSlotSubmit={(secondary) => void submitSlots(secondary)}
        inputRef={(el) => {
          headerInputEl = el;
        }}
      />

      <section class="main-stage">
        <Show when={mode() === 'root' || mode() === 'slots'}>
          <RootList
            calc={calc()}
            items={rootItems()}
            fallbackRows={fallbackRows()}
            isPortMode={isPortMode()}
            query={rootQuery()}
            selectedIndex={rootIdx()}
            armedConfirmId={armedConfirmId()}
            cmdHeld={cmdHeld()}
            dimmed={mode() === 'slots'}
            onSelect={setRootIdx}
            onExecuteIndex={(idx, sec) => void executeRootAt(idx, sec)}
          />
        </Show>

        <Show when={mode() === 'split'}>
          <SplitInspector
            items={splitItems()}
            selectedIndex={splitIdx()}
            preview={splitPreview()}
            isClipboard={splitSource() === 'clipboard'}
            isProcess={splitSource() === 'processes'}
            kindFilter={clipFilter()}
            onKindFilterChange={applyClipFilter}
            onSelect={setSplitIdx}
            onExecute={(idx, secondary) => void executeSplitAt(idx, secondary)}
            onCopyColor={(fmt) => {
              const id = splitItems()[splitIdx()]?.id;
              if (id) void runDirectSecondaryAction(splitSource(), id, `copy_color:${fmt}`);
            }}
            previewScrollRef={(el) => {
              previewScrollEl = el;
            }}
          />
        </Show>

        <Show when={mode() === 'settings'}>
          <SettingsView
            settings={settings()}
            syncStatus={syncStatus()}
            accountStatus={accountStatus()}
            permissions={permissions()}
            updateStatus={updater.status()}
            onUpdate={(patch) => void handleSettingsUpdate(patch)}
            onUpdateSync={(patch) => void handleSyncConfigUpdate(patch)}
            onSaveS3Credentials={(ak, sk) => handleSaveS3Credentials(ak, sk)}
            onSetupPassphrase={(pass) => handleSetupPassphrase(pass)}
            onTriggerSync={() => void handleTriggerSync()}
            onAccountStatusChange={setAccountStatus}
            onFeedback={showFeedback}
            onOpenConfigFile={() => void api.openConfigFile()}
            onCopyConfigPath={() => {
              void api
                .copyTextSilent(settings().config_path)
                .then(() => showFeedback(t().feedback.copiedConfigPath))
                .catch((err) => showFeedback(String(err), true));
            }}
            onRequestAccessibility={() => void handleRequestAccessibility()}
            onOpenAccessibilitySettings={() => void handleOpenAccessibilitySettings()}
            onOpenLoginItemsSettings={() => void api.openLoginItemsSettings()}
            onOpenOnboarding={() => void openOnboardingView(0)}
            onCheckUpdates={() => void updater.checkNow()}
            onTriggerUpdate={() => void updater.triggerUpdate()}
            onRecordingChange={setRecordingHotkey}
          />
        </Show>

        <Show when={mode() === 'onboarding'}>
          <OnboardingView
            step={onboardingStep()}
            settings={settings()}
            permissions={permissions()}
            onUpdateSettings={(patch) => void handleSettingsUpdate(patch)}
            onRefreshPermissions={() => void refreshPermissionsStatus()}
            onRequestAccessibility={() => void handleRequestAccessibility()}
            onOpenAccessibilitySettings={() => void handleOpenAccessibilitySettings()}
            onOpenKeyboardShortcuts={() => void handleOpenKeyboardShortcuts()}
            onRecordingChange={setRecordingHotkey}
          />
        </Show>

        <Show when={mode() === 'stats'}>
          <StatsView
            report={statsReport()}
            selectedYear={statsYear()}
            activeTab={statsTab()}
            exportingPng={exportingWrappedPng()}
            onTabChange={setStatsTab}
            onYearChange={(yr) => void openStatsView(yr)}
            onExportPng={() => void handleExportWrappedPng()}
            onExportJson={() => void handleExportStats()}
          />
        </Show>

        <Show when={mode() === 'uninstall'}>
          <UninstallView
            apps={uninstApps()}
            selectedIndex={uninstIdx()}
            plan={uninstPlan()}
            loadingPlan={uninstLoading()}
            checkedPaths={uninstChecked()}
            confirmArmed={uninstConfirmArmed()}
            executing={uninstExecuting()}
            onSelectApp={(idx) => {
              setUninstIdx(idx);
              const row = uninstApps()[idx];
              if (row) scheduleUninstallPlan(row.id, true);
            }}
            onTogglePath={(path) => {
              setUninstConfirmArmed(false);
              setUninstChecked((prev) => ({ ...prev, [path]: !prev[path] }));
            }}
            onToggleAll={handleUninstallToggleAll}
            onRequestUninstall={() => void handleUninstallConfirm()}
            previewScrollRef={(el) => {
              previewScrollEl = el;
            }}
          />
        </Show>

        <Show when={mode() === 'canvas'}>
          <StreamCanvas
            content={canvasContent()}
            isStreaming={canvasStreaming()}
            errorMessage={canvasError()}
            onRetry={() => void handleCanvasRetry(true)}
            onOpenSettings={() => void openSettingsView()}
            scrollRef={(el) => {
              canvasScrollEl = el;
            }}
          />
        </Show>
      </section>

      <FooterBar
        mode={mode()}
        contextSummary={footerInfo().summary}
        summaryDanger={'summaryDanger' in footerInfo() && !!footerInfo().summaryDanger}
        feedback={feedback()}
        primaryLabel={footerInfo().primary}
        primaryKeycap={footerInfo().primaryKeycap}
        primaryDanger={'primaryDanger' in footerInfo() && !!footerInfo().primaryDanger}
        secondaryLabel={footerInfo().secondary}
        secondaryKeycap={footerInfo().secondaryKeycap}
        secondaryDanger={footerInfo().danger}
        showRetry={mode() === 'canvas' && !canvasStreaming() && !canvasPromptId().startsWith('script:')}
        canShowActions={canShowActions()}
        updateStatus={updater.status()}
        onPrimary={handleFooterPrimary}
        onSecondary={handleFooterSecondary}
        onRetry={() => void handleCanvasRetry(true)}
        onTriggerUpdate={() => void updater.triggerUpdate()}
        onToggleActions={() => {
          if (popoverOpen()) {
            setPopoverOpen(false);
            queueMicrotask(() => headerInputEl?.focus());
          } else {
            void openActionPopover();
          }
        }}
      />

      <ActionPopover
        open={popoverOpen()}
        actions={popoverActions()}
        currentAlias={currentSelectedAlias()}
        onExecute={(act, extra) => void handleSecondaryAction(act, extra)}
        onClose={() => {
          setPopoverOpen(false);
          queueMicrotask(() => headerInputEl?.focus());
        }}
      />
    </main>
  );
}
