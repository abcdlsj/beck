import { Show } from 'solid-js';
import type { UpdateStatus, ViewMode } from '../types/ipc';
import { t } from '../lib/i18n';
import { UpdatePill } from './UpdatePill';

interface FooterBarProps {
  mode: ViewMode;
  contextSummary: string;
  summaryDanger?: boolean;
  feedback: { message: string; isError: boolean; seq: number } | null;
  primaryLabel: string | null;
  primaryKeycap?: string;
  primaryDanger?: boolean;
  secondaryLabel: string | null;
  secondaryKeycap?: string;
  secondaryDanger: boolean;
  showRetry: boolean;
  canShowActions: boolean;
  updateStatus?: UpdateStatus;
  onPrimary?: () => void;
  onSecondary?: () => void;
  onRetry?: () => void;
  onToggleActions?: () => void;
  onTriggerUpdate?: () => void;
}

export function FooterBar(props: FooterBarProps) {
  return (
    <footer class="footer-bar">
      <div
        class="footer-left tabular"
        classList={{
          feedback: !!props.feedback && !props.feedback.isError,
          error: (!!props.feedback && props.feedback.isError) || (!props.feedback && !!props.summaryDanger),
        }}
      >
        <Show when={props.feedback}>
          {(fb) => (
            <span class="footer-feedback-text" data-seq={fb().seq}>
              <Show when={fb().isError}>
                <span class="status-dot danger" />
              </Show>
              <span>{fb().message}</span>
            </span>
          )}
        </Show>
        <Show when={!props.feedback}>
          <span class="footer-feedback-text">
            <Show when={props.summaryDanger}>
              <span class="status-dot danger" />
            </Show>
            <span>{props.contextSummary}</span>
          </span>
        </Show>
      </div>

      <div class="footer-right">
        <Show when={props.updateStatus}>
          {(upd) => (
            <UpdatePill
              status={upd()}
              onActivate={() => props.onTriggerUpdate?.()}
              compact
            />
          )}
        </Show>

        <Show when={props.showRetry}>
          <button
            type="button"
            class="footer-hint footer-hint-btn"
            tabIndex={-1}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => props.onRetry?.()}
          >
            <span>{t().common.retry}</span>
            <span class="keycap">⌘R</span>
          </button>
        </Show>

        <Show when={props.primaryLabel}>
          {(label) => (
            <button
              type="button"
              class="footer-hint footer-hint-btn"
              classList={{ danger: !!props.primaryDanger }}
              tabIndex={-1}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => props.onPrimary?.()}
            >
              <span>{label()}</span>
              <span class="keycap">{props.primaryKeycap ?? '↵'}</span>
            </button>
          )}
        </Show>

        <Show when={props.secondaryLabel}>
          {(label) => (
            <button
              type="button"
              class="footer-hint footer-hint-btn"
              classList={{ danger: props.secondaryDanger }}
              tabIndex={-1}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => props.onSecondary?.()}
            >
              <span>{label()}</span>
              <span class="keycap">{props.secondaryKeycap ?? '⌘↵'}</span>
            </button>
          )}
        </Show>

        <Show when={props.canShowActions}>
          <button
            type="button"
            class="footer-hint footer-hint-btn"
            data-popover-trigger="true"
            tabIndex={-1}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => props.onToggleActions?.()}
          >
            <span>{t().common.actions}</span>
            <span class="keycap">⌘K</span>
          </button>
        </Show>
      </div>
    </footer>
  );
}
