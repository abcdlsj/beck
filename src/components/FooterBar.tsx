import { Show } from 'solid-js';
import type { ViewMode } from '../types/ipc';

interface FooterBarProps {
  mode: ViewMode;
  contextSummary: string;
  feedback: { message: string; isError: boolean } | null;
  primaryLabel: string;
  secondaryLabel: string | null;
  secondaryDanger: boolean;
  showRetry: boolean;
}

export function FooterBar(props: FooterBarProps) {
  return (
    <footer class="footer-bar">
      <div
        class="footer-left tabular"
        classList={{
          feedback: !!props.feedback && !props.feedback.isError,
          error: !!props.feedback && props.feedback.isError,
        }}
      >
        <Show when={props.feedback?.isError}>
          <span class="status-dot danger" />
        </Show>
        <span>{props.feedback ? props.feedback.message : props.contextSummary}</span>
      </div>

      <div class="footer-right">
        <Show when={props.showRetry}>
          <span class="footer-hint">
            <span>Retry</span>
            <span class="keycap">⌘R</span>
          </span>
        </Show>
        <span class="footer-hint">
          <span>{props.primaryLabel}</span>
          <span class="keycap">↵</span>
        </span>
        <Show when={props.secondaryLabel}>
          {(label) => (
            <span class="footer-hint" classList={{ danger: props.secondaryDanger }}>
              <span>{label()}</span>
              <span class="keycap">⌘↵</span>
            </span>
          )}
        </Show>
        <Show when={props.mode !== 'canvas' && props.mode !== 'slots' && props.mode !== 'settings' && props.mode !== 'stats' && props.mode !== 'uninstall'}>
          <span class="footer-hint">
            <span>Actions</span>
            <span class="keycap">⌘K</span>
          </span>
        </Show>
      </div>
    </footer>
  );
}
