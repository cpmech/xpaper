/**
 * The VS Code extension glue, run against the mock editor.
 */

import { strict as assert } from 'node:assert';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, before, test } from 'node:test';

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === 'vscode') {
      return {
        url: new URL('./vscode-mock.mjs', import.meta.url).href,
        shortCircuit: true,
      };
    }
    return nextResolve(specifier, context);
  },
});

const mock: any = await import('./vscode-mock.mjs');
const { activate } = await import('../src/extension.ts');

const created: string[] = [];

after(() => {
  for (const dir of created) {
    rmSync(dir, { recursive: true, force: true });
  }
});

const PAPER: Record<string, string> = {
  'xpaper.toml': [
    '[project]',
    'title = "A Research Paper"',
    '',
    '[[authors]]',
    'name = "Ada M. Lovelace"',
    '',
    '[paper]',
    'journal = "elsevier"',
    '',
  ].join('\n'),
  'references.bib': [
    '@Article{aravas:23,',
    '  author = {Aravas, N.}',
    '  title = {On the numerical integration}',
    '  year = {2023}',
    '}',
    '',
  ].join('\n'),
  'build/references.bib': [
    '@Article{aravas:23,',
    '  author = {Aravas, N.}',
    '  title = {On the numerical integration}',
    '  year = {2023}',
    '}',
    '',
  ].join('\n'),
  '01-intro.md': [
    '# Introduction {#sec:introduction}',
    '',
    '$$ a = b $$ {#eq:one}',
    '',
    '$$ c = d $$ {#',
    '',
    'See @eq:two and @eq:missing, as [@aravas:23] and [@nobody:00] show.',
    '',
  ].join('\n'),
  '02-more.md': '$$ c = d $$ {#eq:two}\n',
};

let root: string;

before(() => {
  root = mkdtempSync(join(tmpdir(), 'xpaper-extension-'));
  created.push(root);

  for (const [path, contents] of Object.entries(PAPER)) {
    const absolute = join(root, path);
    mkdirSync(dirname(absolute), { recursive: true });
    writeFileSync(absolute, contents);
  }

  mock.workspace.workspaceFolders = [{ uri: mock.Uri.file(root) }];
  activate({ subscriptions: [] } as unknown as Parameters<typeof activate>[0]);
});

function documentOf(relativePath: string): {
  uri: { fsPath: string; scheme: string };
  getText: () => string;
  offsetAt: (position: { line: number; character: number }) => number;
  positionAt: (offset: number) => { line: number; character: number };
} {
  const path = join(root, relativePath);
  const text = PAPER[relativePath] as string;
  const starts = [0];
  for (let i = 0; i < text.length; i += 1) {
    if (text[i] === '\n') {
      starts.push(i + 1);
    }
  }

  const lineAt = (offset: number): number => {
    let line = 0;
    while (line + 1 < starts.length && (starts[line + 1] as number) <= offset) {
      line += 1;
    }
    return line;
  };

  return {
    uri: mock.Uri.file(path),
    getText: () => text,
    offsetAt: (position) => (starts[position.line] ?? text.length) + position.character,
    positionAt: (offset) => ({ line: lineAt(offset), character: offset - (starts[lineAt(offset)] as number) }),
  };
}

function endOf(
  relativePath: string,
  needle: string,
): { line: number; character: number } {
  const text = PAPER[relativePath] as string;
  const offset = text.indexOf(needle) + needle.length;
  const before = text.slice(0, offset);
  const line = before.split('\n').length - 1;
  const lineStart = before.lastIndexOf('\n') + 1;
  return { line, character: offset - lineStart };
}

test('the extension registers its providers for an xpaper workspace', () => {
  assert.ok(mock.registered.completion, 'completion provider');
  assert.ok(mock.registered.definition, 'definition provider');
  assert.ok(mock.registered.hover, 'hover provider');
  assert.ok(mock.registered.diagnostics, 'diagnostic collection');
  assert.ok(mock.registered.commands.has('xpaper.reindex'));
  assert.ok(mock.registered.commands.has('xpaper.openGallery'));
  assert.ok(mock.registered.commands.has('xpaper.openBibliography'));
});

