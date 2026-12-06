/**
 * Completion: where a key can be typed, and what to offer there.
 */

import { strict as assert } from 'node:assert';
import { test } from 'node:test';

import {
  completionAt,
  completionsFor,
  equationPrefix,
  headingSlug,
  sectionPrefix,
} from '../src/complete.ts';
import { buildIndex } from '../src/index.ts';
import type { Picture, Project } from '../src/project.ts';

test('completes a bare reference after @', () => {
  const text = 'see @eq:p';
  const request = completionAt(text, text.length);
  assert.deepEqual(request, {
    wanted: 'labels',
    prefix: 'eq:p',
    replace: { start: 5, end: 9 },
  });
});

test('completes a bare reference with an empty prefix', () => {
  const request = completionAt('see @', 5);
  assert.equal(request?.wanted, 'labels');
  assert.equal(request?.prefix, '');
});

test('a full stop ends the key but is not part of it', () => {
  const text = 'see @eq:x.';
  const request = completionAt(text, text.length);
  assert.equal(request?.prefix, 'eq:x');
  assert.deepEqual(request?.replace, { start: 5, end: 9 });

  assert.equal(completionAt('see @eq:x ', 10), undefined);
});

test('a namespace colon is part of what is being typed', () => {
  const text = 'see @eq:';
  const request = completionAt(text, text.length);
  assert.equal(request?.prefix, 'eq:');
  assert.equal(request?.wanted, 'labels');
  assert.deepEqual(request?.replace, { start: 5, end: 8 });
});

test('an email address is not a reference', () => {
  assert.equal(completionAt('mail a@exam', 11), undefined);
});

test('a label can be completed inside brackets', () => {
  const text = 'as [@eq:p';
  assert.deepEqual(completionAt(text, text.length), {
    wanted: 'labels',
    prefix: 'eq:p',
    replace: { start: 5, end: 9 },
  });
});

test('brackets choose between labels and citations', () => {
  assert.equal(completionAt('[@', 2)?.wanted, 'both');
  assert.equal(completionAt('[@e', 3)?.wanted, 'both');
  assert.equal(completionAt('[@eq:p', 6)?.wanted, 'labels');
  assert.equal(completionAt('[@hughes:8', 10)?.wanted, 'citations');
});

test('a bracketed group with two keys completes the second', () => {
  const text = '[@a; @eq:o';
  const request = completionAt(text, text.length);
  assert.equal(request?.prefix, 'eq:o');
  assert.equal(text.slice(request?.replace.start, request?.replace.end), 'eq:o');
});

test('a separator with no marker yet offers nothing', () => {
  assert.equal(completionAt('[@a; ', 5), undefined);
});

test('the raw LaTeX commands complete too', () => {
  const cite = completionAt('see \\cite{arav', 14);
  assert.equal(cite?.wanted, 'citations');
  assert.equal(cite?.prefix, 'arav');
  assert.equal(cite?.replace.start, 10);

  const list = 'see \\citep[][p. 3]{a:1, hug';
  const second = completionAt(list, list.length);
  assert.equal(second?.prefix, 'hug');
  assert.equal(second?.wanted, 'citations');

  const reference = completionAt('see \\ref{fig:p', 'see \\ref{fig:p'.length);
  assert.equal(reference?.wanted, 'labels');
  assert.equal(reference?.prefix, 'fig:p');
});

test('code is not a place for a reference', () => {
  const span = 'a `@eq:x` here';
  assert.equal(completionAt(span, 8), undefined);

  const fenced = 'text\n\n```\n@eq:x\n```\n';
  assert.equal(completionAt(fenced, fenced.indexOf('@eq:x') + 5), undefined);
});

test('plain text offers nothing', () => {
  assert.equal(completionAt('plain text', 10), undefined);
  assert.equal(completionAt('', 0), undefined);
});

