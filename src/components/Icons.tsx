import type { CatalogKind } from '../types/ipc';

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

export function ArrowRightIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.2">
      <path d="M2.5 7h9M8.5 4l3 3-3 3" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  );
}