test('each command opens the panel on its own tab without duplicate bib cards', async () => {
  mock.window.activeTextEditor = {
    document: documentOf('01-intro.md'),
    selection: { active: { line: 0, character: 0 } },
  };

  const pictures = await mock.registered.commands.get('xpaper.openGallery')();
  const panel = mock.registered.panels.at(-1);

  assert.equal(typeof pictures, 'number');
  assert.match(panel.webview.html, /<title>A Research Paper references<\/title>/);
  assert.match(panel.webview.html, /data-view="pictures">/);
  assert.match(panel.webview.html, /data-tab="references"/);

  const works = await mock.registered.commands.get('xpaper.openBibliography')();
  assert.equal(works, 1, 'deduplicated single key across root/build bibs');
  assert.match(panel.webview.html, /data-view="references">/);
  assert.match(panel.webview.html, /data-key="aravas:23"/);
  assert.match(panel.webview.html, /\[@aravas:23\]/);
});

test('clicking a card inserts its key, or reveals its label', async () => {
  const inserted: string[] = [];
  mock.window.activeTextEditor = {
    document: documentOf('01-intro.md'),
    selection: { active: { line: 0, character: 0 } },
    edit: (change: (edit: unknown) => void) =>
      change({ insert: (_at: unknown, text: string) => inserted.push(text) }),
  };

  await mock.registered.commands.get('xpaper.openBibliography')();
  const panel = mock.registered.panels.at(-1);

  panel.receive({ type: 'insert', key: 'aravas:23' });
  await Promise.resolve();
  assert.deepEqual(inserted, ['[@aravas:23]'], 'a citation key');

  panel.receive({ type: 'insert', label: 'eq:two' });
  await Promise.resolve();
  assert.deepEqual(inserted, ['[@aravas:23]', '@eq:two'], 'a label reference');
});

test('the work under the cursor is found in the panel', async () => {
  const document = documentOf('01-intro.md');
  const text = document.getText();
  const offset = text.indexOf('aravas:23') + 3;

  mock.window.activeTextEditor = {
    document,
    selection: { active: document.positionAt(offset) },
  };

  const shown = await mock.registered.commands.get('xpaper.findWork')();
  const panel = mock.registered.panels.at(-1);
  const before = panel.sent.length;

  assert.equal(shown, 1);
  assert.match(panel.webview.html, /data-view="references">/);
  assert.match(panel.webview.html, /data-key="aravas:23"/);

  await new Promise((resolve) => setTimeout(resolve, 150));
  assert.deepEqual(panel.sent.slice(before), [
    { type: 'reveal-key', key: 'aravas:23' },
  ]);
});

test('a cursor that is in no citation says so and opens nothing', async () => {
  const document = documentOf('01-intro.md');
  const before = mock.registered.panels.length;

  mock.window.activeTextEditor = {
    document,
    selection: { active: document.positionAt(document.getText().indexOf('eq:two')) },
  };

  assert.equal(await mock.registered.commands.get('xpaper.findWork')(), 0);
  assert.match(
    mock.registered.messages.at(-1) ?? '',
    /put the cursor on a citation key/,
  );
  assert.equal(mock.registered.panels.length, before, 'no panel was opened');
});

test('completion offers the labels of the document', () => {
  const document = documentOf('01-intro.md');
  const items = mock.registered.completion!.provideCompletionItems(
    document,
    endOf('01-intro.md', '@eq:'),
  );

  assert.ok(Array.isArray(items));
  assert.deepEqual(
    items.map((item: any) => item.insertText),
    ['eq:one', 'eq:two'],
  );

  const text = PAPER['01-intro.md'] as string;
  const range = items[0].range;
  assert.equal(range.start.line, range.end.line);
  assert.equal(
    text.slice(range.start.character, range.end.character).length,
    3,
  );
  assert.equal(items[0].detail, 'Equation — 01-intro.md');
});

