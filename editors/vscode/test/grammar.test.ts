/**
 * The grammar, pinned to the behavior of `src/markdown/syntax.rs`.
 *
 * The Rust tests for `find_bare_reference` and `parse_bracket` are repeated
 * here verbatim where the behavior is the same, because the two
 * implementations must not drift: an editor that reads `@eq:x` differently
 * from the converter would complete a key the build cannot resolve.
 */

import { strict as assert } from 'node:assert';
import { test } from 'node:test';

import {
  citationAt,
  findBareReferences,
  findDefinitions,
  findUsages,
  isLabelKey,
  parseBracketGroup,
} from '../src/grammar.ts';

test('a label key is one whose namespace is in the allow-list', () => {
  assert.ok(isLabelKey('eq:energy'));
  assert.ok(isLabelKey('fig:plot'));
  assert.ok(isLabelKey('Sec:intro'));

  // BibTeX keys written as `name:year` must not be treated as labels.
  assert.ok(!isLabelKey('hughes:83'));
  assert.ok(!isLabelKey('aravas:23'));
  assert.ok(!isLabelKey('eq:'));
  assert.ok(!isLabelKey('plainkey'));
});

test('finds bare references the way find_bare_reference does', () => {
  const one = findBareReferences('see @fig:plot now');
  assert.equal(one.length, 1);
  assert.equal(one[0]?.label, 'fig:plot');
  assert.equal(one[0]?.capitalized, false);
  assert.equal(one[0]?.start, 4);
  assert.equal(one[0]?.end, 13);

  // The namespace's case selects \Cref; the label's own namespace is lowered.
  const capitalized = findBareReferences('see @Sec:method-02 now');
  assert.equal(capitalized[0]?.label, 'sec:method-02');
  assert.equal(capitalized[0]?.capitalized, true);
  assert.deepEqual(
    findBareReferences('@Eq:energy').map((r) => r.label),
    ['eq:energy'],
  );
});

test('a label never ends in sentence punctuation', () => {
  const [reference] = findBareReferences('in @eq:x.');
  assert.equal(reference?.label, 'eq:x');

  const source = 'in @eq:x.';
  assert.equal(source.slice(reference?.start, reference?.end), '@eq:x');
});

test('an @ that is not a reference is left alone', () => {
  assert.deepEqual(findBareReferences('foo@eq:x'), []);
  assert.deepEqual(findBareReferences('a@b'), []);
  // A BibTeX key is not a label namespace, so it is not a bare reference.
  assert.deepEqual(findBareReferences('a@hughes:83 b'), []);
});

test('parses bracketed groups the way parse_bracket does', () => {
  const reference = parseBracketGroup('@fig:plot');
  assert.equal(reference?.length, 1);
  assert.equal(reference?.[0]?.kind, 'reference');
  assert.equal(
    reference?.[0]?.kind === 'reference' ? reference[0].key : undefined,
    'fig:plot',
  );

  const withPrefix = parseBracketGroup('see @fig:plot');
  assert.equal(
    withPrefix?.[0]?.kind === 'reference' ? withPrefix[0].prefix : undefined,
    'see',
  );

  const equation = parseBracketGroup('@eq:energy');
  assert.equal(
    equation?.[0]?.kind === 'reference' ? equation[0].key : undefined,
    'eq:energy',
  );

  const citation = parseBracketGroup('@smith2001, p. 33');
  assert.equal(citation?.[0]?.kind, 'citation');
  assert.equal(
    citation?.[0]?.kind === 'citation' ? citation[0].suffix : undefined,
    'p. 33',
  );

  // A key that looks like `name:year` is a citation, not a reference.
  const bibKey = parseBracketGroup('@hughes:83');
  assert.equal(bibKey?.[0]?.kind, 'citation');

  // `[-@key]` suppresses the author.
  const suppressed = parseBracketGroup('-@key');
  assert.equal(
    suppressed?.[0]?.kind === 'citation' ? suppressed[0].suppressAuthor : undefined,
    true,
  );

  // Two markers separated by a semicolon are two items.
  assert.equal(parseBracketGroup('@a; @b')?.length, 2);

  // Text without a marker is ordinary text.
  assert.equal(parseBracketGroup('just some text'), undefined);
});

test('reports where a bracketed key sits in the document', () => {
  const text = 'see [@eq:energy, p. 3] now';
  const items = parseBracketGroup(text.slice(5, -4), 5);
  const key = items?.[0]?.kind === 'reference' ? items[0].key : undefined;
  assert.equal(key, 'eq:energy');

  const start = items?.[0]?.kind === 'reference' ? items[0].keyStart : -1;
  assert.equal(text.slice(start, start + 'eq:energy'.length), 'eq:energy');
});

