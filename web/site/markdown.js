// Shows the reports of the program. It knows only the Markdown that they use: headings, nested
// lists, tables, code blocks, `code`, **bold** and _italic_. Text never becomes HTML.
const make = (tag, into) => into.appendChild(document.createElement(tag));

function inline(into, text) {
  let at = 0;
  for (const match of text.matchAll(/`([^`]+)`|\*\*(.+?)\*\*|\b_(.+?)_\b/g)) {
    const [all, code, bold, italic] = match;
    into.append(text.slice(at, match.index));
    if (code) make('code', into).append(code);
    else inline(make(bold ? 'strong' : 'em', into), bold ?? italic);
    at = match.index + all.length;
  }
  into.append(text.slice(at));
}

const cells = line => line.trim().replace(/^\||\|$/g, '').replaceAll('\\|', '\0').split('|').map(cell => cell.replaceAll('\0', '|').trim());

export function markdown(text) {
  const root = document.createElement('div');
  let lists = [], table, code, paragraph;
  for (const line of text.split('\n')) {
    if (line.startsWith('```')) { code = code ? null : make('pre', root); continue; }
    if (code) { code.append(line + '\n'); continue; }
    const item = line.match(/^( *)[-*] (.*)/), heading = line.match(/^(#{1,6}) (.*)/), row = line.startsWith('|');
    if (!row) table = null;
    if (!item && line.trim()) lists = [];
    if (item || heading || row || !line.trim()) paragraph = null;
    if (item) {
      const depth = Math.min(item[1].length >> 1, lists.length);
      lists.length = Math.min(lists.length, depth + 1);
      lists[depth] ??= make('ul', depth ? lists[depth - 1].lastChild : root);
      inline(make('li', lists[depth]), item[2]);
    } else if (heading) inline(make(`h${heading[1].length}`, root), heading[2]);
    else if (row) {
      if (/^[|\s:-]+$/.test(line)) continue;
      const kind = table ? 'td' : 'th';
      table ??= make('table', root);
      const into = make('tr', table);
      for (const cell of cells(line)) inline(make(kind, into), cell);
    } else if (line.trim()) {
      if (paragraph) paragraph.append(' ');
      inline(paragraph ??= make('p', root), line);
    }
  }
  return root;
}
