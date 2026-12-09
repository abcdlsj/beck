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
export function KindIcon(props: { kind: CatalogKind | 'web'; itemId?: string }) {
  if (props.kind === 'system') {
    switch (props.itemId) {
      case 'sys:empty-trash':
      case 'sys:open-trash':
        return (
          <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
            <path d="M2.5 4h10" stroke-linecap="round" />
            <path d="M5.5 4V2.75a.75.75 0 0 1 .75-.75h2.5a.75.75 0 0 1 .75.75V4" />
            <path d="M3.75 4l.65 8.1a1.1 1.1 0 0 0 1.1 1h4a1.1 1.1 0 0 0 1.1-1L11.25 4" stroke-linejoin="round" />
            <line x1="6.25" y1="6.5" x2="6.25" y2="10.5" stroke-linecap="round" />
            <line x1="8.75" y1="6.5" x2="8.75" y2="10.5" stroke-linecap="round" />
          </svg>
        );
      case 'sys:lock-screen':
        return (
          <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
            <rect x="3" y="6.5" width="9" height="6.25" rx="1.5" />
            <path d="M5 6.5V4.75a2.5 2.5 0 0 1 5 0V6.5" />
            <circle cx="7.5" cy="9.6" r="0.9" fill="currentColor" stroke="none" />
          </svg>
        );
      case 'sys:sleep':
      case 'sys:sleep-displays':
      case 'sys:screen-saver':
        return (
          <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
            <path d="M11.75 9.25A4.75 4.75 0 0 1 5.75 3.25a4.75 4.75 0 1 0 6 6Z" stroke-linejoin="round" />
          </svg>
        );
      case 'sys:restart':
      case 'sys:relaunch-finder':
        return (
          <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
            <path d="M11.75 7.5a4.25 4.25 0 1 1-1.15-2.9" stroke-linecap="round" />
            <path d="M11.75 2.5v2.5h-2.5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        );
      case 'sys:shut-down':
        return (
          <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
            <line x1="7.5" y1="2.25" x2="7.5" y2="7.25" stroke-linecap="round" />
            <path d="M4.6 4.1a4.5 4.5 0 1 0 5.8 0" stroke-linecap="round" />
          </svg>
        );
      case 'sys:log-out':
        return (
          <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
            <path d="M6.25 2.5H3.75A1.25 1.25 0 0 0 2.5 3.75v7.5a1.25 1.25 0 0 0 1.25 1.25h2.5" stroke-linecap="round" />
            <path d="M9.75 5 12.5 7.5 9.75 10" stroke-linecap="round" stroke-linejoin="round" />
            <line x1="6" y1="7.5" x2="12.25" y2="7.5" stroke-linecap="round" />
          </svg>
        );
      case 'sys:toggle-appearance':
        return (
          <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
            <circle cx="7.5" cy="7.5" r="5" />
            <path d="M7.5 2.5a5 5 0 0 1 0 10V2.5Z" fill="currentColor" stroke="none" />
          </svg>
        );
      case 'sys:toggle-mute':
        return (
          <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
            <path d="M2.25 5.75h2.25L7.75 3v9L4.5 9.25H2.25v-3.5Z" stroke-linejoin="round" />
            <path d="M10 5.75l3 3.5M13 5.75l-3 3.5" stroke-linecap="round" />
          </svg>
        );
      case 'sys:eject-all-disks':
        return (
          <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
            <path d="M7.5 3.25 3.25 8.5h8.5L7.5 3.25Z" stroke-linejoin="round" />
            <line x1="3.25" y1="11.25" x2="11.75" y2="11.25" stroke-linecap="round" />
          </svg>
        );
      default:
        return (
          <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.2">
            <line x1="2.25" y1="4.75" x2="12.75" y2="4.75" stroke-linecap="round" />
            <circle cx="5.5" cy="4.75" r="1.5" fill="currentColor" stroke="none" />
            <line x1="2.25" y1="10.25" x2="12.75" y2="10.25" stroke-linecap="round" />
            <circle cx="9.75" cy="10.25" r="1.5" fill="currentColor" stroke="none" />
          </svg>
        );
    }
  }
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
    case 'process':
      return (
        <svg width="13" height="13" viewBox="0 0 15 15" fill="none" stroke="currentColor" stroke-width="1.25">
          <rect x="3.5" y="3.5" width="8" height="8" rx="1.5" />
          <path d="M5.75 1.75v1.75M9.25 1.75v1.75M5.75 11.5v1.75M9.25 11.5v1.75M1.75 5.75h1.75M1.75 9.25h1.75M11.5 5.75h1.75M11.5 9.25h1.75" stroke-linecap="round" />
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

export function ArrowDownIcon(props: { class?: string }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 12 12"
      fill="none"
      stroke="currentColor"
      stroke-width="1.35"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
      class={props.class}
    >
      <path d="M6 2.25v7.5M3 6.75 6 9.75l3-3" />
    </svg>
  );
}

export function ArrowUpIcon(props: { class?: string }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 12 12"
      fill="none"
      stroke="currentColor"
      stroke-width="1.35"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
      class={props.class}
    >
      <path d="M6 9.75v-7.5M3 5.25 6 2.25l3 3" />
    </svg>
  );
}

export function RefreshIcon(props: { class?: string }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 12 12"
      fill="none"
      stroke="currentColor"
      stroke-width="1.35"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
      class={props.class}
    >
      <path d="M9.75 6A3.75 3.75 0 1 1 8.65 3.35" />
      <path d="M9.75 1.75V4h-2.25" />
    </svg>
  );
}

export function AlertCircleIcon(props: { class?: string }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 12 12"
      fill="none"
      stroke="currentColor"
      stroke-width="1.35"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
      class={props.class}
    >
      <circle cx="6" cy="6" r="4.5" />
      <path d="M6 3.75v2.5" />
      <circle cx="6" cy="8.25" r="0.5" fill="currentColor" stroke="none" />
    </svg>
  );
}
