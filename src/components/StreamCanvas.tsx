import { Show, createEffect, createSignal } from 'solid-js';
import { renderMarkdownHtml } from '../lib/markdown';

interface StreamCanvasProps {
  content: string;
  isStreaming: boolean;
  errorMessage: string | null;
  scrollRef: (el: HTMLDivElement) => void;
}

export function StreamCanvas(props: StreamCanvasProps) {
  let containerEl: HTMLDivElement | undefined;
  const [autoScrollLocked, setAutoScrollLocked] = createSignal(true);

  const handleScroll = () => {
    if (!containerEl) return;
    const distanceFromBottom =
      containerEl.scrollHeight - containerEl.scrollTop - containerEl.clientHeight;
    // Smart Auto-Scroll (Section 6.3): unlock if user scrolls up; re-lock only at bottom
    setAutoScrollLocked(distanceFromBottom <= 14);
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

  return (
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
            <div class="inline-error-hint">
              Press ⌘R to retry / switch fallback model, or ⌘, to open config.toml.
            </div>
          </div>
        )}
      </Show>

      <Show when={props.content.length > 0 || (props.isStreaming && !props.errorMessage)}>
        <div
          class="markdown-body"
          innerHTML={renderMarkdownHtml(props.content, props.isStreaming)}
        />
      </Show>
    </div>
  );
}
