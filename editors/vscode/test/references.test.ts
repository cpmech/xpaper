/**
 * The references tab: what it lists, in what order, and what a card shows.
 *
 * The panel is a window and cannot be driven headlessly, so the test is over the
 * halves that can be: the cards built from the index, the views they are put in,
 * and the HTML the panel is handed.
 */

import { strict as assert } from 'node:assert';
import { test } from 'node:test';

import { parseBib } from '../src/bib.ts';
import { buildIndex } from '../src/index.ts';
import { references, view, pageOf, grid, card } from '../src/references.ts';
import type { ReferencesItem } from '../src/references.ts';
import type { Project } from '../src/project.ts';

const BIB = String.raw`
@inproceedings{allgower:03,
  author    = {Allgower, Eugene L. and Georg, Kurt},
  title     = {Introduction to Numerical Continuation Methods},
  publisher = {Society for Industrial and Applied Mathematics},
  year      = {2003},
  doi       = {10.1137/1.9780898719154},
}

@article{aravas:23,
  author  = {Aravas, N. and Xenos, S.},
  title   = {Implicit and explicit gradient plasticity models},
  journal = {International Journal of Solids and Structures},
  volume  = {281},
  pages   = {112415},
  doi     = {10.1016/j.ijsolstr.2023.112415},
  year    = {2023},
}

@techreport{anon:99,
  title     = {Zeta Without An Author},
  publisher = {Nobody},
  year      = {1999},
}
`;

const SECTION =
  'A citation [@aravas:23] and a locator [@allgower:03, p. 124].\n';

/** An index of one section that cites two of the three works. */
function indexOf(): ReturnType<typeof buildIndex> {
  const project: Project = {
    root: '/paper',
    configPath: '/paper/xpaper.toml',
    title: 'A Paper',
    files: [{ path: '/paper/01-a.md', name: '01-a.md', section: 'section' }],
    bibFiles: ['/paper/references.bib'],
    pictures: new Map(),
    buildDir: '/paper/build',
    missing: [],
  };

  const contents: Record<string, string> = {
    '/paper/01-a.md': SECTION,
    '/paper/references.bib': BIB,
  };

  return buildIndex(project, (path) => contents[path]);
}

function item(overrides: Partial<ReferencesItem>): ReferencesItem {
  return {
    key: 'key',
    type: 'article',
    title: 'A title',
    authors: 'Someone',
    surname: 'Someone',
    year: '2000',
    cited: false,
    ...overrides,
  };
}

test('the tab lists every key of the bibliography, and only those', () => {
  const listed = references(indexOf());

  assert.deepEqual(
    listed.map((entry) => entry.key),
    ['allgower:03', 'aravas:23', 'anon:99'],
  );
});

test('a work the document cites is marked as cited, and one it does not is not', () => {
  const listed = references(indexOf());
  const byKey = new Map(listed.map((entry) => [entry.key, entry]));

  assert.equal(byKey.get('aravas:23')?.cited, true);
  assert.equal(byKey.get('allgower:03')?.cited, true);
  assert.equal(byKey.get('anon:99')?.cited, false);
});

test('a card carries the fields the entry has: authors, year, venue, pages, DOI', () => {
  const aravas = references(indexOf()).find((entry) => entry.key === 'aravas:23');

  assert.equal(aravas?.authors, 'Aravas et al.');
  assert.equal(aravas?.surname, 'Aravas');
  assert.equal(aravas?.year, '2023');
  assert.equal(aravas?.venue, 'International Journal of Solids and Structures');
  assert.equal(aravas?.pages, '112415');
  assert.equal(aravas?.doi, '10.1016/j.ijsolstr.2023.112415');
});

test('the default order is author surname A-Z, with surname-initial pages', () => {
  const pages = view(references(indexOf()), 'author');

  // `anon:99` has no author, so it files under its title, which begins with
  // `Z`: a work without an author still has a place on the shelf.
  assert.deepEqual(
    pages.map((page) => page.title),
    ['A', 'Z'],
  );
  assert.deepEqual(
    pages.flatMap((page) => page.page.map((entry) => entry.key)),
    ['allgower:03', 'aravas:23', 'anon:99'],
  );
});

test('a work with no author files under its title instead of nowhere', () => {
  const pages = view(
    [item({ key: 'anon', surname: undefined, title: 'Zeta' })],
    'author',
  );

  assert.deepEqual(
    pages.map((page) => page.title),
    ['Z'],
  );
});

