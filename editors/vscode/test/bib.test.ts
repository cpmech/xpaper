/**
 * Reading `.bib` files: enough of an entry to tell its key from another.
 */

import { strict as assert } from 'node:assert';
import { test } from 'node:test';

import { parseBib, shortAuthors, surname } from '../src/bib.ts';

const BIB = String.raw`
@string{ieee = "IEEE"}

@comment{this is ignored}

@Article{aravas:23,
  author  = {Aravas, N.},
  title   = {On the numerical integration of a class of pressure-dependent plasticity models},
  journal = {International Journal for Numerical Methods in Engineering},
  year    = {2023},
  volume  = {24},
  pages   = {501-520},
  doi     = {10.1002/nme.1615},
  note    = {A {V}ery {S}pecial {N}ote},
}

@inproceedings{hughes:83,
  author    = {Hughes, T. J. R. and Belytschko, T.},
  title     = "Finite element methods",
  publisher = {Prentice-Hall},
  year      = 1983,
}
`;

test('reads the key, the pages and the DOI of an entry', () => {
  const [first] = parseBib(BIB);

  assert.equal(first?.pages, '501-520');
  assert.equal(first?.doi, '10.1002/nme.1615');
});

test('an entry with no DOI or pages has neither', () => {
  const [, second] = parseBib(BIB);

  assert.equal(second?.pages, undefined);
  assert.equal(second?.doi, undefined);
});

test('files an author under the surname, whatever shape the name has', () => {
  assert.equal(surname('Aravas, N.'), 'Aravas');
  assert.equal(surname('Hughes, T. J. R. and Belytschko, T.'), 'Hughes');
  assert.equal(surname('N. Aravas'), 'Aravas');
  assert.equal(surname('P. G. de Gennes'), 'de Gennes');
  assert.equal(surname('van der Waals, J. D.'), 'van der Waals');
  assert.equal(surname('T. J. R. Hughes'), 'Hughes');
  assert.equal(surname(undefined), undefined);
  assert.equal(surname(''), undefined);
});

test('reads the keys of a .bib file in order', () => {
  const entries = parseBib(BIB);
  assert.deepEqual(
    entries.map((entry) => entry.key),
    ['aravas:23', 'hughes:83'],
  );
  assert.deepEqual(
    entries.map((entry) => entry.type),
    ['article', 'inproceedings'],
  );
});

test('reads the fields a completion item wants', () => {
  const [first, second] = parseBib(BIB);

  assert.equal(first?.author, 'Aravas, N.');
  assert.equal(first?.year, '2023');
  assert.equal(first?.venue, 'International Journal for Numerical Methods in Engineering');
  assert.ok(first?.title?.startsWith('On the numerical integration'));

  // A quoted value, and a bare year, both work.
  assert.equal(second?.title, 'Finite element methods');
  assert.equal(second?.year, '1983');
  assert.equal(second?.venue, 'Prentice-Hall');
});

test('braces that protect capitals do not reach the reader', () => {
  const entries = parseBib(BIB);
  assert.equal(entries[0]?.title?.includes('{'), false);
});

test('reports where an entry sits in the file', () => {
  const entries = parseBib(BIB);
  for (const entry of entries) {
    assert.equal(BIB.slice(entry.start, entry.start + 1), '@');
    assert.equal(BIB.slice(entry.end - 1, entry.end), '}');
  }
});

test('a truncated entry does not cost the rest of the file', () => {
  const broken = '@article{good:1, title = {Fine}}\n\n@article{cut:2, title = {Unclosed\n';
  assert.deepEqual(
    parseBib(broken).map((entry) => entry.key),
    ['good:1'],
  );
});

test('shortens an author list for a one-line detail', () => {
  assert.equal(shortAuthors('Aravas, N.'), 'Aravas');
  assert.equal(shortAuthors('Hughes, T. J. R. and Belytschko, T.'), 'Hughes et al.');
  assert.equal(shortAuthors('N. Aravas'), 'N. Aravas');
  assert.equal(shortAuthors(undefined), undefined);
  assert.equal(shortAuthors(''), undefined);
});
