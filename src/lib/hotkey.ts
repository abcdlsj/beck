const MODIFIER_GLYPHS = new Set(['⌘', '⌥', '⌃', '⇧']);

/**
 * Splits a shortcut chord like `⌘⇧C`, `⌘⌫`, or `⌘ Space` into individual keycap tokens.
 * Plain text labels (e.g. `left`, `;date`, `EN`) stay intact as a single token.
 */
export function tokenizeShortcut(shortcut: string): string[] {
  const trimmed = shortcut.trim();
  if (!trimmed) return [];
  const chars = Array.from(trimmed);
  if (!MODIFIER_GLYPHS.has(chars[0])) {
    return [trimmed];
  }
  const tokens: string[] = [];
  let i = 0;
  while (i < chars.length) {
    const ch = chars[i];
    if (MODIFIER_GLYPHS.has(ch)) {
      tokens.push(ch);
      i += 1;
      while (i < chars.length && chars[i] === ' ') i += 1;
    } else {
      break;
    }
  }
  const rest = chars.slice(i).join('').trim();
  if (rest) tokens.push(rest);
  return tokens;
}

export function formatHotkeyDisplay(spec: string): string {
  return spec
    .split('+')
    .map((p) => {
      switch (p.trim().toLowerCase()) {
        case 'cmd':
        case 'command':
          return '⌘';
        case 'opt':
        case 'option':
        case 'alt':
          return '⌥';
        case 'ctrl':
        case 'control':
          return '⌃';
        case 'shift':
          return '⇧';
        case 'space':
          return 'Space';
        default:
          return p.trim().toUpperCase();
      }
    })
    .join(' ');
}

export function formatHeldModifiers(e: KeyboardEvent): string {
  const syms: string[] = [];
  if (e.ctrlKey) syms.push('⌃');
  if (e.altKey) syms.push('⌥');
  if (e.shiftKey) syms.push('⇧');
  if (e.metaKey) syms.push('⌘');
  return syms.length > 0 ? `${syms.join(' ')} …` : '';
}

export function keyEventToSpec(e: KeyboardEvent): string | null {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push('Control');
  if (e.altKey) mods.push('Option');
  if (e.shiftKey) mods.push('Shift');
  if (e.metaKey) mods.push('Command');
  if (mods.length === 0) return null;

  const code = e.code;
  let keyName: string | null = null;
  if (code === 'Space') {
    keyName = 'Space';
  } else if (code === 'Tab') {
    keyName = 'Tab';
  } else if (code.startsWith('Key') && code.length === 4) {
    keyName = code.slice(3).toUpperCase();
  } else if (code.startsWith('Digit') && code.length === 6) {
    keyName = code.slice(5);
  } else if (/^F([1-9]|1[0-2])$/.test(code)) {
    keyName = code;
  } else {
    const map: Record<string, string> = {
      Minus: '-',
      Equal: '=',
      Semicolon: ';',
      Comma: ',',
      Period: '.',
      Slash: '/',
      Backquote: '`',
    };
    keyName = map[code] ?? null;
  }

  if (!keyName) return null;
  return [...mods, keyName].join('+');
}