test('the year view puts the newest decade first and a work with no year last', () => {
  const pages = view(
    [
      item({ key: 'old', year: '1994' }),
      item({ key: 'new', year: '2003' }),
      item({ key: 'none', year: undefined }),
    ],
    'year',
  );

  assert.deepEqual(
    pages.map((page) => [page.title, page.page.map((entry) => entry.key)]),
    [
      ['2000s', ['new']],
      ['1990s', ['old']],
      ['?', ['none']],
    ],
  );
});

test('the uncited view holds only the works no citation names', () => {
  const pages = view(references(indexOf()), 'uncited');

  assert.deepEqual(
    pages.flatMap((page) => page.page.map((entry) => entry.key)),
    ['anon:99'],
  );
  assert.equal(pages[0]?.title, 'Uncited — 1');
});

test('the uncited view says how many there are, and pages them', () => {
  const items = Array.from({ length: 61 }, (_, index) =>
    item({ key: `key:${index}` }),
  );
  const pages = view(items, 'uncited', 60);

  assert.deepEqual(
    pages.map((page) => [page.title, page.page.length]),
    [
      ['Uncited — 61', 60],
      ['Uncited', 1],
    ],
  );
});

test('a long view is broken into pages a reader can take in', () => {
  const items = Array.from({ length: 12 }, (_, index) =>
    item({ key: `key:${index}`, surname: 'Author', year: '2000' }),
  );
  const pages = view(items, 'author', 5);

  assert.deepEqual(
    pages.map((page) => page.page.length),
    [5, 5, 2],
  );
  // Every page of a heading names it, so the grid reads as a shelf either way.
  assert.deepEqual(
    pages.map((page) => page.title),
    ['A', 'A', 'A'],
  );
});

test('a card is found on exactly one page of the view that is open', () => {
  // Twelve works, five to a page: three pages of the same heading.
  const items = Array.from({ length: 12 }, (_, index) =>
    item({
      key: `key:${index}`,
      surname: 'Author',
      year: `200${index.toString().padStart(2, '0')}`,
    }),
  );
  const pages = view(items, 'author', 5);

  assert.equal(pageOf(pages, 'key:0'), 0);
  assert.equal(pageOf(pages, 'key:4'), 0);
  assert.equal(pageOf(pages, 'key:5'), 1);
  assert.equal(pageOf(pages, 'key:11'), 2);
  // A key no page holds, which is what a stale key looks like.
  assert.equal(pageOf(pages, 'nothing'), undefined);
});

test('a work is found on its page whatever order is open', () => {
  const items = references(indexOf());

  const byAuthor = pageOf(view(items, 'author'), 'anon:99');
  const byYear = pageOf(view(items, 'year'), 'anon:99');
  const uncited = pageOf(view(items, 'uncited'), 'anon:99');

  assert.equal(typeof byAuthor, 'number');
  assert.equal(typeof byYear, 'number');
  assert.equal(typeof uncited, 'number');
  // `aravas:23` is cited, so the uncited view does not hold it.
  assert.equal(pageOf(view(items, 'uncited'), 'aravas:23'), undefined);
});

test('a card shows what a click inserts and links the DOI out', () => {
  const aravas = references(indexOf()).find((entry) => entry.key === 'aravas:23');
  const page = grid([aravas as ReferencesItem], 'author');

  assert.ok(page.includes('data-key="aravas:23"'), 'the key');
  assert.ok(page.includes('[@aravas:23]'), 'what a click inserts');
  assert.ok(page.includes('Aravas et al.'), 'the authors');
  assert.ok(page.includes('2023'), 'the year');
  assert.ok(page.includes('112415'), 'the pages');
  assert.ok(
    page.includes('href="https://doi.org/10.1016/j.ijsolstr.2023.112415"'),
    'the DOI as a link out',
  );
});

test('a card with no DOI has no link, and no year no year', () => {
  const page = card(item({ key: 'anon:99', doi: undefined, year: undefined }));

  assert.equal(page.includes('doi.org'), false, 'no DOI link');
  assert.equal(page.includes('undefined'), false, 'no missing field printed');
  assert.ok(page.includes('[@anon:99]'), 'the key is still what a click inserts');
});

test('text from the entry cannot escape into the page', () => {
  const page = card(
    item({
      key: 'x&y',
      title: 'A <b>title</b>',
      authors: 'A & B',
      doi: '10.1/<script>',
    }),
  );

  assert.ok(page.includes('A &lt;b&gt;title&lt;/b&gt;'), 'the title is escaped');
  assert.equal(page.includes('<b>'), false);
  assert.ok(page.includes('data-key="x&amp;y"'), 'the key in its attribute');
  assert.equal(page.includes('<script>'), false);
});
