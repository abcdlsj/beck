import { Show } from 'solid-js';
import type { UpdateStatus } from '../types/ipc';

interface UpdatePillProps {
  status: UpdateStatus;
  onActivate: () => void;
  compact?: boolean;
}

/**
 * Ultra-minimal, zero-interruption update pill.
 * Completely hidden when idle or checking; shows compact progress while
 * downloading, a calm restart cue if deferred, or one-click trigger when ready.
 */
export function UpdatePill(props: UpdatePillProps) {
  const isVisible = () => {
    const s = props.status;
    return (
      s.available ||
      s.state === 'downloading' ||
      s.state === 'verifying' ||
      s.state === 'ready_to_restart' ||
      s.state === 'flushing' ||
      s.state === 'installing'
    );
  };

  const isBusy = () => {
    const st = props.status.state;
    return (
      st === 'downloading' ||
      st === 'verifying' ||
      st === 'flushing' ||
      st === 'installing'
    );
  };

  const presentation = () => {
    const s = props.status;
    const versionLabel = s.latest ?? '';
    switch (s.state) {
      case 'downloading': {
        const pct = Math.max(0, Math.min(99, s.progress || 0));
        return {
          label: `↓ ${pct}%`,
          title: `Downloading v${versionLabel} (${pct}%)`,
        };
      }
      case 'verifying':
        return {
          label: '↓ 99%',
          title: `Verifying signature for v${versionLabel}…`,
        };
      case 'ready_to_restart':
        return {
          label: `↻ ${versionLabel}`,
          title: `v${versionLabel} ready — click to save & restart cleanly`,
        };
      case 'flushing':
      case 'installing':
        return {
          label: '↻ …',
          title: `Saving state & restarting into v${versionLabel}…`,
        };
      case 'error':
        return {
          label: `↑ ${versionLabel} !`,
          title: s.error
            ? `Update failed: ${s.error} — click to retry`
            : 'Update failed — click to retry',
        };
      default:
        return {
          label: `↑ ${versionLabel}`,
          title: s.can_apply
            ? `Update to v${versionLabel} — click to download & restart`
            : `v${versionLabel} available — click to open GitHub release`,
        };
    }
  };

  return (
    <Show when={isVisible()}>
      <button
        type="button"
        class="update-pill tabular"
        classList={{
          'update-pill--compact': !!props.compact,
          'update-pill--busy': isBusy(),
          'update-pill--ready': props.status.state === 'ready_to_restart',
          'update-pill--error': props.status.state === 'error',
        }}
        tabIndex={-1}
        disabled={isBusy()}
        aria-busy={isBusy() || undefined}
        aria-label={presentation().title}
        title={presentation().title}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => props.onActivate()}
      >
        {presentation().label}
      </button>
    </Show>
  );
}
