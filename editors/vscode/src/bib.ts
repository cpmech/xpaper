/**
 * Reading a `.bib` file, just far enough to offer its keys.
 *
 * An editor needs the key, and enough of the entry to tell two similar keys
 * apart -- a title, an author and a year. Everything else in the entry is
 * left where it is. The parser is deliberately forgiving: a `.bib` is written
 * by hand and by export tools, and a field this reader does not understand
 * must not cost the author the whole file's keys.
 */

/** One BibTeX entry. */
export interface BibEntry {
  /** The citation key, e.g. `aravas:23`. */
  key: string;
  /** The entry type, lower-cased: `article`, `inproceedings`, ... */
  type: string;
  /** The `title` field, when it has one. */
  title?: string;
  /** The `author` field, when it has one. */
  author?: string;
  /** The `year` field, when it has one. */
  year?: string;
  /** The journal, booktitle or publisher, whichever the entry carries. */
  venue?: string;
  /** The `pages` field, when it has one: a range, or a single page. */
  pages?: string;
  /** The `doi` field, when it has one, as the bare `10.…` name. */
  doi?: string;
  /** Offset of the entry's `@` in the file. */
  start: number;
  /** Offset just past the entry's closing brace. */
  end: number;
}

const ENTRY_START = /@([A-Za-z]+)[ \t]*[{(]/g;

/** The offset of the character that closes the group opened at `open`. */
function matchDelimiter(
  text: string,
  open: number,
  openChar: string,
  closeChar: string,
): number {
  let depth = 0;
  let quoted = false;
  let escaped = false;

  for (let i = open; i < text.length; i += 1) {
    const c = text[i] as string;

    if (escaped) {
      escaped = false;
      continue;
    }
    if (c === '\\') {
      escaped = true;
      continue;
    }
    if (c === '"') {
      quoted = !quoted;
      continue;
    }
    if (quoted) {
      continue;
    }

    if (c === openChar) {
      depth += 1;
    } else if (c === closeChar) {
      depth -= 1;
      if (depth === 0) {
        return i;
      }
    }
  }

  return -1;
}

/** Field values, with the braces that protect capitals and accents removed. */
function clean(value: string): string {
  return value.replace(/[{}]/g, '').replace(/\s+/g, ' ').trim();
}

function parseFields(body: string): Record<string, string> {
  const fields: Record<string, string> = {};
  let i = 0;

  while (i < body.length) {
    while (i < body.length && /[\s,]/.test(body[i] as string)) {
      i += 1;
    }

    const nameStart = i;
    while (i < body.length && /[A-Za-z0-9_-]/.test(body[i] as string)) {
      i += 1;
    }
    const name = body.slice(nameStart, i).toLowerCase();

    while (i < body.length && /\s/.test(body[i] as string)) {
      i += 1;
    }

    if (body[i] !== '=') {
      while (i < body.length && body[i] !== ',') {
        i += 1;
      }
      i += 1;
      continue;
    }

    i += 1;
    while (i < body.length && /\s/.test(body[i] as string)) {
      i += 1;
    }

    let value: string;
    if (body[i] === '{') {
      const end = matchDelimiter(body, i, '{', '}');
      if (end < 0) {
        break;
      }
      value = body.slice(i + 1, end);
      i = end + 1;
    } else if (body[i] === '"') {
      let end = i + 1;
      let escaped = false;
      for (; end < body.length; end += 1) {
        const c = body[end] as string;
        if (escaped) {
          escaped = false;
        } else if (c === '\\') {
          escaped = true;
        } else if (c === '"') {
          break;
        }
      }
      value = body.slice(i + 1, end);
      i = Math.min(end + 1, body.length);
    } else {
      let end = i;
      while (end < body.length && body[end] !== ',') {
        end += 1;
      }
      value = body.slice(i, end);
      i = end;
    }

    if (name.length > 0) {
      fields[name] = clean(value);
    }

    while (i < body.length && body[i] !== ',') {
      i += 1;
    }
    i += 1;
  }

  return fields;
}

/** Every entry in a `.bib` file, in document order. */
export function parseBib(text: string): BibEntry[] {
  const out: BibEntry[] = [];

  for (const match of text.matchAll(ENTRY_START)) {
    const type = (match[1] ?? '').toLowerCase();
    const open = (match.index ?? 0) + match[0].length - 1;
    const openChar = text[open] as string;
    const closeChar = openChar === '{' ? '}' : ')';
    const close = matchDelimiter(text, open, openChar, closeChar);

    if (close < 0) {
      continue;
    }

    // `@string`, `@preamble` and `@comment` hold no citation key.
    if (type === 'string' || type === 'preamble' || type === 'comment') {
      continue;
    }

    const body = text.slice(open + 1, close);
    const comma = body.indexOf(',');
    const key = (comma < 0 ? body : body.slice(0, comma)).trim();

    if (key.length === 0 || /[\s,{}()=]/.test(key)) {
      continue;
    }

    const fields = parseFields(comma < 0 ? '' : body.slice(comma + 1));

    out.push({
      key,
      type,
      title: fields['title'],
      author: fields['author'] === undefined ? undefined : clean(fields['author']),
      year: fields['year'],
      venue: fields['journal'] ?? fields['booktitle'] ?? fields['publisher'],
      pages: fields['pages'],
      doi: fields['doi'],
      start: match.index ?? 0,
      end: close + 1,
    });
  }

  return out;
}

/** The first author of an entry, before any `and`. */
function firstAuthor(author: string): string | undefined {
  const first = author.split(/\s+and\s+/i)[0];
  return first === undefined || first.trim().length === 0 ? undefined : first;
}

/** The first author, with `et al.` when the entry has more. */
export function shortAuthors(author: string | undefined): string | undefined {
  if (author === undefined || author.length === 0) {
    return undefined;
  }

  const first = firstAuthor(author);
  if (first === undefined) {
    return undefined;
  }
  const more = /\s+and\s+/i.test(author);

  // `Aravas, N.` reads better than `N. Aravas` in a one-line detail.
  const comma = first.indexOf(',');
  const name = comma > 0 ? first.slice(0, comma).trim() : first.trim();

  return more ? `${name} et al.` : name;
}

/**
 * The first author's surname, for putting a shelf of works in order.
 *
 * `Hughes, T. J. R.` and `T. J. R. Hughes` both give `Hughes`, because a
 * bibliography holds both shapes and a card has to be filed under the same
 * letter either way. A name that is not the Western `surname, given` or
 * `given surname` -- a lone group such as a committee -- is returned whole
 * rather than guessed at, so it still files somewhere sensible.
 */
export function surname(author: string | undefined): string | undefined {
  if (author === undefined || author.length === 0) {
    return undefined;
  }

  const first = firstAuthor(author);
  if (first === undefined) {
    return undefined;
  }

  const comma = first.indexOf(',');
  if (comma > 0) {
    return clean(first.slice(0, comma));
  }

  const parts = first.trim().split(/\s+/);
  // `von Neumann` and `van der Waals` file under the particle, as a shelf
  // does. A particle is a lower-case word before the last one, and one may
  // open the name; a given name is capitalized, so `T. J. R. Hughes` is
  // untouched and `P. G. de Gennes` files under `de Gennes`.
  const particle = parts.findIndex(
    (part, index) =>
      index < parts.length - 1 &&
      part.length > 0 &&
      part === part.toLowerCase() &&
      /^[a-z]/.test(part),
  );
  if (particle >= 0) {
    return parts.slice(particle).join(' ');
  }

  return parts[parts.length - 1];
}

/** `Aravas (2023) — On the numerical integration of...`, for a list item. */
export function citationDetail(entry: BibEntry): string {
  const author = shortAuthors(entry.author);
  const who = [author, entry.year === undefined ? undefined : `(${entry.year})`]
    .filter((part) => part !== undefined)
    .join(' ');

  const title = entry.title;
  const short =
    title === undefined || title.length <= 60 ? title : `${title.slice(0, 57)}...`;

  return [who.length > 0 ? who : entry.type, short]
    .filter((part) => part !== undefined && part.length > 0)
    .join(' — ');
}

/** The Markdown shown for a citation's completion item or hover. */
export function citationDocumentation(entry: BibEntry, file?: string): string {
  const lines = [`**${entry.key}**`];

  if (entry.title !== undefined) {
    lines.push('', entry.title);
  }
  if (entry.author !== undefined) {
    lines.push('', entry.author);
  }

  const rest = [entry.venue, entry.year]
    .filter((part) => part !== undefined)
    .join(', ');
  if (rest.length > 0) {
    lines.push('', `_${rest}_`);
  }

  if (file !== undefined) {
    lines.push('', `\`${file}\``);
  }

  return lines.join('\n');
}
