/**
 * The references tab: a shelf of the bibliography, for choosing a work to cite.
 *
 * The completion list is for a key you already have in mind. This is for the
 * other half of the question -- which of 209 works says the thing being written
 * about -- and it is why the panel carries a second tab rather than another
 * list. Like `gallery.ts`, everything here is a pure function of the index:
 * `references` turns the bibliography's entries into the data a card shows,
 * `view` puts them in the order the tab asks for, in pages small enough for the
 * page to hold at once, and `grid` and `card` are the HTML for them.
 *
 * A work is *uncited* when no citation in the document names its key, which is
 * the one filter the index gives for nothing: the tab is also how an author
 * sees which works have not been cited yet.
 */

import { shortAuthors, surname } from './bib.ts';
import type { WorkspaceIndex } from './index.ts';

/** One bibliography entry, as a card shows it. */
export interface ReferencesItem {
  /** The citation key, which is what a click inserts. */
  key: string;
  /** The entry type, lower-cased: `article`, `inproceedings`, ... */
  type: string;
  /** The title, when the entry has one. */
  title?: string;
  /** The authors as `bib.ts` shortens them, e.g. `Hughes et al.`. */
  authors?: string;
  /** The first author's surname, which is what the shelf is ordered by. */
  surname?: string;
  /** The year, when the entry has one. */
  year?: string;
  /** The journal, booktitle or publisher. */
  venue?: string;
  /** The page range or single page, when the entry has one. */
  pages?: string;
  /** The bare DOI, e.g. `10.1007/978-1-4419-6379-6`. */
  doi?: string;
  /** Whether any citation in the document names this key. */
  cited: boolean;
}

/** A page's worth of the shelf. */
export interface ReferencesPage {
  /** How the page reads: the surname initial, the decade, or `Uncited`. */
  title: string;
  /** The slice this page shows. */
  page: ReferencesItem[];
}

/** How the shelf is arranged: the user's A-Z, or one of the alternatives. */
export type ReferencesView = 'author' | 'year' | 'uncited';

/** How many cards a page holds: enough to browse, few enough to draw at once. */
const PAGE_SIZE = 60;

/** Every entry of the bibliography, in file order and without repeats. */
export function references(index: WorkspaceIndex): ReferencesItem[] {
  const out: ReferencesItem[] = [];
  const seen = new Set<string>();

  for (const entry of index.bibOrder) {
    if (seen.has(entry.key)) {
      continue;
    }
    seen.add(entry.key);

    out.push({
      key: entry.key,
      type: entry.entry.type,
      title: entry.entry.title,
      authors: shortAuthors(entry.entry.author),
      surname: surname(entry.entry.author),
      year: entry.entry.year,
      venue: entry.entry.venue,
      pages: entry.entry.pages,
      doi: entry.entry.doi,
      cited: index.citations.has(entry.key),
    });
  }

  return out;
}

/** Letters with an accent stripped, so `Ö` files under `O`. */
function plain(text: string): string {
  return text.normalize('NFD').replace(/[\u0300-\u036f]/g, '');
}

/** The letter a surname files under, or `?` when it does not begin with one. */
function initial(item: ReferencesItem): string {
  const first = plain(item.surname ?? item.title ?? '')[0];
  return first !== undefined && /[A-Za-z]/.test(first) ? first.toUpperCase() : '?';
}

/** The decade a year falls in, as `2000s`. */
function decade(item: ReferencesItem): string {
  const year = Number.parseInt(item.year ?? '', 10);
  return Number.isFinite(year) ? `${Math.floor(year / 10) * 10}s` : '?';
}

/** The shelf A-Z: surname, then year, then key, so the order is total. */
function ordered(items: readonly ReferencesItem[]): ReferencesItem[] {
  return [...items].sort((a, b) => {
    const bySurname = plain(a.surname ?? '').localeCompare(plain(b.surname ?? ''));
    const byYear = (a.year ?? '').localeCompare(b.year ?? '');
    return bySurname || byYear || a.key.localeCompare(b.key);
  });
}