test('counts a bracketed reference once, not twice', () => {
  const usages = findUsages('See [@eq:energy] and @fig:plot.');
  assert.deepEqual(
    usages.map((u) => [u.kind, u.key]),
    [
      ['reference', 'eq:energy'],
      ['reference', 'fig:plot'],
    ],
  );

  // A bare usage's range includes the `@`; the others cover the key alone.
  const text = 'See [@eq:energy] and @fig:plot.';
  assert.deepEqual(
    usages.map((u) => text.slice(u.start, u.end)),
    ['eq:energy', '@fig:plot'],
  );
});

test('separates citations from references in the same document', () => {
  const usages = findUsages('As [@hughes:83] shows, see [see @eq:x, p. 2].');
  assert.deepEqual(
    usages.map((u) => [u.kind, u.key]),
    [
      ['citation', 'hughes:83'],
      ['reference', 'eq:x'],
    ],
  );
});

test('a fenced block or a code span is not a reference', () => {
  const fenced = 'text\n\n```\n@eq:x\n```\n\nmore\n';
  assert.deepEqual(findUsages(fenced), []);

  const span = 'a `@eq:x` here';
  assert.deepEqual(findUsages(span), []);

  // The reference after the fence is still found.
  const after = '```\n@eq:x\n```\n\nsee @fig:y\n';
  assert.deepEqual(
    findUsages(after).map((u) => u.key),
    ['fig:y'],
  );
});

test('reads the raw LaTeX commands an un-migrated project still writes', () => {
  const usages = findUsages('see \\cite{aravas:23, hughes:83} and \\ref{fig:plot}');
  assert.deepEqual(
    usages.map((u) => [u.kind, u.key]),
    [
      ['citation', 'aravas:23'],
      ['citation', 'hughes:83'],
      ['reference', 'fig:plot'],
    ],
  );

  const text = 'see \\cite{aravas:23, hughes:83} and \\ref{fig:plot}';
  for (const usage of usages) {
    assert.equal(text.slice(usage.start, usage.end), usage.key);
  }
});

test('finds the four definition forms', () => {
  const source = [
    '$$',
    'a = b',
    '$$ {#eq:vector-dyadic-product}',
    '',
    '# Tensor Algebra {#sec:tensor-algebra}',
    '',
    '![Index permutations.](figures/x.svg){#fig:levi-civita}',
    '',
    '```{lang=rust caption="Mapping indices." label="lst:mapping"}',
    'fn main() {}',
    '```',
    '',
    '\\label{tbl:internal-variables}',
    '',
  ].join('\n');

  const definitions = findDefinitions(source);
  assert.deepEqual(
    definitions.map((d) => [d.form, d.label]),
    [
      ['attribute', 'eq:vector-dyadic-product'],
      ['attribute', 'sec:tensor-algebra'],
      ['attribute', 'fig:levi-civita'],
      ['fence-label', 'lst:mapping'],
      ['latex-label', 'tbl:internal-variables'],
    ],
  );

  // Every definition points at its own label text.
  for (const definition of definitions) {
    assert.equal(
      source.slice(definition.start, definition.end),
      definition.label,
    );
  }
});

test('an unlabeled heading defines nothing', () => {
  // Explicitly labeled headings are indexed; unattributed headings get an
  // automatic label in the build, so completion only surfaces explicit labels.
  assert.deepEqual(findDefinitions('# Introduction\n\n## Introduction\n'), []);
});

test('a fenced figure defines its label and nothing else', () => {
  // The `figure2=` and `figure4=` forms are gone, and with them the `<label>-a`
  // panel labels the writer used to derive from them. A figure is a Markdown
  // image now, so a label is written where it is used.
  const four = [
    '```{',
    'caption="Four panels."',
    'label="fig:bratu-2d-npt4"',
    'figure4="a.pdf,b.pdf,c.pdf,d.pdf"',
    '}',
    '```',
    '',
  ].join('\n');

  assert.deepEqual(
    findDefinitions(four).map((d) => [d.form, d.label]),
    [['fence-label', 'fig:bratu-2d-npt4']],
  );

  const one = '```{\nlabel="fig:y"\nfigure="a.pdf"\n}\n```\n';
  assert.deepEqual(
    findDefinitions(one).map((d) => d.label),
    ['fig:y'],
  );
});

test('an attribute block in raw LaTeX is not a label', () => {
  // `\newcommand{\x}[1]{#1}` uses `#1`, which is not a label.
  assert.deepEqual(findDefinitions('\\newcommand{\\x}[1]{#1}\n'), []);
});