test('a label attribute after a display equation completes eq:', () => {
  const text = '$$\n a = b\n$$ {#';
  const request = completionAt(text, text.length);

  assert.equal(request?.wanted, 'equation');
  assert.equal(request?.prefix, '');
  assert.deepEqual(request?.replace, { start: text.length, end: text.length });

  const typed = '$$\n a = b\n$$ {#eq:';
  const more = completionAt(typed, typed.length);
  assert.equal(more?.wanted, 'equation');
  assert.equal(more?.prefix, 'eq:');
  assert.deepEqual(more?.replace, { start: '$$\n a = b\n$$ {#'.length, end: typed.length });
});

test('the equation has to be closed before its attribute', () => {
  assert.equal(completionAt('$$\n a = b\n{#', 10), undefined);
  assert.equal(completionAt('prose {#', 8), undefined);
});

test('an equation above the cursor does not claim a heading attribute', () => {
  const text = '$$\n a = b\n$$ {#eq:one}\n\n## Kinematic hardening {#';
  const request = completionAt(text, text.length);

  assert.equal(request?.wanted, 'heading');
  assert.deepEqual(request?.heading, { text: 'Kinematic hardening', level: 2 });

  const index = indexOf();
  const items = completionsFor(request as never, index, '/paper/01-a.md');
  assert.deepEqual(
    items.map((item) => item.insertText),
    ['sec:kinematic-hardening'],
  );

  for (const equation of ['$$\n a = b\n$$ {#', '$$ a = b $$ {#']) {
    assert.equal(
      completionAt(equation, equation.length)?.wanted,
      'equation',
      equation,
    );
  }
});

test('code, inline mathematics, and headings are not equation labels', () => {
  assert.equal(completionAt('```\n$$\n```\n{#', 13), undefined);
  assert.equal(completionAt('`$$ {#`', 7), undefined);
  assert.equal(completionAt('text $x {#', 10), undefined);
  const heading = '## Heading {#sec:';
  assert.equal(completionAt(heading, heading.length)?.wanted, 'heading');
});

test('a heading label completes sec:<slug>', () => {
  const text = '## Kinematic hardening {#';
  const request = completionAt(text, text.length);

  assert.equal(request?.wanted, 'heading');
  assert.equal(request?.prefix, '');
  assert.deepEqual(request?.heading, { text: 'Kinematic hardening', level: 2 });
  assert.deepEqual(request?.replace, { start: text.length, end: text.length });

  const typed = '## Kinematic hardening {#sec:';
  const more = completionAt(typed, typed.length);
  assert.equal(more?.wanted, 'heading');
  assert.equal(more?.prefix, 'sec:');
  assert.deepEqual(more?.replace, {
    start: '## Kinematic hardening {#'.length,
    end: typed.length,
  });

  const begun = '## Kinematic hardening {#sec:kine';
  assert.equal(completionAt(begun, begun.length)?.prefix, 'sec:kine');
});

test('the attribute has to be on a heading line', () => {
  assert.equal(completionAt('prose {#', 8), undefined);
  assert.equal(completionAt('## Heading\n{#', 12), undefined);
  const closed = '## Heading {#sec:intro}';
  assert.equal(completionAt(closed, closed.length), undefined);
  const prose = '## Heading {#sec:two words';
  assert.equal(completionAt(prose, prose.length), undefined);
  const figure = '## Heading {#fig:';
  assert.equal(completionAt(figure, figure.length), undefined);
  assert.equal(completionAt('## Heading {#e', 14), undefined);

  const fenced = '```\n## Heading {#\n```\n';
  assert.equal(completionAt(fenced, fenced.indexOf('{#') + 2), undefined);
});

test('the heading words become the label, without the markup', () => {
  assert.equal(headingSlug('Kinematic hardening'), 'kinematic-hardening');
  assert.equal(headingSlug('Hello, World!'), 'hello-world');
  assert.equal(headingSlug('2. Methods & Materials'), '2-methods-materials');
  assert.equal(
    headingSlug('Gradient, divergence, curl, and Laplacian'),
    'gradient-divergence-curl-and-laplacian',
  );
  assert.equal(headingSlug('The $J_2$ flow rule of \\sig'), 'the-flow-rule-of');
  assert.equal(headingSlug('A **bold** [link](https://x.dev) here'), 'a-bold-link-here');
  assert.equal(headingSlug("Bratu's problem"), 'bratus-problem');
  assert.equal(headingSlug('Bézier curves'), 'bezier-curves');
  assert.equal(headingSlug('Title ##'), 'title');
  assert.equal(headingSlug('###'), '');
});

