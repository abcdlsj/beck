import { Show, createEffect, createSignal } from 'solid-js';
import type { CatalogKind } from '../types/ipc';

/** Shared app icon renderer with resilient fallback and reactive src reset (for Phase 2 hydration). */
export function AppIconImg(props: {
  src: string;
  kind?: CatalogKind | 'web';
  class?: string;
}) {
  const [failed, setFailed] = createSignal(false);

  createEffect(() => {
    void props.src;
    setFailed(false);
  });

  return (
    <Show when={!failed()} fallback={<KindIcon kind={props.kind ?? 'app'} />}>
      <img
        class={props.class ?? 'row-app-icon'}
        src={props.src}
        alt=""
        draggable={false}
        onError={() => setFailed(true)}
      />
    </Show>
  );
}

/** 15px crisp monochrome geometric icons aligned to 0.5px Retina grid (Section 5.5). */
export function KindIcon(props: { kind: CatalogKind | 'web' }) {
  switch (props.kind) {
    case 'window':
      return (
        <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
          <rect x="1.75" y="2.25" width="11.5" height="10.5" rx="1.75" />
          <line x1="7.5" y1="2.25" x2="7.5" y2="12.75" />
        </svg>
      );
    case 'port':
      return (
        <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
          <circle cx="7.5" cy="7.5" r="5.25" />
          <circle cx="7.5" cy="7.5" r="1.75" fill="currentColor" stroke="none" />
        </svg>
      );
    case 'clipboard':
      return (
        <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
          <rect x="3" y="2.75" width="9" height="10.5" rx="1.5" />
          <path d="M5.5 2.75V2a.75.75 0 0 1 .75-.75h2.5a.75.75 0 0 1 .75.75v.75" />
          <line x1="5.25" y1="6.5" x2="9.75" y2="6.5" />
          <line x1="5.25" y1="9.25" x2="8.5" y2="9.25" />
        </svg>
      );
    case 'snippet':
      return (
        <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
          <path d="M5.25 4.25 2 7.5l3.25 3.25" stroke-linecap="round" stroke-linejoin="round" />
          <path d="M9.75 4.25 13 7.5l-3.25 3.25" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      );
    case 'quicklink':
    case 'web':
      return (
        <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
          <path d="M5.75 9.25 9.25 5.75" stroke-linecap="round" />
          <path d="M6.75 4.25h4v4" stroke-linecap="round" stroke-linejoin="round" />
          <rect x="2.25" y="2.25" width="10.5" height="10.5" rx="2" />
        </svg>
      );
    case 'prompt':
      return (
        <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
          <path d="M8.5 1.75 3.25 8.25h4l-.75 5 5.25-6.5h-4l.75-5Z" stroke-linejoin="round" />
        </svg>
      );
    case 'script':
      return (
        <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
          <rect x="1.75" y="2.25" width="11.5" height="10.5" rx="1.75" />
          <path d="M4.25 5.75 6.5 7.5 4.25 9.25" stroke-linecap="round" stroke-linejoin="round" />
          <line x1="7.75" y1="9.25" x2="10.75" y2="9.25" stroke-linecap="round" />
        </svg>
      );
    default:
      return (
        <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
          <rect x="2.25" y="2.25" width="10.5" height="10.5" rx="2" />
          <circle cx="7.5" cy="7.5" r="1.5" fill="currentColor" stroke="none" />
        </svg>
      );
  }
}

/** 13px compact monochrome icons for Split Inspector item types (image / url / files / text / snippet / script). */
export function SplitKindIcon(props: { kind: string }) {
  switch (props.kind) {
    case 'image':
      return (
        <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.25">
          <rect x="2" y="2.5" width="11" height="10" rx="1.75" />
          <circle cx="5.5" cy="5.75" r="1" fill="currentColor" stroke="none" />
          <path d="M2.5 10.5 5.75 7.5 8.5 10l2-1.75L12.75 10.5" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      );
    case 'url':
      return (
        <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.25">
          <path d="M6.25 8.75 8.75 6.25" stroke-linecap="round" />
          <path d="M8 4.5 9.5 3a2.25 2.25 0 0 1 3.18 3.18L11.25 7.6" stroke-linecap="round" />
          <path d="M7 10.5 5.5 12a2.25 2.25 0 0 1-3.18-3.18L3.75 7.4" stroke-linecap="round" />
        </svg>
      );
    case 'files':
      return (
        <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.25">
          <path d="M2 4.25A1.25 1.25 0 0 1 3.25 3h2.6l1.15 1.25h4.75A1.25 1.25 0 0 1 13 5.5v5.75A1.25 1.25 0 0 1 11.75 12.5h-8.5A1.25 1.25 0 0 1 2 11.25v-7Z" />
        </svg>
      );
    case 'snippet':
      return (
        <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.25">
          <path d="M5.25 4.25 2 7.5l3.25 3.25" stroke-linecap="round" stroke-linejoin="round" />
          <path d="M9.75 4.25 13 7.5l-3.25 3.25" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      );
    case 'script':
      return (
        <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.25">
          <path d="M3.5 5 6.5 7.5 3.5 10" stroke-linecap="round" stroke-linejoin="round" />
          <line x1="7.75" y1="10" x2="11.5" y2="10" stroke-linecap="round" />
        </svg>
      );
    default:
      return (
        <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.25">
          <line x1="2.75" y1="4.5" x2="12.25" y2="4.5" stroke-linecap="round" />
          <line x1="2.75" y1="7.5" x2="12.25" y2="7.5" stroke-linecap="round" />
          <line x1="2.75" y1="10.5" x2="8.75" y2="10.5" stroke-linecap="round" />
        </svg>
      );
  }
}

export function ArrowRightIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.2">
      <path d="M2.5 7h9M8.5 4l3 3-3 3" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  );
}

export function ChevronLeftIcon() {
  return (
    <svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4">
      <path d="M7.5 2.5 4 6l3.5 3.5" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  );
}

export function ClearIcon() {
  return (
    <svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4">
      <path d="M3 3l6 6M9 3 3 9" stroke-linecap="round" />
    </svg>
  );
}

export function PinIcon() {
  return (
    <svg width="10" height="10" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true">
      <path d="M7.6 1.6a.6.6 0 0 1 .85 0l1.95 1.95a.6.6 0 0 1 0 .85L8.9 5.9l.45 1.6a.6.6 0 0 1-.15.58l-.6.6a.6.6 0 0 1-.85 0L5.9 6.83 3.22 9.5a.55.55 0 0 1-.78-.78L5.12 6.05 3.27 4.2a.6.6 0 0 1 0-.85l.6-.6a.6.6 0 0 1 .58-.15l1.6.45 1.55-1.45Z" />
    </svg>
  );
}

export function CopyIcon() {
  return (
    <svg width="12" height="12" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.2">
      <rect x="4.5" y="4.5" width="7" height="7" rx="1.25" />
      <path d="M9.5 4.5V3.25A1.25 1.25 0 0 0 8.25 2h-5A1.25 1.25 0 0 0 2 3.25v5A1.25 1.25 0 0 0 3.25 9.5H4.5" />
    </svg>
  );
}
