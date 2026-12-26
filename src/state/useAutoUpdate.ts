import { createMemo, createSignal, onCleanup, onMount } from 'solid-js';
import { api, onUpdaterStatus } from '../lib/tauri';
import type { UpdateStatus } from '../types/ipc';

const SMART_AUTO_RESTART_WINDOW_MS = 8_000;
const RECENT_INPUT_GUARD_MS = 2_000;

const INITIAL_STATUS: UpdateStatus = {
  current: '',
  available: false,
  state: 'idle',
  progress: 0,
  can_apply: false,
};

export interface UseAutoUpdateOptions {
  /** Returns a human-readable reason when automatic restart should pause at "↻ vX.Y.Z". */
  getBlockingReason?: () => string | null;
  /** Captures ephemeral UI state to persist into `update-handoff.json`. */
  captureAppState: () => Record<string, unknown>;
  /** Surface subtle footer feedback on errors or deferred restarts. */
  onFeedback?: (message: string, isError?: boolean) => void;
}

export function useAutoUpdate(options: UseAutoUpdateOptions) {
  const [status, setStatus] = createSignal<UpdateStatus>(INITIAL_STATUS);
  const [flushing, setFlushing] = createSignal(false);

  let clickedAt: number | null = null;
  // The download command replies with the status from when it started, and
  // progress events can arrive before that reply. Applying it after them would
  // pull the pill back to 0% (or back to "downloading" after it finished).
  let statusEvents = 0;
  let lastInputAt = 0;
  let committing = false;
  let lastErr: string | undefined;

  const commitRestart = async () => {
    if (committing) return;
    committing = true;
    setFlushing(true);
    try {
      const snapshot = options.captureAppState();
      await api.updaterCommitRestart(snapshot);
    } catch (err) {
      committing = false;
      setFlushing(false);
      options.onFeedback?.(`Update restart failed: ${String(err)}`, true);
    }
  };

  onMount(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    // Track recent keystrokes so a slow download never rips focus away mid-query.
    const markInput = () => {
      lastInputAt = Date.now();
    };
    window.addEventListener('keydown', markInput, true);

    const handleUpdate = (next: UpdateStatus) => {
      if (!active) return;
      statusEvents += 1;
      setStatus(next);

      if (next.state === 'error' && next.error && next.error !== lastErr) {
        lastErr = next.error;
        options.onFeedback?.(`Update failed: ${next.error}`, true);
      } else if (next.state !== 'error') {
        lastErr = undefined;
      }

      if (next.state === 'ready_to_restart' && !committing) {
        const withinWindow =
          clickedAt !== null && Date.now() - clickedAt <= SMART_AUTO_RESTART_WINDOW_MS;
        const recentlyTyped = Date.now() - lastInputAt < RECENT_INPUT_GUARD_MS;
        const blocking = options.getBlockingReason?.() ?? null;

        if (withinWindow && !recentlyTyped && !blocking) {
          clickedAt = null;
          void commitRestart();
        }
      }
    };

    void api
      .updaterGetStatus()
      .then(handleUpdate)
      .catch(() => {});

    void onUpdaterStatus(handleUpdate)
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => {});

    onCleanup(() => {
      active = false;
      window.removeEventListener('keydown', markInput, true);
      unlisten?.();
    });
  });

  const triggerUpdate = async () => {
    const cur = status();
    if (
      flushing() ||
      cur.state === 'downloading' ||
      cur.state === 'verifying' ||
      cur.state === 'installing'
    ) {
      return;
    }

    if (cur.state === 'ready_to_restart') {
      const blocking = options.getBlockingReason?.() ?? null;
      if (blocking) {
        options.onFeedback?.(`Waiting before restart: ${blocking}`);
        return;
      }
      await commitRestart();
      return;
    }

    if (!cur.available) return;

    if (!cur.can_apply) {
      if (cur.release_url) {
        try {
          await api.openExternalUrl(cur.release_url);
        } catch (err) {
          options.onFeedback?.(`Failed to open release page: ${String(err)}`, true);
        }
      }
      return;
    }

    clickedAt = Date.now();
    try {
      const events = statusEvents;
      const next = await api.updaterDownloadUpdate();
      if (statusEvents === events) setStatus(next);
    } catch (err) {
      clickedAt = null;
      options.onFeedback?.(`Update failed: ${String(err)}`, true);
    }
  };

  const checkNow = async () => {
    try {
      const next = await api.updaterCheckNow();
      setStatus(next);
      if (next.error) {
        options.onFeedback?.(`Update check failed: ${next.error}`, true);
      } else if (next.available && next.latest) {
        options.onFeedback?.(`Update v${next.latest} available`);
      } else {
        options.onFeedback?.(`Beck v${next.current} is up to date`);
      }
    } catch (err) {
      options.onFeedback?.(`Couldn't check for updates: ${String(err)}`, true);
    }
  };

  const effectiveStatus = createMemo<UpdateStatus>(() =>
    flushing() ? { ...status(), state: 'flushing' } : status(),
  );

  return {
    status: effectiveStatus,
    triggerUpdate,
    checkNow,
  };
}
