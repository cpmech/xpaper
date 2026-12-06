/**
 * Completion: what the author is asking for, and what to offer.
 *
 * The context is found from the text alone, so it can be tested without an
 * editor. `completionAt` answers "what is being typed here?" and
 * `completionsFor` answers "what are the candidates?"; the extension turns the
 * plain items into `vscode.CompletionItem`s and does nothing else, which keeps
 * the interesting half of this file under `node --test`.
 */

import { isLabelPrefix, scanCode } from './grammar.ts';
import { kindName, describeLabel, labelsFor } from './index.ts';
import type { WorkspaceIndex } from './index.ts';
import { citationDetail, citationDocumentation } from './bib.ts';
import type { BibKey } from './index.ts';
import type { Picture, Project } from './project.ts';

/** Which keys are worth offering at this position. */
export type Wanted = 'labels' | 'citations' | 'both' | 'equation' | 'heading';

/** What the author is typing, and what an insertion should replace. */
export interface CompletionRequest {
  /** The kinds of key that fit here. */
  wanted: Wanted;
  /** What has been typed after the marker, e.g. `eq:v`. */
  prefix: string;
  /** The range, in the document, that an insertion replaces. */
  replace: { start: number; end: number };
  /** Preserve an initial capital letter on inserted labels (`@Alg:` -> `Alg:...`). */
  capitalizePrefix?: boolean;
  /** The heading whose words a section label is suggested from. */
  heading?: { text: string; level: number };
}

const LATEX_CITE =
  /\\(?:cite|citep|citet|citealp|citeauthor|citeyear|citeyearpar|autocite|parencite|textcite|footcite|supercite)\*?(?:\[[^\]]*\])*\{([^}]*)$/;
const LATEX_REF = /\\(?:ref|eqref|cref|Cref|autoref|pageref|nameref)\{([^}]*)$/;

/** The offset of the `[` that opens the group the cursor is in, if any. */
function openBracket(before: string): number | undefined {
  let depth = 0;

  for (let i = before.length - 1; i >= 0; i -= 1) {
    if (before[i] === ']') {
      depth += 1;
    } else if (before[i] === '[') {
      if (depth === 0) {
        return i;
      }
      depth -= 1;
    }
  }

  return undefined;
}

/** Which keys fit a prefix that may already name a label's namespace. */
function wantedFor(prefix: string): Wanted {
  const colon = prefix.indexOf(':');
  if (colon < 0) {
    return 'both';
  }
  return isLabelPrefix(prefix.slice(0, colon)) ? 'labels' : 'citations';
}

/** The request for a `\cite{` or `\ref{` command argument. */
function latexRequest(
  before: string,
  offset: number,
  pattern: RegExp,
  wanted: Wanted,
): CompletionRequest | undefined {
  const match = pattern.exec(before);
  if (match === null) {
    return undefined;
  }

  const inner = match[1] ?? '';
  const comma = inner.lastIndexOf(',');
  const tail = inner.slice(comma + 1);
  const prefix = tail.trim();

  return {
    wanted,
    prefix,
    replace: { start: offset - prefix.length, end: offset },
  };
}

/** The `{#` the author is typing a label in, when it is an equation's. */
interface EquationAt {
  /** What has been typed after it, e.g. `eq:`. */
  prefix: string;
  /** The range an insertion replaces: after `{#`, up to the cursor. */
  replace: { start: number; end: number };
}

/**
 * How many `$$` sit in `text` outside code, which says whether one is open.
 *
 * `$$` is what opens a display equation and there is one way to write it, so
 * counting is enough: a single `$` is inline mathematics and has no label
 * attribute, and an odd count at the cursor means the mathematics is open. Code
 * is skipped rather than counted -- a `$$` inside a fenced block is an example,
 * and counting it would make the mathematics after the fence look closed.
 */
