/**
 * Reading an xpaper project from `xpaper.toml`.
 */

import { strict as assert } from 'node:assert';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';

import { findConfig, loadProject } from '../src/project.ts';

const created: string[] = [];

after(() => {
  for (const dir of created) {
    rmSync(dir, { recursive: true, force: true });
  }
});

/** A temporary project: paths to contents, written under a fresh directory. */
function fixture(files: Record<string, string>): string {
  const root = mkdtempSync(join(tmpdir(), 'xpaper-vscode-'));
  created.push(root);

  for (const [path, contents] of Object.entries(files)) {
    const absolute = join(root, path);
    mkdirSync(dirname(absolute), { recursive: true });
    writeFileSync(absolute, contents);
  }

  return root;
}

const PAPER = {
  'xpaper.toml': `
[project]
title = "A Numerical Study"

[[authors]]
name = "Ada M. Lovelace"

[paper]
journal = "elsevier"
appendix-from = 9
`,
  'references.bib': '@article{z:9, title={Z}}\n',
  '01-intro.md': '# Introduction\n',
  '02-method.md': '# Method\n',
  '09-appendix.md': '# Appendix A\n',
  '10-more-appendix.md': '# Appendix B\n',
  'README.md': 'not numbered\n',
  'notes/scratch.md': 'not at the root\n',
};

test('a paper discovers its numbered sections and appendices, in numeric order', () => {
  const root = fixture(PAPER);
  const load = loadProject(join(root, 'xpaper.toml'));
  assert.ok(load.ok, load.ok ? '' : load.error);

  const project = load.project;
  assert.equal(project.title, 'A Numerical Study');
  assert.deepEqual(
    project.files.map((file) => [file.section, file.name]),
    [
      ['section', '01-intro.md'],
      ['section', '02-method.md'],
      ['appendix', '09-appendix.md'],
      ['appendix', '10-more-appendix.md'],
    ],
  );
  assert.deepEqual(project.bibFiles, [join(root, 'references.bib')]);
});

test('the title accepts either a string or an array of lines', () => {
  const root = fixture({
    ...PAPER,
    'xpaper.toml': '[project]\ntitle = ["Line One", "Line Two"]\n[paper]\njournal = "wiley"\n',
  });
  const load = loadProject(join(root, 'xpaper.toml'));
  assert.ok(load.ok, load.ok ? '' : load.error);
  assert.equal(load.project.title, 'Line One Line Two');
});

test('bibliography reads local references.bib and falls back to build/references.bib', () => {
  const onlyBuild = fixture({
    'xpaper.toml': '[project]\ntitle = "Paper"\n',
    '01-intro.md': '# Intro\n',
    'build/references.bib': '@article{b:1}\n',
  });
  const loadBuild = loadProject(join(onlyBuild, 'xpaper.toml'));
  assert.ok(loadBuild.ok);
  assert.deepEqual(loadBuild.project.bibFiles, [join(onlyBuild, 'build/references.bib')]);

  const both = fixture({
    'xpaper.toml': '[project]\ntitle = "Paper"\n',
    '01-intro.md': '# Intro\n',
    'references.bib': '@article{a:1}\n',
    'build/references.bib': '@article{b:1}\n',
  });
  const loadBoth = loadProject(join(both, 'xpaper.toml'));
  assert.ok(loadBoth.ok);
  assert.deepEqual(loadBoth.project.bibFiles, [
    join(both, 'references.bib'),
    join(both, 'build/references.bib'),
  ]);
});

test('every path resolves against the configuration, not the caller', () => {
  const root = fixture(PAPER);
  const load = loadProject(join(root, 'xpaper.toml'));
  assert.ok(load.ok);
  assert.equal(load.project.root, root);
  assert.equal(load.project.buildDir, join(root, 'build'));
  assert.ok(load.project.files.every((file) => file.path.startsWith(root)));
});

test('settings the extension does not know are tolerated', () => {
  const root = fixture({
    ...PAPER,
    'xpaper.toml': `${PAPER['xpaper.toml']}\n[future]\nsomething = "else"\n`,
  });

  const load = loadProject(join(root, 'xpaper.toml'));
  assert.ok(load.ok, load.ok ? '' : load.error);
  assert.equal(load.project.files.length, 4);
});

test('findConfig walks up from a nested directory', () => {
  const root = fixture(PAPER);
  mkdirSync(join(root, 'figures'), { recursive: true });
  const found = findConfig(join(root, 'figures'));
  assert.equal(found, join(root, 'xpaper.toml'));

  const orphan = fixture({ 'loose.md': '# Nothing\n' });
  assert.equal(findConfig(orphan), undefined);
});

test('a broken configuration reports the file', () => {
  const root = fixture({ 'xpaper.toml': 'this is = not toml\n' });
  const load = loadProject(join(root, 'xpaper.toml'));
  assert.equal(load.ok, false);
  assert.match(load.ok ? '' : load.error, /cannot parse/);
  assert.match(load.ok ? '' : load.error, /xpaper\.toml/);
});

test('the pictures of the equations and the figures are read from the build directory', () => {
  const root = fixture({
    ...PAPER,
    'build/equations.toml': `
engine = "pdflatex"
generated = 1

[[pictures]]
label = "eq:energy"
file = "01-intro.md"
image = "equations/energy.svg"
hash = "7"
width = 10.0
height = 2.5

[[pictures]]
label = "eq:gone"
file = "01-intro.md"
image = "equations/gone.svg"
hash = "8"
width = 10.0
height = 2.5
`,
    'build/equations/energy.svg': '<svg width="10pt" height="2pt"></svg>\n',
    'build/figures.toml': `
generated = 1

[[pictures]]
label = "fig:plot"
file = "01-intro.md"
image = "figures/plot.svg"
hash = "9"
width = 20.0
height = 5.0
`,
    'build/figures/plot.svg': '<svg width="20pt" height="5pt"></svg>\n',
  });

  const load = loadProject(join(root, 'xpaper.toml'));
  assert.ok(load.ok, load.ok ? '' : load.error);

  assert.deepEqual([...load.project.pictures], [
    ['eq:energy', { image: 'equations/energy.svg', width: 10, height: 2.5 }],
    ['fig:plot', { image: 'figures/plot.svg', width: 20, height: 5 }],
  ]);
});

test('a project that has never drawn a picture has none', () => {
  const load = loadProject(join(fixture(PAPER), 'xpaper.toml'));
  assert.ok(load.ok, load.ok ? '' : load.error);
  assert.equal(load.project.pictures.size, 0);
});

test('a truncated index is a missing index, not a broken project', () => {
  const root = fixture({
    ...PAPER,
    'build/equations.toml': 'engine = "pdflatex"\n[[equations]\nlabel = "eq:x"',
  });

  const load = loadProject(join(root, 'xpaper.toml'));
  assert.ok(load.ok, load.ok ? '' : load.error);
  assert.equal(load.project.pictures.size, 0);
});