test('the equation and section prefixes are namespace prefixes for paper files', () => {
  const index = indexOf();

  assert.equal(equationPrefix(index.project, '/paper/01-a.md'), 'eq:');
  assert.equal(sectionPrefix(index.project, '/paper/01-a.md'), 'sec:');
  assert.equal(equationPrefix(index.project, '/paper/missing.md'), undefined);
});

test('the equation prefix is offered first, and only in that attribute', () => {
  const index = indexOf();
  const items = completionsFor(
    { wanted: 'equation', prefix: '', replace: { start: 0, end: 0 } },
    index,
    '/paper/01-a.md',
  );

  assert.equal(items[0]?.insertText, 'eq:');
  assert.equal(items[0]?.kind, 'label');

  const citations = completionsFor(
    { wanted: 'citations', prefix: '', replace: { start: 0, end: 0 } },
    index,
    '/paper/01-a.md',
  );
  assert.equal(
    citations.some((item) => item.insertText === 'eq:'),
    false,
  );
});

test('a heading of nothing but markup falls back to sec:', () => {
  const index = indexOf();
  const markup = '## \\sig {#';
  const items = completionsFor(
    completionAt(markup, markup.length) as never,
    index,
    '/paper/01-a.md',
  );
  assert.deepEqual(
    items.map((item) => item.insertText),
    ['sec:'],
  );
});

function indexOf(pictures = new Map<string, Picture>()): ReturnType<typeof buildIndex> {
  const contents: Record<string, string> = {
    '/paper/01-a.md':
      '![A plot.](figures/plot.svg){#fig:plot}\n\n$$ x $$ {#eq:energy}\n\n## Intro {#sec:intro}\n',
    '/paper/02-b.md': '$$ y $$ {#eq:other}\n',
    '/paper/references.bib':
      '@Article{aravas:23,\n  author = {Aravas, N. and Belytschko, T.},\n  title = {On the numerical integration of a class of pressure-dependent plasticity models},\n  journal = {IJNME},\n  year = {2023},\n}\n',
  };

  const project: Project = {
    root: '/paper',
    configPath: '/paper/xpaper.toml',
    title: 'A Paper',
    files: [
      { path: '/paper/01-a.md', name: '01-a.md', section: 'section' },
      { path: '/paper/02-b.md', name: '02-b.md', section: 'section' },
    ],
    bibFiles: ['/paper/references.bib'],
    pictures,
    buildDir: '/paper/build',
    missing: [],
  };

  return buildIndex(project, (path) => contents[path]);
}

test('offers the labels of the whole document, the current file first', () => {
  const index = indexOf();
  const items = completionsFor(
    { wanted: 'labels', prefix: '', replace: { start: 0, end: 0 } },
    index,
    '/paper/02-b.md',
  );

  assert.deepEqual(
    items.map((item) => item.label),
    ['eq:other', 'fig:plot', 'eq:energy', 'sec:intro'],
  );
  assert.equal(items[0]?.kind, 'label');
  assert.equal(items[0]?.insertText, 'eq:other');
  assert.ok(items[0]?.sortText.startsWith('0'));
  assert.ok(items[1]?.sortText.startsWith('1'));
});

test('filters labels by what has been typed', () => {
  const index = indexOf();
  const items = completionsFor(
    { wanted: 'labels', prefix: 'eq:e', replace: { start: 0, end: 0 } },
    index,
    undefined,
  );

  assert.deepEqual(
    items.map((item) => item.label),
    ['eq:energy'],
  );
  assert.equal(items[0]?.detail, 'Equation — 01-a.md');
});

test('describes a figure with its alt text', () => {
  const index = indexOf();
  const items = completionsFor(
    { wanted: 'labels', prefix: 'fig:', replace: { start: 0, end: 0 } },
    index,
    undefined,
  );

  assert.equal(items[0]?.detail, 'Figure — A plot.');
  assert.match(items[0]?.documentation ?? '', /\*\*Figure\*\*/);
  assert.match(items[0]?.documentation ?? '', /01-a\.md/);
});