function displayMathDelimiters(text: string): number {
  let count = 0;
  let start = 0;

  while (start < text.length) {
    // A code span or a fenced block: skip it whole, so its `$$` is not counted.
    if (text.startsWith('`', start)) {
      const open = text.slice(start).match(/^`+/)?.[0].length ?? 1;
      const close = text.indexOf('`'.repeat(open), start + open);
      start = close < 0 ? text.length : close + open;
      continue;
    }

    if (text.startsWith('$$', start)) {
      count += 1;
      start += 2;
      continue;
    }

    start += 1;
  }

  return count;
}

/**
 * The label attribute of a display equation, when the cursor is in it.
 *
 * Written as `$$ {#eq:description}` on the same line as the closing `$$`.
 */
function equationAt(text: string, offset: number): EquationAt | undefined {
  const before = text.slice(0, offset);

  const brace = before.lastIndexOf('{#');
  if (brace < 0) {
    return undefined;
  }

  // The closing `$$` the attribute is written after, with only space between.
  const enclosing = before.slice(0, brace);
  if (!/\$\$[ \t]*$/.test(enclosing)) {
    return undefined;
  }

  const closed = displayMathDelimiters(enclosing);
  if (closed === 0 || closed % 2 !== 0) {
    return undefined;
  }

  const typed = before.slice(brace + 2);
  // A closed attribute, or prose in the middle of one, is not being typed.
  if (typed.includes('}') || /\s/.test(typed)) {
    return undefined;
  }

  // Only the namespace and the description are completed; `{#sec:` and the like
  // belong to their own kind of key.
  if (typed.length > 0 && !'eq:'.startsWith(typed)) {
    return undefined;
  }

  return { prefix: typed, replace: { start: brace + 2, end: offset } };
}

/** The `{#` the author is typing a section's label in, when it is a heading's. */
interface HeadingAt {
  /** What has been typed after it, e.g. `sec:`. */
  prefix: string;
  /** The range an insertion replaces: after `{#`, up to the cursor. */
  replace: { start: number; end: number };
  /** The heading whose words the label is suggested from. */
  heading: { text: string; level: number };
}

/**
 * The words a heading's label is made of, e.g. `kinematic-hardening`.
 *
 * Mirrors `slugify` in `src/markdown/syntax.rs`, stripping inline math and
 * LaTeX macros so the resulting `sec:<slug>` label stays referenceable.
 */
export function headingSlug(text: string): string {
  // A link's words count, its target does not; mathematics and a LaTeX command
  // are marked up, not written, and carry no word.
  const words = text
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\$[^$]*\$/g, ' ')
    .replace(/\\[A-Za-z]+|[{}]/g, ' ');

  let out = '';
  let lastWasDash = false;

  for (const character of words) {
    // An en dash and an em dash are the one punctuation `slugify` turns into a
    // separator rather than dropping.
    const c = (character === '–' || character === '—' ? '-' : character)
      .normalize('NFKD')
      .replace(/\p{M}+/gu, '');

    if (/[\p{L}\p{N}]/u.test(c)) {
      out += c.toLowerCase();
      lastWasDash = false;
    } else if (/[\s\-_.:/]/.test(c) && out !== '' && !lastWasDash) {
      out += '-';
      lastWasDash = true;
    }
    // Everything else is dropped, as `slugify` drops it.
  }

  return out.replace(/-+$/, '');
}

/**
 * The label attribute of a heading, when the cursor is in it.
 *
 * Written on the heading's own line, `## Kinematic hardening {#sec:...}`.
 */
function headingAt(text: string, offset: number): HeadingAt | undefined {
  const before = text.slice(0, offset);

  const brace = before.lastIndexOf('{#');
  if (brace < 0) {
    return undefined;
  }

  const typed = before.slice(brace + 2);
  // A closed attribute, or prose in the middle of one, is not being typed.
  if (typed.includes('}') || /\s/.test(typed)) {
    return undefined;
  }

  // Only the namespace and the words are completed; `{#eq:` and `{#fig:` have
  // their own kind of key. Typing past the namespace is allowed: the suggestion
  // then replaces the words the author began to type, rather than duplicating
  // them.
  if (
    typed.length > 0 &&
    !'sec:'.startsWith(typed) &&
    !typed.startsWith('sec:')
  ) {
    return undefined;
  }

  const lineStart = before.lastIndexOf('\n', brace - 1) + 1;
  const heading = /^ {0,3}(#{1,6})[ \t]+(.*)$/.exec(
    before.slice(lineStart, brace),
  );
  if (heading === null) {
    return undefined;
  }

  return {
    prefix: typed,
    replace: { start: brace + 2, end: offset },
    heading: {
      text: (heading[2] ?? '').trim(),
      level: (heading[1] ?? '#').length,
    },
  };
}

function filePrefix(
  project: Project,
  file: string | undefined,
  namespace: 'eq' | 'sec',
): string | undefined {
  if (file === undefined) {
    return undefined;
  }
  const source = project.files.find((candidate) => candidate.path === file);
  if (source === undefined) {
    return undefined;
  }

  return `${namespace}:`;
}

/** The prefix a new equation's label takes in `file`: `eq:`. */
export function equationPrefix(
  project: Project,
  file: string | undefined,
): string | undefined {
  return filePrefix(project, file, 'eq');
}

