import {
  Show,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
} from 'solid-js';
import { api, onCatalogUpdated, onFeedback, onStream, onWake } from './lib/tauri';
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

const HEADER_H = 52;
const FOOTER_H = 30;
const ROW_H = 40;
const CALC_H = 72;
const MAX_STAGE_H = 358;
const MIN_PANEL_H = 300;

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

  // Inline settings state
  const [settings, setSettings] = createSignal<SettingsSnapshot>({
    theme: 'system',
    interface_font: 'Avenir Next',
    text_font: 'SF Mono',
    hotkey: 'Option+Space',
    shuangpin_scheme: 'xiaohe',
    retention_days: 30,
    config_path: '~/.config/beck/config.toml',
  });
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
  const [feedback, setFeedback] = createSignal<{ message: string; isError: boolean } | null>(
    null,
  );
  let feedbackTimer: number | undefined;
  let elapsedInterval: number | undefined;
  let streamStartTs = 0;

  let headerInputEl: HTMLInputElement | undefined;
  let previewScrollEl: HTMLDivElement | undefined;
  let canvasScrollEl: HTMLDivElement | undefined;

  const showFeedback = (message: string, isError = false) => {
    setFeedback({ message, isError });
    window.clearTimeout(feedbackTimer);
    feedbackTimer = window.setTimeout(() => setFeedback(null), 2000);
  };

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
    void api.panelResize(h);
  });

  // Query root catalog on every keystroke (<2ms backend)
  let rootQuerySeq = 0;
  const runRootQuery = async (q: string) => {
    const seq = ++rootQuerySeq;
    try {
      const res = await api.queryRoot(q);
      if (seq !== rootQuerySeq) return;
      setCalc(res.calc);
      setRootItems(res.items);
      setFallbackRows(res.fallback_rows);
      setIsPortMode(res.is_port_mode);
      setRootIdx(0);
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  // Query split items (clipboard / snippets / script)
  let splitQuerySeq = 0;
  const runSplitQuery = async (source: string, q: string) => {
    const seq = ++splitQuerySeq;
    try {
      const items = await api.querySplitItems(source, q);
      if (seq !== splitQuerySeq) return;
      setSplitItems(items);
      setSplitIdx(0);
      if (items.length > 0) {
        const prev = await api.getSplitPreview(source, items[0].id);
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
          void runRootQuery(rootQuery());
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

  const executeSplitAt = async (idx: number, copyOnly: boolean) => {
    const item = splitItems()[idx];
    if (!item) return;
    try {
      await api.executeSplitItem(splitSource(), item.id, copyOnly);
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const openActionPopover = async () => {
    if (
      mode() === 'canvas' ||
      mode() === 'slots' ||
      mode() === 'settings' ||
      mode() === 'stats' ||
      mode() === 'uninstall'
    )
      return;
    let source = 'root';
    let itemId = '';
    if (mode() === 'split') {
      source = splitSource();
      itemId = splitItems()[splitIdx()]?.id ?? '';
    } else {
      const curCalc = calc();
      const idx = rootIdx();
      if (curCalc && idx === 0) return;
      itemId = rootItems()[curCalc ? idx - 1 : idx]?.id ?? '';
    }
    if (!itemId) return;
    const actions = await api.getSecondaryActions(source, itemId);
    if (actions.length === 0) return;
    setPopoverActions(actions);
    setPopoverOpen(true);
  };

  const handleSecondaryAction = async (act: SecondaryAction, extra?: string) => {
    setPopoverOpen(false);
    const source = mode() === 'split' ? splitSource() : 'root';
    let itemId = '';
    if (mode() === 'split') {
      itemId = splitItems()[splitIdx()]?.id ?? '';
    } else {
      const curCalc = calc();
      itemId = rootItems()[curCalc ? rootIdx() - 1 : rootIdx()]?.id ?? '';
    }
    if (!itemId) return;
    if (act.id === 'uninstall_app') {
      void openUninstallView(itemId);
      return;
    }
    try {
      const msg = await api.executeSecondaryAction(source, itemId, act.id, extra);
      showFeedback(msg);
      if (mode() === 'split') {
        void runSplitQuery(splitSource(), splitQuery());
      } else {
        void runRootQuery(rootQuery());
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
    queueMicrotask(() => headerInputEl?.focus());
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

  const openSettingsView = async () => {
    try {
      const snap = await api.getSettings();
      setSettings(snap);
    } catch {
      // keep current state
    }
    setSavedRootQuery(rootQuery());
    setPopoverOpen(false);
    setMode('settings');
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
      }
    } catch (err) {
      showFeedback(String(err), true);
    }
  };

  const exitSubViewToRoot = () => {
    const prevQuery = savedRootQuery();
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
    // 3. In sub-view (split / canvas / slots) -> return to root preserving prior query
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

  const handleGlobalKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Meta') {
      setCmdHeld(true);
      return;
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
    if (mode() === 'root' && e.metaKey && e.key >= '1' && e.key <= '8') {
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
      if (e.metaKey && e.key === 'Backspace') {
        const curCalc = calc();
        const item = rootItems()[curCalc ? rootIdx() - 1 : rootIdx()];
        if (item?.kind === 'app') {
          e.preventDefault();
          void openUninstallView(item.id);
          return;
        }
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
      const count = splitItems().length;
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
      setCmdHeld(false);
    }
  };

  onMount(async () => {
    // Hard anti-WebView lock: disable browser default context menu
    const preventContext = (e: MouseEvent) => e.preventDefault();
    const clearMeta = () => setCmdHeld(false);
    const focusInputNow = () => {
      if (!popoverOpen() && mode() !== 'slots') {
        headerInputEl?.focus();
      }
    };
    window.addEventListener('contextmenu', preventContext);
    window.addEventListener('keydown', handleGlobalKeyDown);
    window.addEventListener('keyup', handleGlobalKeyUp);
    window.addEventListener('blur', clearMeta);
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
      setFrontmostApp(payload.frontmost_app);
      setSelectionChars(payload.selection_chars);
      setAnimState('waking');

      // Preserve the exact active window/view when beck was dismissed by clicking another app
      if (payload.preserve_state) {
        void api.panelResize(desiredHeight());
        void api.panelReadyFlush().then((extra) => {
          const typed = `${payload.prebuffered}${extra}`;
          if (typed && mode() === 'root') {
            const next = rootQuery() + typed;
            setRootQuery(next);
            void runRootQuery(next);
          }
          const focusCurrent = () => {
            if (!popoverOpen() && mode() !== 'slots' && mode() !== 'settings') {
              headerInputEl?.focus();
            }
          };
          queueMicrotask(focusCurrent);
          requestAnimationFrame(focusCurrent);
        });
        return;
      }

      setPopoverOpen(false);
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
        void runRootQuery(rootQuery());
      }
    });

    const unStream = await onStream((ev) => {
      if (ev.type === 'script_item') {
        if (mode() === 'split' && splitSource() === 'script') {
          void runSplitQuery('script', splitQuery());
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
    });

    // Bootstrap initial state
    try {
      const boot = await api.getBootstrapState();
      themePref = boot.theme;
      applyTheme(boot.theme);
      applyFonts(boot.interface_font, boot.text_font);
      setFrontmostApp(boot.frontmost_app);
      setSelectionChars(boot.selection_chars);
      await runRootQuery('');
      queueMicrotask(() => headerInputEl?.focus());
    } catch {
      // Allow preview rendering in standalone Vite mode
    }

    onCleanup(() => {
      window.removeEventListener('contextmenu', preventContext);
      window.removeEventListener('keydown', handleGlobalKeyDown);
      window.removeEventListener('keyup', handleGlobalKeyUp);
      window.removeEventListener('blur', clearMeta);
      window.removeEventListener('focus', focusInputNow);
      mediaQuery.removeEventListener('change', onThemeMedia);
      window.clearInterval(elapsedInterval);
      window.clearTimeout(feedbackTimer);
      unWake();
      unCatalog();
      unStream();
      unFeedback();
    });
  });

  // Footer dynamic hints strictly following Section 6.1 table
  const footerInfo = createMemo(() => {
    const m = mode();
    if (m === 'split') {
      return {
        summary: `${splitItems().length} items`,
        primary: 'Paste',
        secondary: 'Copy Only',
        danger: false,
      };
    }
    if (m === 'canvas') {
      const chars = canvasContent().length;
      const secs = (canvasElapsedMs() / 1000).toFixed(1);
      return {
        summary: `${canvasProvider()} · ${chars} chars · ${secs}s`,
        primary: canvasStreaming() ? 'Streaming…' : 'Copy',
        secondary: canvasStreaming() ? null : 'Replace Selection',
        danger: false,
      };
    }
    if (m === 'settings') {
      return {
        summary: `⌘, or Esc to return`,
        primary: 'Back',
        secondary: null,
        danger: false,
      };
    }
    if (m === 'stats') {
      return {
        summary: `Esc to return · stored locally in state.db`,
        primary: 'Back',
        secondary: null,
        danger: false,
      };
    }
    if (m === 'uninstall') {
      return {
        summary: `${uninstApps().length} apps · Trash is reversible`,
        primary: 'Select',
        secondary: uninstConfirmArmed() ? 'Confirm Trash' : 'Move to Trash',
        danger: true,
      };
    }
    if (m === 'slots') {
      return {
        summary: `Tab to cycle · ⌫ to cancel`,
        primary: 'Run',
        secondary: 'Copy',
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
      return { summary: ctxText, primary: 'Copy Result', secondary: 'Inject', danger: false };
    }
    if (isPortMode()) {
      return {
        summary: `${rootItems().length} listening ports`,
        primary: 'SIGTERM',
        secondary: 'SIGKILL',
        danger: true,
      };
    }
    const sel = rootItems()[calc() ? rootIdx() - 1 : rootIdx()];
    if (sel?.kind === 'app') {
      return { summary: ctxText, primary: 'Open', secondary: 'Reveal', danger: false };
    }
    return { summary: ctxText, primary: 'Run', secondary: null, danger: false };
  });

  return (
    <main
      class="panel-shell"
      classList={{
        waking: animState() === 'waking',
        hiding: animState() === 'hiding',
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
        onSlotFocus={setFocusedSlotIdx}
        onSlotChange={(name, val) =>
          setSlotValues((prev) => ({ ...prev, [name]: val }))
        }
        onSlotExitBack={exitSubViewToRoot}
        onSlotSubmit={async (secondary) => {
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
        }}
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
            selectedIndex={rootIdx()}
            cmdHeld={cmdHeld()}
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
            onExecute={(idx, copyOnly) => void executeSplitAt(idx, copyOnly)}
            previewScrollRef={(el) => {
              previewScrollEl = el;
            }}
          />
        </Show>

        <Show when={mode() === 'settings'}>
          <SettingsView
            settings={settings()}
            onUpdate={(patch) => void handleSettingsUpdate(patch)}
            onOpenConfigFile={() => void api.openConfigFile()}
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
        secondaryLabel={footerInfo().secondary}
        secondaryDanger={footerInfo().danger}
        showRetry={mode() === 'canvas' && !canvasStreaming()}
      />

      <ActionPopover
        open={popoverOpen()}
        actions={popoverActions()}
        onExecute={(act, extra) => void handleSecondaryAction(act, extra)}
        onClose={() => {
          setPopoverOpen(false);
          queueMicrotask(() => headerInputEl?.focus());
        }}
      />
    </main>
  );
}
