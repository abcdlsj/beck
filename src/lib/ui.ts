/**
 * Shared micro-interaction helpers for Quiet Precision UX.
 */

/** Guards keyboard handlers from firing while macOS IME (Pinyin/Japanese/etc.) is composing. */
export function isImeComposing(e: KeyboardEvent): boolean {
  return e.isComposing || e.keyCode === 229;
}

/**
 * Prevents a stationary mouse cursor from hijacking keyboard navigation when a list
 * scrolls or re-renders underneath the pointer. Only returns true when the pointer
 * actually moved to new screen coordinates.
 */
export function createPointerMoveGuard() {
  let lastX = -1;
  let lastY = -1;

  return {
    reset() {
      lastX = -1;
      lastY = -1;
    },
    moved(e: MouseEvent): boolean {
      if (lastX === -1 && lastY === -1) {
        lastX = e.clientX;
        lastY = e.clientY;
        return false;
      }
      if (e.clientX === lastX && e.clientY === lastY) {
        return false;
      }
      lastX = e.clientX;
      lastY = e.clientY;
      return true;
    },
  };
}

/**
 * Toggles `.is-scrolling` briefly during scroll events so the 2px translucent
 * scrollbar appears smoothly while scrolling (including trackpad & keyboard Ctrl+D/U)
 * and hides cleanly when idle.
 */
export function createScrollIndicator() {
  let timer: number | undefined;

  return {
    onScroll(el: HTMLElement | undefined) {
      if (!el) return;
      el.classList.add('is-scrolling');
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        el.classList.remove('is-scrolling');
      }, 450);
    },
    dispose() {
      window.clearTimeout(timer);
    },
  };
}

/** Trailing-edge debouncer with immediate flush and cancel controls. */
export function createDebouncer(delayMs: number) {
  let timer: number | undefined;

  return {
    schedule(fn: () => void) {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        timer = undefined;
        fn();
      }, delayMs);
    },
    flush(fn: () => void) {
      window.clearTimeout(timer);
      timer = undefined;
      fn();
    },
    cancel() {
      window.clearTimeout(timer);
      timer = undefined;
    },
  };
}

/**
 * Coalesces high-frequency events (such as streaming script items) into at most one
 * trailing execution per `intervalMs`, always running the most recent callback.
 */
export function createCoalescedScheduler(intervalMs: number) {
  let timer: number | undefined;
  let pending: (() => void) | undefined;

  return {
    schedule(fn: () => void) {
      pending = fn;
      if (timer !== undefined) return;
      timer = window.setTimeout(() => {
        timer = undefined;
        const run = pending;
        pending = undefined;
        run?.();
      }, intervalMs);
    },
    cancel() {
      window.clearTimeout(timer);
      timer = undefined;
      pending = undefined;
    },
  };
}
