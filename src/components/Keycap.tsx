import { For, Show, createMemo } from 'solid-js';
import { tokenizeShortcut } from '../lib/hotkey';

interface KeycapProps {
  value: string;
}

export function Keycap(props: KeycapProps) {
  const tokens = createMemo(() => tokenizeShortcut(props.value));

  return (
    <Show
      when={tokens().length > 1}
      fallback={<span class="keycap">{tokens()[0] ?? props.value}</span>}
    >
      <span class="keycap-group">
        <For each={tokens()}>{(tok) => <span class="keycap">{tok}</span>}</For>
      </span>
    </Show>
  );
}
