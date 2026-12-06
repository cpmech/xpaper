/**
 * The panel: what the pictures tab lists, in what order, and what it shows.
 */

import { strict as assert } from 'node:assert';
import { test } from 'node:test';

import { buildIndex } from '../src/index.ts';
import { groups, count, kinds, grid } from '../src/pictures.ts';
import { html } from '../src/panel.ts';
import type { Picture, Project } from '../src/project.ts';

const CONTENTS: Record<string, string> = {
  '/paper/01-a.md':
    '## Intro {#sec:intro}\n\n$$ x $$ {#eq:energy}\n\n![A plot <b>of</b> y.](figures/plot.svg){#fig:plot}\n',
  '/paper/02-b.md': '$$ y $$ {#eq:other}\n\nNo label here.\n',
};

function indexOf(pictures = new Map<string, Picture>()): ReturnType<typeof buildIndex> {
  const project: Project = {
    root: '/paper',
    configPath: '/paper/xpaper.toml',
    title: 'A Paper',
    files: [
      { path: '/paper/01-a.md', name: '01-a.md', section: 'section' },
      { path: '/paper/02-b.md', name: '02-b.md', section: 'section' },
    ],
    bibFiles: [],
    pictures,
    buildDir: '/paper/build',
    missing: [],
  };

  return buildIndex(project, (path) => CONTENTS[path]);
}

const PICTURES = new Map<string, Picture>([
  ['eq:energy', { image: 'equations/energy.svg', width: 100, height: 20 }],
  ['fig:plot', { image: 'figures/plot.svg', width: 200, height: 60 }],
]);

const ASSETS = {
  cspSource: 'vscode-resource:',
  nonce: 'abc123',
  imageUri: (image: string) => `webview:${image}`,
};

test('the gallery lists the pictures the project has, in document order', () => {
  const listed = groups(indexOf(PICTURES));

  assert.equal(count(listed), 2);
  assert.deepEqual(
    listed.map((group) => group.title),
    ['01-a.md'],
  );
  assert.deepEqual(
    listed[0]?.items.map((item) => [item.label, item.kind, item.image]),
    [
      ['eq:energy', 'Equation', 'equations/energy.svg'],
      ['fig:plot', 'Figure', 'figures/plot.svg'],
    ],
  );
  assert.deepEqual(kinds(listed), ['eq', 'fig']);
});

test('a label without a picture is not listed', () => {
  const listed = groups(indexOf(new Map([['eq:energy', PICTURES.get('eq:energy')!]])));

  assert.deepEqual(
    listed.flatMap((group) => group.items.map((item) => item.label)),
    ['eq:energy'],
  );
  assert.equal(count(groups(indexOf())), 0);
});

test('the document loads the pictures lazily and knows their labels', () => {
  const page = html({
    view: 'pictures',
    project: 'A Paper',
    assets: ASSETS,
    references: [],
    groups: groups(indexOf(PICTURES)),
  });

  assert.ok(page.includes('webview:equations/energy.svg'));
  assert.ok(page.includes('data-label="fig:plot"'));
  assert.ok(page.includes('loading="lazy"'));
  assert.ok(page.includes('01-a.md'));
  assert.ok(page.includes('nonce-abc123'));
  assert.ok(page.includes('@fig:plot'));
});

test('the panel carries both tabs, and opens on the one it was asked for', () => {
  const pictures = html({
    view: 'pictures',
    project: 'A Paper',
    assets: ASSETS,
    references: [],
    groups: groups(indexOf(PICTURES)),
  });
  const references = html({
    view: 'references',
    project: 'A Paper',
    assets: ASSETS,
    references: [],
    groups: groups(indexOf(PICTURES)),
  });

  assert.ok(pictures.includes('data-tab="pictures"'));
  assert.ok(pictures.includes('data-tab="references"'));
  assert.ok(pictures.includes('<div class="view" data-view="pictures">'));
  assert.ok(references.includes('<div class="view" data-view="references">'));
  assert.equal(
    references.includes('<div class="view" data-view="pictures">'),
    false,
  );
});

test('the references tab carries the bibliography and what a click inserts', () => {
  const page = html({
    view: 'references',
    project: 'A Paper',
    assets: ASSETS,
    references: [
      {
        key: 'aravas:23',
        type: 'article',
        title: 'Gradient plasticity',
        authors: 'Aravas et al.',
        surname: 'Aravas',
        year: '2023',
        cited: true,
      },
      {
        key: 'anon:99',
        type: 'inproceedings',
        title: 'Zeta Without An Author',
        cited: false,
      },
    ],
    groups: groups(indexOf(PICTURES)),
  });

  assert.ok(page.includes('data-key="aravas:23"'));
  assert.ok(page.includes('[@aravas:23]'));
  assert.ok(page.includes('Uncited (1)'));
  assert.ok(page.includes('data-order="year"'));
  assert.ok(page.includes('data-order="uncited"'));
  assert.ok(page.includes('data-key="anon:99"'));
});

test('text from the document cannot escape into the page', () => {
  const page = html({
    view: 'pictures',
    project: 'A <Paper>',
    assets: { ...ASSETS, imageUri: (image) => image },
    references: [],
    groups: groups(indexOf(PICTURES)),
  });

  assert.ok(page.includes('A plot &lt;b&gt;of&lt;/b&gt; y.'));
  assert.equal(page.includes('<b>'), false);
  assert.ok(page.includes('A &lt;Paper&gt; references'));
});

test('an empty gallery says so without breaking the page', () => {
  const page = html({
    view: 'pictures',
    project: 'A Paper',
    assets: { ...ASSETS, imageUri: (image) => image },
    references: [],
    groups: [],
  });

  assert.ok(page.includes('<span class="count" id="shown">0</span>'));
  assert.ok(page.includes('type="search"'));
  assert.equal(page.includes('class="card"'), false);
  assert.ok(page.includes('Nothing drawn yet'));
});

test('a picture grid is the same document the panel inserts', () => {
  const listed = groups(indexOf(PICTURES));
  const inserted = grid(listed, ASSETS);

  assert.ok(inserted.includes('webview:equations/energy.svg'));
  assert.ok(inserted.includes('data-file="/paper/01-a.md"'));
});