/** The prefix a new section's label takes in `file`: `sec:`. */
export function sectionPrefix(
  project: Project,
  file: string | undefined,
): string | undefined {
  return filePrefix(project, file, 'sec');
}

/**
 * What the author is typing at `offset`, or nothing when no key fits there.
 *
 * A `@` inside a code span or a fenced block is not a marker: it is an
 * example, exactly as it is for the index.
 */
export function completionAt(
  text: string,
  offset: number,
): CompletionRequest | undefined {
  const before = text.slice(0, offset);
  const scan = scanCode(text);
  const inRawLatex = scan.rawLatex.some(
    (block) =>
      offset >= block.bodyStart && offset <= block.bodyStart + block.body.length,
  );

  // Inside `{=latex}` / `{=tex}` fenced blocks, complete `\ref`/`\cref` and `\cite` keys.
  if (inRawLatex) {
    const cite = latexRequest(before, offset, LATEX_CITE, 'citations');
    if (cite !== undefined) {
      return cite;
    }
    return latexRequest(before, offset, LATEX_REF, 'labels');
  }

  // Inside non-raw code, nothing completes.
  if (offset > 0 && scan.masked[offset - 1] !== text[offset - 1]) {
    return undefined;
  }

  const equation = equationAt(text, offset);
  if (equation !== undefined) {
    return {
      wanted: 'equation',
      prefix: equation.prefix,
      replace: equation.replace,
    };
  }

  const heading = headingAt(text, offset);
  if (heading !== undefined) {
    return {
      wanted: 'heading',
      prefix: heading.prefix,
      replace: heading.replace,
      heading: heading.heading,
    };
  }

  const cite = latexRequest(before, offset, LATEX_CITE, 'citations');
  if (cite !== undefined) {
    return cite;
  }

  const reference = latexRequest(before, offset, LATEX_REF, 'labels');
  if (reference !== undefined) {
    return reference;
  }

  const open = openBracket(before);
  if (open !== undefined) {
    const inner = before.slice(open + 1);
    const semicolon = inner.lastIndexOf(';');
    const marker = inner.lastIndexOf('@');

    // The group must hold a marker, and the marker must follow the last
    // separator: `[@a; @b` is two keys, and `[@a; ` is waiting for a `@`.
    if (marker < 0 || marker <= semicolon) {
      return undefined;
    }

    const prefix = inner.slice(marker + 1);
    if (/\s/.test(prefix)) {
      return undefined;
    }

    return {
      wanted: wantedFor(prefix),
      prefix,
      replace: { start: open + 1 + marker + 1, end: offset },
      ...(/^[A-Z]/.test(prefix) ? { capitalizePrefix: true } : {}),
    };
  }

  const at = before.lastIndexOf('@');
  if (at < 0) {
    return undefined;
  }

  // Only `@` at a word boundary starts a reference, so an email address
  // is not treated as one. A space after the key means the reference is done.
  const previous = at > 0 ? before[at - 1] : undefined;
  if (previous !== undefined && /[\p{L}\p{N}_]/u.test(previous)) {
    return undefined;
  }

  const typed = before.slice(at + 1);
  if (/\s/.test(typed) || typed.includes(']')) {
    return undefined;
  }

  // Sentence punctuation is not part of a label, so `@eq:x.` has the key
  // `eq:x` and a full stop after it. Completing there replaces the key and
  // leaves the punctuation where the author put it. A colon is *not* stripped:
  // in `@eq:` it is the namespace separator, and the author is choosing among
  // that namespace's labels.
  let end = offset;
  while (end > at + 1 && '.,;'.includes(text[end - 1] as string)) {
    end -= 1;
  }

  const prefix = text.slice(at + 1, end);
  return {
    wanted: 'labels',
    prefix,
    replace: { start: at + 1, end },
    ...(/^[A-Z]/.test(prefix) ? { capitalizePrefix: true } : {}),
  };
}

/** One completion, before it becomes a `vscode.CompletionItem`. */
export interface Completion {
  /** What is filtered on and shown. */
  label: string;
  /** What an insertion places in the buffer. */
  insertText: string;
  /** A label or a bibliography key. */
  kind: 'label' | 'citation';
  /** The one-line description beside the item. */
  detail: string;
  /** The Markdown shown when the item is expanded. */
  documentation: string;
  /** A sort key: the current file's labels come first. */
  sortText: string;
}