/** The pages of the shelf, as the view asks for them. */
export function view(
  items: readonly ReferencesItem[],
  how: ReferencesView,
  pageSize = PAGE_SIZE,
): ReferencesPage[] {
  const size = pageSize > 0 ? pageSize : PAGE_SIZE;

  const sorted =
    how === 'uncited'
      ? ordered(items.filter((item) => !item.cited))
      : how === 'year'
        ? [...items].sort((a, b) => {
            const aYear = Number.parseInt(a.year ?? '', 10);
            const bYear = Number.parseInt(b.year ?? '', 10);
            // No year is not a year: those file last, whatever they are.
            const byYear =
              (Number.isFinite(bYear) ? bYear : -Infinity) -
              (Number.isFinite(aYear) ? aYear : -Infinity);
            return byYear || a.key.localeCompare(b.key);
          })
        : ordered(items);

  const pages: ReferencesPage[] = [];

  if (how === 'uncited') {
    // What is not cited is the filter, not a shelf: it is one list, and the
    // heading says how much of the bibliography has not been used yet.
    const uncited = sorted;
    return chunk(uncited, size).map((page, index) => ({
      title:
        index === 0 ? `Uncited — ${uncited.length}` : 'Uncited',
      page,
    }));
  }

  const groups = new Map<string, ReferencesItem[]>();
  for (const item of sorted) {
    const heading = how === 'year' ? decade(item) : initial(item);
    const existing = groups.get(heading);
    if (existing === undefined) {
      groups.set(heading, [item]);
    } else {
      existing.push(item);
    }
  }

  // The headings a reader expects first -- A-Z, or the newest decade first --
  // and the entries with no year, which have no place in that order, last.
  const headings = [...groups.keys()].sort((a, b) => {
    if (a === '?') return 1;
    if (b === '?') return -1;
    return how === 'year' ? b.localeCompare(a) : a.localeCompare(b);
  });

  for (const heading of headings) {
    for (const page of chunk(groups.get(heading) ?? [], size)) {
      pages.push({ title: heading, page });
    }
  }

  return pages;
}

/** A list in pieces of at most `size`. */
function chunk<T>(list: readonly T[], size: number): T[][] {
  const out: T[][] = [];
  for (let index = 0; index < list.length; index += size) {
    out.push(list.slice(index, index + size));
  }
  return out;
}

/**
 * Which page of a view holds a key, or nothing when it holds none.
 *
 * The panel is a document of pages, so finding a work means opening the view
 * that holds it, showing the page it is on, and scrolling to it. This is that
 * decision, kept out of the webview so a test can make it: a key is on the page
 * `view` puts it on, and no page at all when the view filters it out -- a cited
 * work under `Uncited`, or a key no longer in the bibliography.
 */
export function pageOf(
  pages: readonly ReferencesPage[],
  key: string,
): number | undefined {
  const at = pages.findIndex((page) =>
    page.page.some((item) => item.key === key),
  );

  return at < 0 ? undefined : at;
}

/** One view's grid, as the panel inserts it. */
export function grid(
  items: readonly ReferencesItem[],
  how: ReferencesView,
  pageSize = PAGE_SIZE,
): string {
  return view(items, how, pageSize)
    .map(
      (page, index) => `<section class="group" data-title="${escape(
        page.title,
      )}" data-page="${index}">
  <h2>${escape(page.title)} <span class="count">${page.page.length}</span></h2>
  <div class="grid">
${page.page.map(card).join('\n')}
  </div>
</section>`,
    )
    .join('\n');
}

/** One work as a card: what it is, and what a click inserts. */
export function card(item: ReferencesItem): string {
  const text = [
    item.key,
    item.title,
    item.authors,
    item.year,
    item.venue,
    item.pages,
    item.doi,
  ]
    .filter((part) => part !== undefined)
    .join(' ');

  const line = [item.authors, item.year, item.venue, item.pages]
    .filter((part) => part !== undefined && part.length > 0)
    .join(' · ');

  const doi =
    item.doi === undefined
      ? ''
      : `\n        <a class="doi" href="https://doi.org/${escape(
          item.doi,
        )}" title="Open ${escape(item.doi)}">${escape(item.doi)}</a>`;

  return `    <div class="card" data-key="${escape(item.key)}" data-cited="${
    item.cited ? 'true' : 'false'
  }" data-text="${escape(text)}" title="Insert [@${escape(item.key)}]">
      <div class="title">${escape(item.title ?? item.key)}</div>
      <div class="meta">
        ${line.length > 0 ? `<span class="line">${escape(line)}</span>` : ''}
        <code>[@${escape(item.key)}]</code>${doi}
      </div>
    </div>`;
}

/** Text as it may sit inside an HTML attribute or an element. */
function escape(text: string): string {
  return text
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}
