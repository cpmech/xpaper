/**
 * The workspace index: labels, uses, and bibliography keys across a paper.
 */

import { strict as assert } from 'node:assert';
import { test } from 'node:test';

import { buildIndex, describeLabel, labelsFor, problems } from '../src/index.ts';
import type { Project } from '../src/project.ts';

function projectOf(
  contents: Record<string, string>,
  document: string[] = Object.keys(contents).filter((path) => path.endsWith('.md')),
): {
  project: Project;
  read: (path: string) => string | undefined;
} {
  const project: Project = {
    root: '/paper',
    configPath: '/paper/xpaper.toml',
    title: 'A Paper',
    files: document.map((path) => ({
      path,
      name: path.split('/').pop() ?? path,
      section: 'section',
    })),
    bibFiles: Object.keys(contents).filter((path) => path.endsWith('.bib')),
    pictures: new Map(),
    buildDir: '/paper/build',
    missing: [],
  };

  return { project, read: (path) => contents[path] };
}

test('indexes definitions and uses across the document', () => {
  const { project, read } = projectOf({
    '/paper/01-a.md': '$$ x $$ {#eq:one}\n\nsee @eq:one and [@hughes:83]\n',
    '/paper/02-b.md': '# Method {#sec:two}\n\nsee @sec:two\n',
    '/paper/references.bib': '@article{hughes:83, title={A Paper}, year={1983}}\n',
  });

  const index = buildIndex(project, read);
  assert.deepEqual([...index.definitions.keys()].sort(), ['eq:one', 'sec:two']);
  assert.deepEqual([...index.references.keys()].sort(), ['eq:one', 'sec:two']);
  assert.deepEqual([...index.citations.keys()], ['hughes:83']);
  assert.deepEqual([...index.bib.keys()], ['hughes:83']);
  assert.equal(index.files.length, 2);
});

test('a file that is not part of the document is not indexed', () => {
  const { project, read } = projectOf(
    {
      '/paper/01-a.md': 'see @eq:nowhere\n',
      '/paper/scratch.md': 'see @eq:elsewhere\n',
    },
    ['/paper/01-a.md'],
  );

  const index = buildIndex(project, read);
  assert.deepEqual([...index.references.keys()], ['eq:nowhere']);
});

test('orders labels with the current file first', () => {
  const { project, read } = projectOf({
    '/paper/01-a.md': '$$ x $$ {#eq:first}\n',
    '/paper/02-b.md': '$$ y $$ {#eq:second}\n',
  });

  const index = buildIndex(project, read);
  assert.deepEqual(
    labelsFor(index, '/paper/02-b.md').map((d) => d.label),
    ['eq:second', 'eq:first'],
  );
  assert.deepEqual(
    labelsFor(index, undefined).map((d) => d.label),
    ['eq:first', 'eq:second'],
  );
});

test('describes a label for a completion item', () => {
  const { project, read } = projectOf({
    '/paper/01-a.md': '![A plot.](figures/x.svg){#fig:plot}\n',
  });

  const index = buildIndex(project, read);
  const definition = [...index.definitions.values()].flat()[0];
  assert.ok(definition);
  assert.equal(describeLabel(definition, project), 'Figure — A plot.');
});

test('reports a reference that no label defines', () => {
  const { project, read } = projectOf({
    '/paper/01-a.md': '$$ x $$ {#eq:energy}\n\nsee @eq:enrgy\n',
  });

  const index = buildIndex(project, read);
  const found = problems(index);
  assert.equal(found.length, 1);
  assert.match(found[0]?.message ?? '', /no label defines eq:enrgy/);
  assert.match(found[0]?.message ?? '', /energy/);

  const text = '$$ x $$ {#eq:energy}\n\nsee @eq:enrgy\n';
  assert.equal(text.slice(found[0]?.start, found[0]?.end), '@eq:enrgy');
});

test('reports a citation that no .bib entry defines, when a .bib is in reach', () => {
  const { project, read } = projectOf({
    '/paper/01-a.md': 'see [@hughes:83] and [@hughes:38]\n',
    '/paper/references.bib': '@article{hughes:83, title={A Paper}}\n',
  });

  const index = buildIndex(project, read);
  const found = problems(index);
  assert.equal(found.length, 1);
  assert.match(found[0]?.message ?? '', /no \.bib entry for hughes:38/);

  const text = 'see [@hughes:83] and [@hughes:38]\n';
  assert.equal(text.slice(found[0]?.start, found[0]?.end), 'hughes:38');
});

test('without a bibliography, a citation is not a false alarm', () => {
  const { project, read } = projectOf({
    '/paper/01-a.md': 'see [@hughes:83]\n',
  });

  assert.deepEqual(problems(buildIndex(project, read)), []);
});

test('reports a label written twice, but not an unattributed heading', () => {
  const twice = projectOf({
    '/paper/01-a.md': '$$ x $$ {#eq:dup}\n',
    '/paper/02-b.md': '$$ y $$ {#eq:dup}\n',
  });

  const found = problems(buildIndex(twice.project, twice.read));
  assert.equal(found.length, 1);
  assert.match(found[0]?.message ?? '', /eq:dup is already defined/);
  assert.equal(found[0]?.file, '/paper/02-b.md');

  const headings = projectOf({
    '/paper/01-a.md': '## Introduction\n',
    '/paper/02-b.md': '## Introduction\n',
  });
  assert.deepEqual(problems(buildIndex(headings.project, headings.read)), []);
});

test('a diagnostic can be turned off', () => {
  const { project, read } = projectOf({
    '/paper/01-a.md': 'see @eq:nowhere and [@nobody:00]\n',
    '/paper/references.bib': '@article{hughes:83, title={A Paper}}\n',
  });

  const index = buildIndex(project, read);
  assert.equal(problems(index).length, 2);
  assert.equal(
    problems(index, { unresolvedReferences: false, unresolvedCitations: false }).length,
    0,
  );
});