test('completion offers eq: on display math attributes and sec:<slug> on headings', () => {
  const document = documentOf('01-intro.md');
  const eqItems = mock.registered.completion!.provideCompletionItems(
    document,
    endOf('01-intro.md', '$$ c = d $$ {#'),
  );
  assert.deepEqual(
    eqItems.map((item: any) => item.insertText),
    ['eq:'],
  );

  const secItems = mock.registered.completion!.provideCompletionItems(
    document,
    endOf('01-intro.md', '# Introduction {#'),
  );
  assert.deepEqual(
    secItems.map((item: any) => item.insertText),
    ['sec:introduction'],
  );
});

test('completion offers the keys from the bibliography without duplicates', () => {
  const document = documentOf('01-intro.md');
  const items = mock.registered.completion!.provideCompletionItems(
    document,
    endOf('01-intro.md', '[@'),
  );

  assert.deepEqual(
    items.filter((item: any) => item.label === 'aravas:23').map((item: any) => item.label),
    ['aravas:23'],
  );
});

test('go to definition crosses files', () => {
  const document = documentOf('01-intro.md');
  const locations = mock.registered.definition!.provideDefinition(
    document,
    endOf('01-intro.md', '@eq:two'),
  );

  assert.equal(locations.length, 1);
  assert.equal(locations[0].uri.fsPath, join(root, '02-more.md'));
  assert.equal(locations[0].range.start.line, 0);
});

test('go to definition does nothing for a key nothing defines', () => {
  const document = documentOf('01-intro.md');
  assert.deepEqual(
    mock.registered.definition!.provideDefinition(
      document,
      endOf('01-intro.md', '@eq:missing'),
    ),
    [],
  );
});

test('hover describes a reference and a citation', () => {
  const document = documentOf('01-intro.md');

  const reference = mock.registered.hover!.provideHover(
    document,
    endOf('01-intro.md', '@eq:two'),
  );
  assert.match(reference.contents.value, /Equation/);
  assert.match(reference.contents.value, /02-more\.md/);

  const citation = mock.registered.hover!.provideHover(
    document,
    endOf('01-intro.md', '[@aravas:23'),
  );
  assert.match(citation.contents.value, /aravas:23/);
  assert.match(citation.contents.value, /Aravas/);
});

test('the diagnostics report unresolved references and citations', () => {
  const path = join(root, '01-intro.md');
  const items = mock.registered.diagnostics!.entries.get(path) ?? [];

  assert.deepEqual(
    items.map((diagnostic: any) => diagnostic.message),
    [
      'no label defines eq:missing.',
      'no .bib entry for nobody:00.',
    ],
  );
  assert.ok(items.every((diagnostic: any) => diagnostic.source === 'xpaper'));

  const text = PAPER['01-intro.md'] as string;
  const lines = text.split('\n');
  for (const diagnostic of items) {
    const line = lines[diagnostic.range.start.line] as string;
    assert.match(
      line.slice(diagnostic.range.start.character, diagnostic.range.end.character),
      /eq:missing|nobody:00/,
    );
  }
});

test('the reindex command reports what it found', async () => {
  await mock.registered.commands.get('xpaper.reindex')();
  assert.match(
    mock.registered.messages.at(-1) ?? '',
    /3 labels, 2 references, 2 citations, 1 bibliography keys/,
  );
});

test('the pictures watcher is started once, however often it is asked for', () => {
  mock.window.activeTextEditor = {
    document: documentOf('01-intro.md'),
    selection: { active: { line: 0, character: 0 } },
  };

  const watch = mock.registered.commands.get('xpaper.watchPictures') as () => void;
  const before = mock.registered.terminalsCreated;

  watch();
  watch();

  assert.equal(
    mock.registered.terminalsCreated - before,
    1,
    'one terminal for two asks',
  );
  assert.deepEqual(mock.registered.terminals.get('xpaper pictures'), [
    'xpaper pictures --watch',
  ]);
  assert.match(
    mock.registered.messages.at(-1) ?? '',
    /already running/,
  );
});
