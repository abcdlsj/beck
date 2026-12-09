import { Show, Switch, Match } from 'solid-js';
import type { UpdateStatus } from '../types/ipc';
import { t } from '../lib/i18n';
import { AlertCircleIcon, ArrowDownIcon, ArrowUpIcon, RefreshIcon } from './Icons';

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
    const dict = t().updatePill;
    switch (s.state) {
      case 'downloading': {
        const pct = Math.max(0, Math.min(99, s.progress || 0));
        return {
          icon: 'down' as const,
          text: `${pct}%`,
          title: dict.downloading(versionLabel, pct),
        };
      }
      case 'verifying':
        return {
          icon: 'down' as const,
          text: '99%',
          title: dict.verifying(versionLabel),
        };
      case 'ready_to_restart':
        return {
          icon: 'refresh' as const,
          text: versionLabel,
          title: dict.ready(versionLabel),
        };
      case 'flushing':
      case 'installing':
        return {
          icon: 'spin' as const,
          text: '…',
          title: dict.installing(versionLabel),
        };
      case 'error':
        return {
          icon: 'error' as const,
          text: versionLabel,
          title: dict.error(s.error),
        };
      default:
        return {
          icon: 'up' as const,
          text: versionLabel,
          title: s.can_apply
            ? dict.availableApply(versionLabel)
            : dict.availableWeb(versionLabel),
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
        <Switch>
          <Match when={presentation().icon === 'down'}>
            <ArrowDownIcon />
          </Match>
          <Match when={presentation().icon === 'refresh'}>
            <RefreshIcon />
          </Match>
          <Match when={presentation().icon === 'spin'}>
            <RefreshIcon class="update-pill-spin" />
          </Match>
          <Match when={presentation().icon === 'error'}>
            <AlertCircleIcon />
          </Match>
          <Match when={presentation().icon === 'up'}>
            <ArrowUpIcon />
          </Match>
        </Switch>
        <span>{presentation().text}</span>
      </button>
    </Show>
  );
}