test('a label inside a fenced block is not a definition', () => {
  const source = '```\n{#eq:not-a-label}\n\\label{tbl:neither}\n```\n';
  assert.deepEqual(findDefinitions(source), []);
});

test('a multi-line fence attribute block reports the right offset', () => {
  const source = [
    'before',
    '',
    '```{lang=tex-table',
    'include="tables/x.tex"',
    'caption="A table"',
    'label="tbl:coefficients"',
    '}',
    '\\begin{tabular}l\\end{tabular}',
    '```',
    '',
  ].join('\n');

  const definitions = findDefinitions(source);
  assert.equal(definitions.length, 1);
  assert.equal(definitions[0]?.label, 'tbl:coefficients');
  assert.equal(
    source.slice(
      definitions[0]?.start ?? 0,
      definitions[0]?.end ?? 0,
    ),
    'tbl:coefficients',
  );
  assert.equal(definitions[0]?.detail, 'A table');
});

test('keeps the heading text as a definition detail', () => {
  const definitions = findDefinitions('## Cartesian orthogonal-normalized system {#sec:x}\n');
  assert.equal(definitions[0]?.detail, 'Cartesian orthogonal-normalized system');
});

test('finds the citation the cursor is in, and only a citation', () => {
  const text = 'See [@hughes:00, p. 231] and @eq:two, as [@aravas:23] shows.\n';
  const inKey = (key: string): number =>
    text.indexOf(key) + Math.floor(key.length / 2);

  assert.deepEqual(citationAt(text, inKey('hughes:00')), {
    key: 'hughes:00',
    start: text.indexOf('hughes:00'),
    end: text.indexOf('hughes:00') + 'hughes:00'.length,
  });
  // A bare reference is a label, not a citation.
  assert.equal(citationAt(text, inKey('eq:two')), undefined);
  // The second citation in the same paragraph resolves on its own.
  assert.equal(citationAt(text, inKey('aravas:23'))?.key, 'aravas:23');
  // A cursor in prose is in no citation at all.
  assert.equal(citationAt(text, 0), undefined);
});

test('finds a citation written with LaTeX punctuation too', () => {
  const text = 'As \\citep[see][p.~7]{hughes:00} and \\autocite{aravas:23} show.\n';

  assert.equal(citationAt(text, text.indexOf('hughes:00'))?.key, 'hughes:00');
  assert.equal(citationAt(text, text.indexOf('aravas:23'))?.key, 'aravas:23');
});

test('finds \\label and \\caption inside raw LaTeX fenced blocks while ignoring comments and code', () => {
  const source = [
    '```{=latex}',
    '\\begin{algorithm}[H]',
    '\\caption{Return mapping algorithm.}\\label{alg:return-mapping}',
    '% \\label{alg:ignored}',
    '\\end{algorithm}',
    '```',
    '',
    '```{=tex}',
    '\\begin{figure}',
    '\\caption[Short]{Expanded detail.}\\label{fig:setup}',
    '\\end{figure}',
    '```',
    '',
    '```latex',
    '\\label{alg:plain-code}',
    '```',
    '',
    '```',
    '\\label{eq:plain-fence}',
    '```',
    '',
  ].join('\n');

  const definitions = findDefinitions(source);
  assert.deepEqual(
    definitions.map((d) => [d.form, d.label, d.detail]),
    [
      ['latex-label', 'alg:return-mapping', 'Return mapping algorithm.'],
      ['latex-label', 'fig:setup', 'Expanded detail.'],
    ],
  );

  for (const definition of definitions) {
    assert.equal(
      source.slice(definition.start, definition.end),
      definition.label,
    );
  }
});

test('finds @Alg: references in prose and comma-separated \\cref/\\cite usages inside raw LaTeX blocks', () => {
  const source = [
    'Run @Alg:return-mapping before checking [@fig:setup].',
    '',
    '```{=latex}',
    'See \\cref{eq:a, eq:b} and \\cite{smith:20}. % \\cref{eq:commented}',
    '@eq:not-prose',
    '```',
    '',
  ].join('\n');

  const usages = findUsages(source);
  assert.deepEqual(
    usages.map((u) => [u.kind, u.key, source.slice(u.start, u.end)]),
    [
      ['reference', 'alg:return-mapping', '@Alg:return-mapping'],
      ['reference', 'fig:setup', 'fig:setup'],
      ['reference', 'eq:a', 'eq:a'],
      ['reference', 'eq:b', 'eq:b'],
      ['citation', 'smith:20', 'smith:20'],
    ],
  );
});