test('offers bibliography keys after the labels', () => {
  const index = indexOf();
  const items = completionsFor(
    { wanted: 'both', prefix: '', replace: { start: 0, end: 0 } },
    index,
    '/paper/01-a.md',
  );

  const citation = items.find((item) => item.kind === 'citation');
  assert.equal(citation?.label, 'aravas:23');
  assert.ok(citation?.detail.startsWith('Aravas et al. (2023) — On the numerical integration'));
  assert.ok(citation?.detail.endsWith('...'));
  assert.match(citation?.documentation ?? '', /Aravas, N\. and Belytschko, T\./);
  assert.match(citation?.documentation ?? '', /IJNME, 2023/);

  assert.equal(items.at(-1)?.kind, 'citation');
});

test('filters citations by what has been typed', () => {
  const index = indexOf();
  const items = completionsFor(
    { wanted: 'citations', prefix: 'hug', replace: { start: 0, end: 0 } },
    index,
    undefined,
  );
  assert.deepEqual(items, []);
});

test('the request range is what an insertion replaces', () => {
  const text = 'see @eq:ene';
  const request = completionAt(text, text.length);
  const index = indexOf();
  const items = completionsFor(request as never, index, undefined);

  assert.equal(items[0]?.insertText, 'eq:energy');
  const replaced = text.slice(0, request?.replace.start) + items[0]?.insertText;
  assert.equal(replaced, 'see @eq:energy');
});

const ENERGY: Picture = {
  image: 'equations/energy.svg',
  width: 100,
  height: 20,
};

test('an equation with a picture shows the picture under the label', () => {
  const index = indexOf(new Map([['eq:energy', ENERGY]]));
  const items = completionsFor(
    { wanted: 'labels', prefix: 'eq:ene', replace: { start: 0, end: 0 } },
    index,
    undefined,
  );
  const documentation = items[0]?.documentation ?? '';

  assert.ok(
    documentation.includes(
      '<img src="equations/energy.svg" alt="eq:energy" width="133" height="27">',
    ),
    documentation,
  );
  assert.ok(
    documentation.indexOf('equations/energy.svg') <
      documentation.indexOf('01-a.md'),
    'the picture comes before where the equation lives',
  );
});

test('the scale setting draws the same picture larger', () => {
  const pictures = new Map([['eq:energy', ENERGY]]);
  const request = {
    wanted: 'labels' as const,
    prefix: 'eq:ene',
    replace: { start: 0, end: 0 },
  };

  const at = (scale: number): string =>
    completionsFor(request, indexOf(pictures), undefined, scale)[0]
      ?.documentation ?? '';

  assert.ok(at(1.25).includes('width="167"'), at(1.25));
  assert.ok(at(1.25).includes('height="33"'), at(1.25));
  assert.ok(at(0.5).includes('width="67"'), at(0.5));
  assert.equal(at(1), at(1));
});

test('a picture with no stated size is a plain image', () => {
  const unknown: Picture = {
    image: 'equations/energy.svg',
    width: 0,
    height: 0,
  };
  const items = completionsFor(
    { wanted: 'labels', prefix: 'eq:ene', replace: { start: 0, end: 0 } },
    indexOf(new Map([['eq:energy', unknown]])),
    undefined,
  );

  assert.ok(
    items[0]?.documentation.includes('![eq:energy](equations/energy.svg)'),
    items[0]?.documentation,
  );
});

test('a label with no picture is documented as it was', () => {
  const items = completionsFor(
    { wanted: 'labels', prefix: 'eq:ene', replace: { start: 0, end: 0 } },
    indexOf(),
    undefined,
  );

  assert.equal(items[0]?.documentation.includes('<img'), false);
  assert.equal(items[0]?.documentation.includes('!['), false);
  assert.ok(items[0]?.documentation.includes('`eq:energy`'));
});

