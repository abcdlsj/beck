// Lightweight streaming-safe Markdown & muted dual-tone syntax highlighter (zero external bloat).

function escapeHtml(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

const KEYWORDS = new Set([
  'fn', 'let', 'mut', 'pub', 'struct', 'enum', 'impl', 'match', 'if', 'else', 'for', 'while',
  'return', 'async', 'await', 'use', 'mod', 'const', 'var', 'function', 'export', 'import',
  'from', 'type', 'interface', 'class', 'def', 'SELECT', 'FROM', 'WHERE', 'INSERT', 'INTO',
  'UPDATE', 'DELETE', 'CREATE', 'TABLE', 'JOIN', 'ORDER', 'BY', 'LIMIT', 'true', 'false', 'null',
]);

export function highlightCode(code: string, _lang?: string | null): string {
  const lines = code.split('\n');
  return lines
    .map((line) => {
      const trimmed = line.trimStart();
      if (
        trimmed.startsWith('//') ||
        trimmed.startsWith('#') ||
        trimmed.startsWith('--')
      ) {
        return `<span class="syn-cmt">${escapeHtml(line)}</span>`;
      }
      let out = '';
      let i = 0;
      while (i < line.length) {
        const ch = line[i];
        if (ch === '"' || ch === "'" || ch === '`') {
          let j = i + 1;
          while (j < line.length && line[j] !== ch) {
            if (line[j] === '\\') j++;
            j++;
          }
          const str = line.slice(i, Math.min(j + 1, line.length));
          out += `<span class="syn-str">${escapeHtml(str)}</span>`;
          i = j + 1;
          continue;
        }
        if (/[0-9]/.test(ch) && (i === 0 || !/[a-zA-Z_]/.test(line[i - 1]))) {
          let j = i;
          while (j < line.length && /[0-9a-fA-FxXoObB._]/.test(line[j])) j++;
          out += `<span class="syn-num">${escapeHtml(line.slice(i, j))}</span>`;
          i = j;
          continue;
        }
        if (/[a-zA-Z_]/.test(ch)) {
          let j = i;
          while (j < line.length && /[a-zA-Z0-9_]/.test(line[j])) j++;
          const word = line.slice(i, j);
          if (KEYWORDS.has(word) || KEYWORDS.has(word.toUpperCase())) {
            out += `<span class="syn-kw">${escapeHtml(word)}</span>`;
          } else {
            out += escapeHtml(word);
          }
          i = j;
          continue;
        }
        out += escapeHtml(ch);
        i++;
      }
      return out;
    })
    .join('\n');
}

function renderInline(text: string): string {
  // Extract inline code spans first so *, _, and [ ] inside backticks are never mangled.
  const codePlaceholders: string[] = [];
  let s = escapeHtml(text).replace(/`([^`]+)`/g, (_m, inner: string) => {
    const idx = codePlaceholders.length;
    codePlaceholders.push(`<code class="inline-code">${inner}</code>`);
    return `\u0000CODE${idx}\u0000`;
  });

  // Safe non-navigating link presentation (prevents WKWebView hover URL chrome)
  s = s.replace(
    /\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g,
    '<span class="md-link" data-href="$2">$1</span>',
  );
  // Bold
  s = s.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  // Italic (avoid matching intra-word underscores)
  s = s.replace(/(^|[^*])\*([^*\n]+)\*(?!\*)/g, '$1<em>$2</em>');

  return s.replace(/\u0000CODE(\d+)\u0000/g, (_m, idx: string) => codePlaceholders[Number(idx)] ?? '');
}

export function renderMarkdownHtml(md: string, streaming: boolean): string {
  const lines = md.replace(/\r\n/g, '\n').split('\n');
  const html: string[] = [];
  let inCode = false;
  let codeLang = '';
  let codeLines: string[] = [];
  let listMode: 'none' | 'ul' | 'ol' = 'none';
  let inQuote = false;

  const closeList = () => {
    if (listMode === 'ul') {
      html.push('</ul>');
    } else if (listMode === 'ol') {
      html.push('</ol>');
    }
    listMode = 'none';
  };

  const closeQuote = () => {
    if (inQuote) {
      html.push('</blockquote>');
      inQuote = false;
    }
  };

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line.trimStart().startsWith('```')) {
      closeList();
      closeQuote();
      if (!inCode) {
        inCode = true;
        codeLang = line.trimStart().slice(3).trim();
        codeLines = [];
      } else {
        html.push(
          `<pre class="code-block"><code>${highlightCode(codeLines.join('\n'), codeLang)}</code></pre>`,
        );
        inCode = false;
        codeLang = '';
        codeLines = [];
      }
      continue;
    }

    if (inCode) {
      codeLines.push(line);
      continue;
    }

    const trimmed = line.trim();
    if (trimmed === '') {
      closeList();
      closeQuote();
      continue;
    }

    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      closeList();
      closeQuote();
      html.push('<hr class="md-hr" />');
      continue;
    }

    if (trimmed.startsWith('> ')) {
      closeList();
      if (!inQuote) {
        html.push('<blockquote>');
        inQuote = true;
      }
      html.push(`<p>${renderInline(trimmed.slice(2))}</p>`);
      continue;
    }
    closeQuote();

    if (trimmed.startsWith('### ')) {
      closeList();
      html.push(`<h3>${renderInline(trimmed.slice(4))}</h3>`);
    } else if (trimmed.startsWith('## ')) {
      closeList();
      html.push(`<h2>${renderInline(trimmed.slice(3))}</h2>`);
    } else if (trimmed.startsWith('# ')) {
      closeList();
      html.push(`<h1>${renderInline(trimmed.slice(2))}</h1>`);
    } else if (/^[-*•]\s+/.test(trimmed)) {
      if (listMode !== 'ul') {
        closeList();
        html.push('<ul>');
        listMode = 'ul';
      }
      html.push(`<li>${renderInline(trimmed.replace(/^[-*•]\s+/, ''))}</li>`);
    } else if (/^\d+\.\s+/.test(trimmed)) {
      if (listMode !== 'ol') {
        closeList();
        html.push('<ol>');
        listMode = 'ol';
      }
      html.push(`<li>${renderInline(trimmed.replace(/^\d+\.\s+/, ''))}</li>`);
    } else {
      closeList();
      html.push(`<p>${renderInline(trimmed)}</p>`);
    }
  }

  if (inCode) {
    html.push(
      `<pre class="code-block"><code>${highlightCode(codeLines.join('\n'), codeLang)}</code></pre>`,
    );
  }
  closeList();
  closeQuote();

  if (streaming && html.length > 0) {
    // Inject streaming caret inside the last textual tag rather than creating an orphan line.
    let targetIdx = html.length - 1;
    while (
      targetIdx > 0 &&
      (html[targetIdx] === '</ul>' ||
        html[targetIdx] === '</ol>' ||
        html[targetIdx] === '</blockquote>')
    ) {
      targetIdx--;
    }
    const last = html[targetIdx];
    const inlineTags = ['</p>', '</li>', '</h1>', '</h2>', '</h3>', '</code></pre>'];
    const matched = inlineTags.find((tag) => last.endsWith(tag));
    if (matched) {
      html[targetIdx] = last.slice(0, -matched.length) + '<span class="stream-caret"></span>' + matched;
    } else {
      html.push('<span class="stream-caret"></span>');
    }
  }

  return html.join('');
}
