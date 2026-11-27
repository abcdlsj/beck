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
      // Full-line comments
      const trimmed = line.trimStart();
      if (
        trimmed.startsWith('//') ||
        trimmed.startsWith('#') ||
        trimmed.startsWith('--')
      ) {
        return `<span class="syn-cmt">${escapeHtml(line)}</span>`;
      }
      // Tokenize strings, numbers, identifiers cleanly in one pass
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
  let s = escapeHtml(text);
  // Inline code
  s = s.replace(/`([^`]+)`/g, '<code class="inline-code">$1</code>');
  // Bold
  s = s.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  // Italic
  s = s.replace(/\*([^*]+)\*/g, '<em>$1</em>');
  return s;
}

export function renderMarkdownHtml(md: string, streaming: boolean): string {
  const lines = md.replace(/\r\n/g, '\n').split('\n');
  const html: string[] = [];
  let inCode = false;
  let codeLang = '';
  let codeLines: string[] = [];
  let inList = false;

  const closeList = () => {
    if (inList) {
      html.push('</ul>');
      inList = false;
    }
  };

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line.trimStart().startsWith('```')) {
      closeList();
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
      continue;
    }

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
      if (!inList) {
        html.push('<ul>');
        inList = true;
      }
      html.push(`<li>${renderInline(trimmed.replace(/^[-*•]\s+/, ''))}</li>`);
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

  if (streaming) {
    if (html.length === 0) {
      return '<p><span class="stream-caret"></span></p>';
    }
    const last = html.length - 1;
    if (html[last].endsWith('</p>')) {
      html[last] = html[last].slice(0, -4) + '<span class="stream-caret"></span></p>';
    } else {
      html.push('<span class="stream-caret"></span>');
    }
  }

  return html.join('');
}
