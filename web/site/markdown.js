// Shows the reports of the program. It knows only the Markdown that they use: headings, nested
// lists, tables, quotes, code blocks, `code`, **bold**, _italic_ and links, of which it shows only
// the words, because they lead into the source code. Text never becomes HTML.
const make = (tag, into) => into.appendChild(document.createElement(tag));

function inline(into, text) {
  let at = 0;
  for (const match of text.matchAll(/`([^`]+)`|\*\*(.+?)\*\*|\b_(.+?)_\b|\[([^\]]+)\]\([^)]*\)/g)) {
    const [all, code, bold, italic, link] = match;
    into.append(text.slice(at, match.index));
    if (code) make('code', into).append(code);
    else if (link) inline(into, link);
    else inline(make(bold ? 'strong' : 'em', into), bold ?? italic);
    at = match.index + all.length;
  }
  into.append(text.slice(at));
}

const cells = line => line.trim().replace(/^\||\|$/g, '').replaceAll('\\|', '\0').split('|').map(cell => cell.replaceAll('\0', '|').trim());

export function markdown(text) {
  const root = document.createElement('div');
  fill(root, text);
  return root;
}

/** Short reports are complete when this returns. Long ones grow, so that the page keeps reacting. */
async function fill(root, text) {
  let start = performance.now();
  let lists = [], numbers = [], table, code, paragraph;
  const align = (cell, column) => { if (numbers[column]) cell.className = 'number'; };
  for (const line of text.split('\n')) {
    if (performance.now() - start > 100) {
      await new Promise(next => setTimeout(next));
      if (!root.isConnected) return; // something else is shown now
      start = performance.now();
    }
    if (line.startsWith('```')) { code = code ? null : make('pre', root); continue; }
    if (code) { code.append(line + '\n'); continue; }
    const item = line.match(/^( *)[-*] (.*)/), heading = line.match(/^(#{1,6}) (.*)/), row = line.startsWith('|');
    if (!row) { table = null; numbers = []; }
    if (!item && line.trim()) lists = [];
    if (item || heading || row || !line.trim()) paragraph = null;
    if (item) {
      const depth = Math.min(item[1].length >> 1, lists.length);
      lists.length = Math.min(lists.length, depth + 1);
      lists[depth] ??= make('ul', depth ? lists[depth - 1].lastChild : root);
      inline(make('li', lists[depth]), item[2]);
    } else if (heading) inline(make(`h${heading[1].length}`, root), heading[2]);
    else if (row) {
      if (table?.rows.length === 1 && /^[|\s:-]+$/.test(line)) {
        numbers = cells(line).map(cell => cell.endsWith(':'));
        [...table.rows[0].cells].forEach(align);
        continue;
      }
      const kind = table ? 'td' : 'th';
      table ??= make('table', root);
      const into = make('tr', table);
      cells(line).forEach((text, column) => {
        const cell = make(kind, into);
        align(cell, column);
        inline(cell, text);
      });
    } else if (line.startsWith('> ')) inline(make('blockquote', root), line.slice(2));
    else if (line.trim()) {
      if (paragraph) paragraph.append(' ');
      inline(paragraph ??= make('p', root), line);
    }
  }
}
