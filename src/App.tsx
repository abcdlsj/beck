import {
  Show,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
} from 'solid-js';
import {
  api,
  onCatalogUpdated,
  onClipboardUpdated,
  onFeedback,
  onStream,
  onWake,
} from './lib/tauri';
import { isImeComposing } from './lib/ui';
import type {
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
  UninstallAppRow,
  UninstallPlan,
  UsageStatsReport,
  ViewMode,
} from './types/ipc';
import { HeaderBar } from './components/HeaderBar';
import { RootList } from './components/RootList';
import { SplitInspector } from './components/SplitInspector';
import { StreamCanvas } from './components/StreamCanvas';
import { ActionPopover } from './components/ActionPopover';
import { FooterBar } from './components/FooterBar';
import { SettingsView } from './components/SettingsView';
import { StatsView } from './components/StatsView';
import { UninstallView } from './components/UninstallView';
import { useAutoUpdate } from './state/useAutoUpdate';

const HEADER_H = 52;
const FOOTER_H = 30;
const ROW_H = 40;
const CALC_H = 72;
const MAX_STAGE_H = 358;
const MIN_PANEL_H = 300;
const CMD_HOLD_DELAY_MS = 150;

export default function App() {
  const [mode, setMode] = createSignal<ViewMode>('root');
  const [animState, setAnimState] = createSignal<'idle' | 'waking' | 'hiding'>('waking');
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

  // Split inspector state (Mode 2)
  const [splitSource, setSplitSource] = createSignal('clipboard');
  const [splitTitle, setSplitTitle] = createSignal('Clipboard History');
  const [splitQuery, setSplitQuery] = createSignal('');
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
    theme: 'system',
    interface_font: 'Avenir Next',
    text_font: 'SF Mono',
    hotkey: 'Option+Space',
    shuangpin_scheme: 'xiaohe',
    retention_days: 30,
    clipboard_enter_action: 'copy',
    config_path: '~/.config/beck/config.toml',
  });
  const [syncStatus, setSyncStatus] = createSignal<SyncStatusSnapshot | null>(null);
  const [recordingHotkey, setRecordingHotkey] = createSignal(false);

  // Local Stats & Wrapped view state
  const [statsYear, setStatsYear] = createSignal<number | null>(new Date().getFullYear());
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
  let wakeAnimTimer: number | undefined;
  let streamStartTs = 0;
  let lastResizedHeight = -1;

  let headerInputEl: HTMLInputElement | undefined;
  let previewScrollEl: HTMLDivElement | undefined;
  let canvasScrollEl: HTMLDivElement | undefined;

  const triggerWakeAnim = () => {
    window.clearTimeout(wakeAnimTimer);
    setAnimState('waking');
    wakeAnimTimer = window.setTimeout(() => {
      if (animState() === 'waking') {
        setAnimState('idle');
      }
    }, 110);
  };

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

  const applyTheme = (pref: string) => {
    const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
    const dark = pref === 'dark' || (pref !== 'light' && prefersDark);
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
    void api.setPanelTheme(dark);
  };

  const applyFonts = (interfaceFont: string, textFont: string) => {
    const quote = (f: string) =>
      f.startsWith('-') || f.includes(',') ? f : `"${f.replace(/"/g, '')}"`;
    const uiStack = `${quote(interfaceFont || 'Avenir Next')}, "PingFang SC", -apple-system, BlinkMacSystemFont, sans-serif`;
    const textStack = `${quote(textFont || 'SF Mono')}, "PingFang SC", ui-monospace, Menlo, monospace`;
    document.documentElement.style.setProperty('--font-ui', uiStack);
    document.documentElement.style.setProperty('--font-text', textStack);
  };

  // Compute exact dynamic panel height anchored from top 22% (Section 5.2)
  const desiredHeight = createMemo(() => {
    if (
      mode() === 'split' ||
      mode() === 'canvas' ||
      mode() === 'settings' ||
      mode() === 'stats' ||
      mode() === 'uninstall'
    ) {
      return HEADER_H + MAX_STAGE_H + FOOTER_H;
    }
    const rows =
      rootItems().length > 0
        ? Math.min(rootItems().length, 8)
        : fallbackRows().length;
    const calcH = calc() ? CALC_H : 0;
    const stageH = Math.min(MAX_STAGE_H, 12 + calcH + rows * ROW_H);
    const minH = popoverOpen() ? Math.max(MIN_PANEL_H, 320) : MIN_PANEL_H;
    return Math.max(minH, HEADER_H + stageH + FOOTER_H);
  });

  createEffect(() => {
    const h = desiredHeight();
    if (h === lastResizedHeight) return;
    lastResizedHeight = h;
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
  const runSplitQuery = async (source: string, q: string, preserveSelection = false) => {
    const seq = ++splitQuerySeq;
    const prevIdx = splitIdx();
    try {
      const items = await api.querySplitItems(source, q);
      if (seq !== splitQuerySeq) return;
      setSplitItems(items);
      const nextIdx =
        preserveSelection && items.length > 0
          ? Math.min(prevIdx, items.length - 1)
          : 0;
      setSplitIdx(nextIdx);
      if (items[nextIdx]) {
        const prev = await api.getSplitPreview(source, items[nextIdx].id);
        if (seq === splitQuerySeq) setSplitPreview(prev);
      } else {
        setSplitPreview(null);
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  // Fetch preview whenever split selection index changes
  createEffect(() => {
    if (mode() !== 'split') return;
    const items = splitItems();
    const idx = splitIdx();
    const item = items[idx];
    if (!item) {
      setSplitPreview(null);
      return;
    }
    const src = splitSource();
    void api.getSplitPreview(src, item.id).then((prev) => {
      if (splitItems()[splitIdx()]?.id === item.id) {
        setSplitPreview(prev);
      }
    });
  });

  const hideWithFade = () => {
    clearCmdHold();
    setAnimState('hiding');
    window.setTimeout(() => {
      void api.panelHide();
      setAnimState('idle');
    }, 60);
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
        setSavedRootQuery(rootQuery());
        setSplitSource(res.source);
        setSplitTitle(res.title);
        setSplitQuery('');
        setMode('split');
        void runSplitQuery(res.source, '');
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
    const copyOnly =
      source === 'clipboard'
        ? settings().clipboard_enter_action !== 'paste'
        : secondary;
    try {
      await api.executeSplitItem(source, item.id, copyOnly);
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
  const loadUninstallPlan = async (appId: string) => {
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

  const runUninstallSearch = async (q: string, focusAppId?: string | null) => {
    try {
      const rows = await api.listUninstallableApps(q);
      setUninstApps(rows);
      let idx = 0;
      if (focusAppId) {
        const clean = focusAppId.replace(/^app:/, '');
        const found = rows.findIndex((r) => r.id === clean);
        if (found >= 0) idx = found;
      }
      setUninstIdx(idx);
      if (rows[idx]) {
        void loadUninstallPlan(rows[idx].id);
      } else {
        setUninstPlan(null);
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const openUninstallView = async (focusAppId: string | null) => {
    setSavedRootQuery(rootQuery());
    setPopoverOpen(false);
    setUninstQuery('');
    setUninstConfirmArmed(false);
    setMode('uninstall');
    await runUninstallSearch('', focusAppId);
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
      await runUninstallSearch(uninstQuery());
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
      showFeedback(`Exported JSON & copied path: ${path.split('/').pop()}`);
    } catch (err) {
      showFeedback(String(err), true);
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

  const openSettingsView = async () => {
    try {
      const [snap, sync] = await Promise.all([api.getSettings(), api.getSyncStatus()]);
      setSettings(snap);
      setSyncStatus(sync);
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
      showFeedback('Sync settings saved');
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
      if (patch.theme) {
        applyTheme(next.theme);
        showFeedback(`Appearance: ${next.theme}`);
      } else if (patch.interface_font) {
        applyFonts(next.interface_font, next.text_font);
        showFeedback(`Interface font: ${next.interface_font}`);
      } else if (patch.text_font) {
        applyFonts(next.interface_font, next.text_font);
        showFeedback(`Text font: ${next.text_font}`);
      } else if (patch.hotkey) {
        showFeedback(`Hotkey updated: ${next.hotkey}`);
      } else if (patch.shuangpin_scheme) {
        showFeedback(`Shuangpin: ${next.shuangpin_scheme}`);
      } else if (patch.retention_days) {
        showFeedback(`Retention: ${next.retention_days}d`);
      } else if (patch.clipboard_enter_action) {
        showFeedback(
          `Clipboard ↵: ${next.clipboard_enter_action === 'paste' ? 'Paste' : 'Copy'}`,
        );
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const exitSubViewToRoot = () => {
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
      showFeedback('Stream cancelled');
      return;
    }
    // 2b. Armed destructive Trash confirmation in Uninstall -> disarm safely first
    if (mode() === 'uninstall' && uninstConfirmArmed()) {
      setUninstConfirmArmed(false);
      showFeedback('Trash confirmation cancelled');
      return;
    }
    // 3. In sub-view (split / canvas / slots / settings / stats / uninstall) -> return to root preserving prior query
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
    hideWithFade();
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
      hideWithFade();
      return;
    }

    // ⌘, toggles inline Settings view directly
    if (e.metaKey && e.key === ',') {
      e.preventDefault();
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
      if (curItem && splitSource() === 'clipboard') {
        if (e.metaKey && !e.shiftKey && e.key.toLowerCase() === 'p') {
          e.preventDefault();
          void runDirectSecondaryAction('clipboard', curItem.id, 'toggle_pin');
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
        void loadUninstallPlan(rows[next].id);
      } else if (isUp && rows.length > 0) {
        e.preventDefault();
        const next = (uninstIdx() - 1 + rows.length) % rows.length;
        setUninstIdx(next);
        void loadUninstallPlan(rows[next].id);
      } else if (e.key === 'Enter' && e.metaKey) {
        e.preventDefault();
        void handleUninstallConfirm();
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
      if (popoverOpen()) return;
      if (mode() === 'slots') {
        setSlotFocusTick((t) => t + 1);
      } else if (mode() !== 'settings' && mode() !== 'stats') {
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
      themePref = payload.theme;
      applyTheme(payload.theme);
      applyFonts(payload.interface_font, payload.text_font);
      setSettings((prev) => ({
        ...prev,
        theme: payload.theme,
        interface_font: payload.interface_font,
        text_font: payload.text_font,
        clipboard_enter_action: payload.clipboard_enter_action,
      }));
      setFrontmostApp(payload.frontmost_app);
      setSelectionChars(payload.selection_chars);
      clearCmdHold();
      triggerWakeAnim();

      // Preserve the exact active window/view when beck was dismissed by clicking another app
      if (payload.preserve_state) {
        const h = desiredHeight();
        lastResizedHeight = h;
        void api.panelResize(h);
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
            } else if (mode() !== 'settings' && mode() !== 'stats') {
              headerInputEl?.focus();
            }
          };
          queueMicrotask(focusCurrent);
          requestAnimationFrame(focusCurrent);
        });
        return;
      }

      setPopoverOpen(false);
      setUninstConfirmArmed(false);
      setMode('root');

      // Combine wake prebuffer + any characters buffered in the few ms before WebView ready
      void api.panelReadyFlush().then((extra) => {
        const initial = `${payload.prebuffered}${extra}`;
        setRootQuery(initial);
        void runRootQuery(initial);
        const focusAndPlace = () => {
          headerInputEl?.focus();
          headerInputEl?.setSelectionRange(initial.length, initial.length);
        };
        queueMicrotask(focusAndPlace);
        requestAnimationFrame(focusAndPlace);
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
          void runSplitQuery('script', splitQuery(), true);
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

    // Bootstrap initial state
    triggerWakeAnim();
    let shouldRevealPanel = true;
    try {
      const [boot, handoff] = await Promise.all([
        api.getBootstrapState(),
        api.updaterTakeHandoff().catch(() => null),
      ]);
      themePref = boot.theme;
      applyTheme(boot.theme);
      applyFonts(boot.interface_font, boot.text_font);
      setSettings((prev) => ({
        ...prev,
        theme: boot.theme,
        interface_font: boot.interface_font,
        text_font: boot.text_font,
        hotkey: boot.hotkey,
        clipboard_enter_action: boot.clipboard_enter_action,
        config_path: boot.config_path,
      }));
      setFrontmostApp(boot.frontmost_app);
      setSelectionChars(boot.selection_chars);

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
        showFeedback(`Updated to v${handoff.to_version}`);
      } else {
        await runRootQuery('');
      }
      queueMicrotask(() => headerInputEl?.focus());
    } catch {
      // Allow preview rendering in standalone Vite mode
    } finally {
      if (shouldRevealPanel) {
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
      window.clearTimeout(wakeAnimTimer);
      unWake();
      unCatalog();
      unClipboard();
      unStream();
      unFeedback();
    });
  });

  // Footer dynamic hints strictly matching real keybindings (Section 6.1)
  const footerInfo = createMemo(() => {
    const m = mode();
    if (m === 'split') {
      const count = splitItems().length;
      const isClip = splitSource() === 'clipboard';
      const clipCopy = settings().clipboard_enter_action !== 'paste';
      return {
        summary: `${count} ${count === 1 ? 'item' : 'items'}`,
        primary: count > 0 ? (isClip ? (clipCopy ? 'Copy' : 'Paste') : 'Insert') : 'Back',
        primaryKeycap: count > 0 ? '↵' : '⎋',
        secondary: count > 0 && !isClip ? 'Copy Only' : null,
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }
    if (m === 'canvas') {
      const chars = canvasContent().length;
      const secs = (canvasElapsedMs() / 1000).toFixed(1);
      const summary = `${canvasProvider()} · ${chars} chars · ${secs}s`;
      if (canvasStreaming()) {
        return {
          summary,
          primary: 'Stop',
          primaryKeycap: '⎋',
          secondary: null,
          secondaryKeycap: '⌘↵',
          danger: false,
        };
      }
      if (canvasFollowup().trim().length > 0) {
        return {
          summary,
          primary: 'Send',
          primaryKeycap: '↵',
          secondary: canvasContent().length > 0 ? 'Replace Selection' : null,
          secondaryKeycap: '⌘↵',
          danger: false,
        };
      }
      return {
        summary,
        primary: canvasContent().length > 0 ? 'Copy' : 'Back',
        primaryKeycap: canvasContent().length > 0 ? '↵' : '⎋',
        secondary: canvasContent().length > 0 ? 'Replace Selection' : null,
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }
    if (m === 'settings') {
      return {
        summary: `⌘, or ⎋ to return`,
        primary: 'Back',
        primaryKeycap: '⎋',
        secondary: null,
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }
    if (m === 'stats') {
      return {
        summary: `Stored locally in state.db`,
        primary: 'Back',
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
        summary: `${uninstApps().length} apps · Trash is reversible`,
        primary: uninstConfirmArmed() ? 'Cancel' : 'Back',
        primaryKeycap: '⎋',
        secondary: canTrash
          ? uninstConfirmArmed()
            ? 'Confirm Trash'
            : 'Move to Trash'
          : null,
        secondaryKeycap: '⌘↵',
        danger: true,
      };
    }
    if (m === 'slots') {
      return {
        summary: `⇥ next · ⌫ cancel`,
        primary: 'Run',
        primaryKeycap: '↵',
        secondary: 'Copy',
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }

    // Root mode
    const ctxText = frontmostApp()
      ? selectionChars() > 0
        ? `${frontmostApp()} · ${selectionChars()} chars selected`
        : `${frontmostApp()}`
      : 'beck';
    if (calc() && rootIdx() === 0) {
      return {
        summary: ctxText,
        primary: 'Copy Result',
        primaryKeycap: '↵',
        secondary: 'Inject',
        secondaryKeycap: '⌘↵',
        danger: false,
      };
    }
    if (isPortMode()) {
      const count = rootItems().length;
      return {
        summary: `${count} listening ${count === 1 ? 'port' : 'ports'}`,
        primary: count > 0 ? 'SIGTERM' : 'Clear',
        primaryKeycap: count > 0 ? '↵' : '⎋',
        secondary: count > 0 ? 'SIGKILL' : null,
        secondaryKeycap: '⌘↵',
        danger: true,
      };
    }
    const sel = selectedRootItem();
    if (sel) {
      switch (sel.kind) {
        case 'app':
          return {
            summary: ctxText,
            primary: 'Open',
            primaryKeycap: '↵',
            secondary: 'Reveal',
            secondaryKeycap: '⌘↵',
            danger: false,
          };
        case 'window':
          return {
            summary: ctxText,
            primary: 'Tile',
            primaryKeycap: '↵',
            secondary: null,
            secondaryKeycap: '⌘↵',
            danger: false,
          };
        case 'snippet':
          if (sel.id === 'builtin:snippets') {
            return {
              summary: ctxText,
              primary: 'Open',
              primaryKeycap: '↵',
              secondary: null,
              secondaryKeycap: '⌘↵',
              danger: false,
            };
          }
          return {
            summary: ctxText,
            primary: sel.arg_slots.length > 0 ? 'Fill Args' : 'Insert',
            primaryKeycap: '↵',
            secondary: sel.arg_slots.length > 0 ? null : 'Copy',
            secondaryKeycap: '⌘↵',
            danger: false,
          };
        case 'quicklink':
          return {
            summary: ctxText,
            primary: sel.arg_slots.length > 0 ? 'Fill Args' : 'Open URL',
            primaryKeycap: '↵',
            secondary: sel.arg_slots.length > 0 ? null : 'Copy URL',
            secondaryKeycap: '⌘↵',
            danger: false,
          };
        case 'clipboard':
          return {
            summary: ctxText,
            primary: 'Open',
            primaryKeycap: '↵',
            secondary: null,
            secondaryKeycap: '⌘↵',
            danger: false,
          };
        default:
          return {
            summary: ctxText,
            primary: 'Run',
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
        primary: fb.kind === 'web' ? 'Search Web' : 'Ask AI',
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
    if (m === 'uninstall') {
      void handleUninstallConfirm();
    } else if (m === 'canvas' && !canvasStreaming() && canvasContent().length > 0) {
      void api.streamFinishAction(canvasContent(), true);
    } else if (m === 'slots') {
      void submitSlots(true);
    } else if (m === 'split' && splitSource() !== 'clipboard' && splitItems().length > 0) {
      void executeSplitAt(splitIdx(), true);
    } else if (m === 'root' && totalRootCount() > 0) {
      void executeRootAt(rootIdx(), true);
    }
  };

  return (
    <main
      class="panel-shell"
      classList={{
        waking: animState() === 'waking',
        hiding: animState() === 'hiding',
      }}
      onAnimationEnd={() => {
        if (animState() === 'waking') setAnimState('idle');
      }}
    >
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
            void runSplitQuery(splitSource(), val);
          } else if (mode() === 'uninstall') {
            setUninstQuery(val);
            void runUninstallSearch(val);
          } else {
            setRootQuery(val);
            void runRootQuery(val);
          }
        }}
        onBack={() => void handleEsc()}
        splitTitle={splitTitle()}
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
            updateStatus={updater.status()}
            onUpdate={(patch) => void handleSettingsUpdate(patch)}
            onUpdateSync={(patch) => void handleSyncConfigUpdate(patch)}
            onSaveS3Credentials={(ak, sk) => handleSaveS3Credentials(ak, sk)}
            onSetupPassphrase={(pass) => handleSetupPassphrase(pass)}
            onTriggerSync={() => void handleTriggerSync()}
            onOpenConfigFile={() => void api.openConfigFile()}
            onCopyConfigPath={() => {
              void api
                .copyTextSilent(settings().config_path)
                .then(() => showFeedback('Copied config path'))
                .catch((err) => showFeedback(String(err), true));
            }}
            onCheckUpdates={() => void updater.checkNow()}
            onTriggerUpdate={() => void updater.triggerUpdate()}
            onRecordingChange={setRecordingHotkey}
          />
        </Show>

        <Show when={mode() === 'stats'}>
          <StatsView
            report={statsReport()}
            selectedYear={statsYear()}
            onYearChange={(yr) => void openStatsView(yr)}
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
              if (row) void loadUninstallPlan(row.id);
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
        feedback={feedback()}
        primaryLabel={footerInfo().primary}
        primaryKeycap={footerInfo().primaryKeycap}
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