/** The candidates for a request, in the order they should be shown. */
export function completionsFor(
  request: CompletionRequest,
  index: WorkspaceIndex,
  currentFile: string | undefined,
  scale = 1,
): Completion[] {
  const wanted = request.wanted;
  const prefix = request.prefix.toLowerCase();
  const out: Completion[] = [];

  if (wanted === 'equation') {
    const start = equationPrefix(index.project, currentFile) ?? 'eq:';
    if (start.toLowerCase().startsWith(prefix)) {
      out.push({
        label: start,
        insertText: start,
        kind: 'label',
        detail: 'New equation label prefix',
        documentation: `\`${start}\` — equation label namespace, ready for the label description.`,
        sortText: '0',
      });
    }
  }

  if (wanted === 'heading' && request.heading !== undefined) {
    const start = sectionPrefix(index.project, currentFile) ?? 'sec:';
    const slug = headingSlug(request.heading.text);
    const candidate = slug === '' ? start : `${start}${slug}`;
    if (candidate.toLowerCase().startsWith(prefix)) {
      out.push({
        label: candidate,
        insertText: candidate,
        kind: 'label',
        detail:
          slug === ''
            ? 'New section label prefix'
            : "New label: from this heading's words",
        documentation: `\`${candidate}\` — section label derived from this heading.`,
        sortText: '0',
      });
    }
  }

  if (wanted === 'labels' || wanted === 'both') {
    // The document's order, with the current file's labels first: the same
    // order the index reports, so there is one rule rather than two.
    const labels = labelsFor(index, currentFile);

    labels.forEach((definition, position) => {
      if (!definition.label.toLowerCase().startsWith(prefix)) {
        return;
      }

      const sameFile = definition.file === currentFile;
      const where = fileLabel(index, definition.file);
      const kind = kindName(definition);
      const picture = pictureMarkup(
        index.project.pictures.get(definition.label),
        definition.label,
        scale,
      );

      const insertText =
        request.capitalizePrefix && definition.label.length > 0
          ? `${definition.label[0]?.toUpperCase() ?? ''}${definition.label.slice(1)}`
          : definition.label;

      out.push({
        label: definition.label,
        insertText,
        kind: 'label',
        detail: describeLabel(definition, index.project),
        documentation:
          `**${kind}** \`${definition.label}\`\n\n` +
          // Rendered preview beside the label in the completion documentation.
          (picture === '' ? '' : `${picture}\n\n`) +
          (definition.detail === undefined ? '' : `${definition.detail}\n\n`) +
          `_${where}_`,
        sortText: `${sameFile ? '0' : '1'}${String(position).padStart(6, '0')}`,
      });
    });
  }

  if (wanted === 'citations' || wanted === 'both') {
    index.bibOrder.forEach((entry, position) => {
      if (!entry.key.toLowerCase().startsWith(prefix)) {
        return;
      }

      out.push({
        label: entry.key,
        insertText: entry.key,
        kind: 'citation',
        detail: citationDetail(entry.entry),
        documentation: citationDocumentation(entry.entry, entry.file),
        sortText: `${wanted === 'both' ? '2' : '0'}${String(position).padStart(6, '0')}`,
      });
    });
  }

  return out;
}

/** How a file reads in a list: the section file name. */
export function fileLabel(index: WorkspaceIndex, path: string): string {
  const file = index.project.files.find((candidate) => candidate.path === path);
  return file === undefined ? path : file.name;
}

/**
 * An equation's picture, as markdown the editor can draw at a chosen size.
 *
 * A plain image is drawn at the size it was rendered at, which is right for a
 * long equation and small for a short one -- and most equations are short -- so
 * `scale` multiplies that size. A picture is measured in points and drawn in
 * pixels at `96/72` of that, which is what makes scale 1 exactly what a plain
 * image would have been. An index that states no size gets the plain image: the
 * picture's own size is better than a guess.
 *
 * The HTML is what carries the size, and it is a subset of HTML that the editor
 * allows inside documentation (`img` with `width` and `height`).
 */
export function pictureMarkup(
  picture: Picture | undefined,
  label: string,
  scale: number,
): string {
  if (picture === undefined) {
    return '';
  }
  if (picture.width <= 0 || picture.height <= 0 || scale <= 0) {
    return `![${label}](${picture.image})`;
  }

  const pixels = (points: number): number =>
    Math.round((points * 96 * scale) / 72);

  return (
    `<img src="${picture.image}" alt="${label}"` +
    ` width="${pixels(picture.width)}" height="${pixels(picture.height)}">`
  );
}