test('preserves capitalized prefix on @Alg: and [@Fig: completions without capitalizing \\cref{', () => {
  const contents: Record<string, string> = {
    '/paper/01-a.md': [
      '```{=latex}',
      '\\begin{algorithm}[H]',
      '\\caption{Return mapping.}',
      '\\label{alg:return-mapping}',
      '\\end{algorithm}',
      '```',
      '',
      '![A plot.](figures/plot.svg){#fig:plot}',
      '',
      '$$ x $$ {#eq:energy}',
      '',
    ].join('\n'),
  };
  const project: Project = {
    root: '/paper',
    configPath: '/paper/xpaper.toml',
    title: 'A Paper',
    files: [{ path: '/paper/01-a.md', name: '01-a.md', section: 'section' }],
    bibFiles: [],
    pictures: new Map(),
    buildDir: '/paper/build',
    missing: [],
  };
  const index = buildIndex(project, (path) => contents[path]);

  const bareUpper = completionAt('See @Alg:', 9);
  assert.equal(bareUpper?.wanted, 'labels');
  assert.equal(bareUpper?.capitalizePrefix, true);
  const algUpperItems = completionsFor(bareUpper!, index, '/paper/01-a.md');
  assert.equal(algUpperItems[0]?.label, 'alg:return-mapping');
  assert.equal(algUpperItems[0]?.insertText, 'Alg:return-mapping');

  const bracketUpper = completionAt('See [@Fig:', 10);
  assert.equal(bracketUpper?.wanted, 'labels');
  assert.equal(bracketUpper?.capitalizePrefix, true);
  const figUpperItems = completionsFor(bracketUpper!, index, '/paper/01-a.md');
  assert.equal(figUpperItems[0]?.label, 'fig:plot');
  assert.equal(figUpperItems[0]?.insertText, 'Fig:plot');

  const bareLower = completionAt('See @alg:', 9);
  assert.equal(bareLower?.capitalizePrefix, undefined);
  const algLowerItems = completionsFor(bareLower!, index, '/paper/01-a.md');
  assert.equal(algLowerItems[0]?.insertText, 'alg:return-mapping');

  const rawTexPrefix = '```{=latex}\n\\Cref{alg:';
  const rawCref = completionAt(`${rawTexPrefix}\n\`\`\``, rawTexPrefix.length);
  assert.equal(rawCref?.wanted, 'labels');
  assert.equal(rawCref?.capitalizePrefix, undefined);
  const rawItems = completionsFor(rawCref!, index, '/paper/01-a.md');
  assert.equal(rawItems[0]?.label, 'alg:return-mapping');
  assert.equal(rawItems[0]?.insertText, 'alg:return-mapping');
});

test('completes \\cref{ and \\cite{ inside raw LaTeX fenced blocks while ignoring Markdown markers', () => {
  const index = indexOf();

  const crefDoc = '```{=latex}\nSee \\cref{eq:';
  const crefReq = completionAt(`${crefDoc}\n\`\`\``, crefDoc.length);
  assert.equal(crefReq?.wanted, 'labels');
  assert.deepEqual(
    completionsFor(crefReq!, index, '/paper/01-a.md').map((item) => item.label),
    ['eq:energy', 'eq:other'],
  );

  const citeDoc = '```{=latex}\nSee \\cite{ara';
  const citeReq = completionAt(`${citeDoc}\n\`\`\``, citeDoc.length);
  assert.equal(citeReq?.wanted, 'citations');
  assert.deepEqual(
    completionsFor(citeReq!, index, '/paper/01-a.md').map((item) => item.insertText),
    ['aravas:23'],
  );

  const atInsideRaw = '```{=latex}\n@eq:';
  assert.equal(completionAt(`${atInsideRaw}\n\`\`\``, atInsideRaw.length), undefined);

  const attrInsideRaw = '```{=latex}\n$$ {#';
  assert.equal(completionAt(`${attrInsideRaw}\n\`\`\``, attrInsideRaw.length), undefined);

  const plainCode = '```latex\n\\cref{eq:';
  assert.equal(completionAt(`${plainCode}\n\`\`\``, plainCode.length), undefined);
});
