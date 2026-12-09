import { Show, createEffect, createSignal, onCleanup } from 'solid-js';
import { renderMarkdownHtml } from '../lib/markdown';
import { createScrollIndicator } from '../lib/ui';
import { t } from '../lib/i18n';
import { ArrowDownIcon } from './Icons';

interface StreamCanvasProps {
  content: string;
  isStreaming: boolean;
  errorMessage: string | null;
  onRetry?: () => void;
  onOpenSettings?: () => void;
  scrollRef: (el: HTMLDivElement) => void;
}

export function StreamCanvas(props: StreamCanvasProps) {
  let containerEl: HTMLDivElement | undefined;
  const [autoScrollLocked, setAutoScrollLocked] = createSignal(true);
  const scrollInd = createScrollIndicator();

  const handleScroll = () => {
    if (!containerEl) return;
    scrollInd.onScroll(containerEl);
    const distanceFromBottom =
      containerEl.scrollHeight - containerEl.scrollTop - containerEl.clientHeight;
    // Smart Auto-Scroll (Section 6.3): unlock if user scrolls up; re-lock only at bottom
    setAutoScrollLocked(distanceFromBottom <= 14);
  };

  const jumpToBottom = () => {
    if (!containerEl) return;
    setAutoScrollLocked(true);
    containerEl.scrollTop = containerEl.scrollHeight;
  };

  createEffect(() => {
    // Track reactive content length changes
    void props.content.length;
    if (props.isStreaming && autoScrollLocked() && containerEl) {
      containerEl.scrollTop = containerEl.scrollHeight;
    }
  });

  createEffect(() => {
    if (props.isStreaming && props.content.length === 0) {
      setAutoScrollLocked(true);
    }
  });

  onCleanup(() => scrollInd.dispose());

  return (
    <div class="stream-canvas-shell">
      <div
        ref={(el) => {
          containerEl = el;
          props.scrollRef(el);
        }}
        class="stream-canvas scroll-area selectable-preview"
        onScroll={handleScroll}
      >
        <Show when={props.errorMessage}>
          {(err) => (
            <div class="inline-error-banner">
              <div>{err()}</div>
              <div class="inline-error-actions">
                <span class="inline-error-hint">
                  {t().stream.errorHint}
                </span>
                <div class="inline-error-btns">
                  <button
                    type="button"
                    class="settings-action-btn"
                    tabIndex={-1}
                    onClick={() => props.onRetry?.()}
                  >
                    {t().stream.retryBtn}
                  </button>
                  <button
                    type="button"
                    class="settings-action-btn"
                    tabIndex={-1}
                    onClick={() => props.onOpenSettings?.()}
                  >
                    {t().stream.settingsBtn}
                  </button>
                </div>
              </div>
            </div>
          )}
        </Show>

        <Show when={props.isStreaming && props.content.length === 0 && !props.errorMessage}>
          <div class="stream-waiting-hint">{t().stream.waiting}</div>
        </Show>

        <Show when={props.content.length > 0}>
          <div
            class="markdown-body"
            innerHTML={renderMarkdownHtml(props.content, props.isStreaming)}
          />
        </Show>
      </div>

      <Show when={props.isStreaming && !autoScrollLocked() && props.content.length > 0}>
        <button
          type="button"
          class="stream-jump-btn"
          tabIndex={-1}
          onClick={jumpToBottom}
        >
          <ArrowDownIcon />
          <span>{t().stream.latest}</span>
        </button>
      </Show>
    </div>
  );
}
