/**
 * The label and reference grammar of xpaper's Markdown.
 *
 * This is a port of `src/markdown/syntax.rs` and `src/preprocess/fence.rs`:
 * the editor uses the exact same label namespaces and syntax rules as the
 * compiler. The Rust tests for `find_bare_reference` and `parse_bracket` are
 * repeated in `test/grammar.test.ts`, keeping both sides in lockstep.
 *
 * Every offset in this module is a JavaScript string index -- UTF-16 code
 * units -- because that is what the VS Code API takes.
 */

/** The label namespaces xpaper recognizes, from `is_label_prefix`. */
export const LABEL_PREFIXES = [
  'fig',
  'tbl',
  'tab',
  'eq',
  'sec',
  'chap',
  'lst',
  'thm',
  'lem',
  'cor',
  'prp',
  'prop',
  'def',
  'ex',
  'exm',
  'rmk',
  'alg',
  'app',
  'note',
] as const;

/** Human names for the namespaces, for completion detail and hover. */
const PREFIX_NAMES: Record<string, string> = {
  fig: 'Figure',
  tbl: 'Table',
  tab: 'Table',
  eq: 'Equation',
  sec: 'Section',
  lst: 'Listing',
  thm: 'Theorem',
  lem: 'Lemma',
  cor: 'Corollary',
  prp: 'Proposition',
  prop: 'Proposition',
  def: 'Definition',
  ex: 'Example',
  exm: 'Example',
  rmk: 'Remark',
  alg: 'Algorithm',
  app: 'Appendix',
  note: 'Note',
};

/** The display name of a label's namespace, e.g. `fig` -> "Figure". */
export function prefixName(prefix: string): string | undefined {
  return PREFIX_NAMES[prefix.toLowerCase()];
}

/** Is `prefix` one of the namespaces that make a key a label? */
export function isLabelPrefix(prefix: string): boolean {
  return (LABEL_PREFIXES as readonly string[]).includes(prefix.toLowerCase());
}

/** Does this key name a label rather than a BibTeX entry, as `is_label_key` does? */
export function isLabelKey(key: string): boolean {
  const colon = key.indexOf(':');
  if (colon < 0) {
    return false;
  }
  return key.slice(colon + 1).length > 0 && isLabelPrefix(key.slice(0, colon));
}

/** Should this character be part of a key? Mirrors `is_key_char`. */
export function isKeyChar(c: string): boolean {
  return /[A-Za-z0-9_:.+\-/*]/.test(c);
}

const LABEL_TOKEN = /^[A-Za-z][A-Za-z0-9_:.+\-/*]*$/;

/** Is this token usable as a label id in an attribute block? */
export function isLabelToken(token: string): boolean {
  return LABEL_TOKEN.test(token);
}

/** The character before `index`, following surrogate pairs. */
function charBefore(text: string, index: number): string | undefined {
  if (index <= 0) {
    return undefined;
  }
  const code = text.charCodeAt(index - 1);
  if (code >= 0xdc00 && code <= 0xdfff && index >= 2) {
    return text.slice(index - 2, index);
  }
  return text[index - 1];
}

/** A bare cross-reference, e.g. `@fig:plot` or `@Fig:plot`. */
export interface BareReference {
  /** The label, with a lower-cased namespace: `fig:plot`. */
  label: string;
  /** True when the source capitalizes the namespace, as in `@Sec:`. */
  capitalized: boolean;
  /** Start of the `@`. */
  start: number;
  /** End of the label. */
  end: number;
}

/**
 * Find every bare cross-reference in `text`.
 *
 * The rules are `find_bare_reference`'s: an `@` at a word boundary, a
 * namespace from the allow-list, and a label that does not end in sentence
 * punctuation (`@eq:x.` references `eq:x`).
 */
export function findBareReferences(text: string): BareReference[] {
  const out: BareReference[] = [];
  let i = 0;

  while (i < text.length) {
    const at = text.indexOf('@', i);
    if (at < 0) {
      break;
    }

    const previous = charBefore(text, at);
    if (previous !== undefined && /[\p{L}\p{N}_]/u.test(previous)) {
      i = at + 1;
      continue;
    }

    let p = at + 1;
    while (p < text.length && /[A-Za-z]/.test(text[p] as string)) {
      p += 1;
    }

    const prefix = text.slice(at + 1, p);
    if (prefix.length === 0 || text[p] !== ':' || !isLabelPrefix(prefix)) {
      i = at + 1;
      continue;
    }

    let k = p + 1;
    while (k < text.length && isKeyChar(text[k] as string)) {
      k += 1;
    }
    while (k > p + 1 && '.,;:'.includes(text[k - 1] as string)) {
      k -= 1;
    }

    if (k === p + 1) {
      i = at + 1;
      continue;
    }

    out.push({
      label: `${prefix.toLowerCase()}:${text.slice(p + 1, k)}`,
      capitalized: /[A-Z]/.test(prefix[0] as string),
      start: at,
      end: k,
    });
    i = k;
  }

  return out;
}

/** A citation to a BibTeX entry. */
export interface Citation {
  /** Text before the key, e.g. "see" in `[see @key]`. */
  prefix: string;
  /** The BibTeX key. */
  key: string;
  /** Text after the key, e.g. "p. 33" in `[@key, p. 33]`. */
  suffix: string;
  /** True for `[-@key]`, which suppresses the author name. */
  suppressAuthor: boolean;
  /** Start of the key. */
  keyStart: number;
  /** End of the key. */
  keyEnd: number;
}

/** A cross-reference to a labeled object, inside brackets. */
export interface BracketReference {
  /** Text before the key. */
  prefix: string;
  /** The label being referenced. */
  key: string;
  /** Text after the key. */
  suffix: string;
  /** Start of the key. */
  keyStart: number;
  /** End of the key. */
  keyEnd: number;
}

/** One element of a bracketed group. */
export type BracketItem =
  | { kind: 'text'; text: string }
  | ({ kind: 'citation' } & Citation)
  | ({ kind: 'reference' } & BracketReference);

/** Split on `;`, keeping each part's offset within `inner`. */
function splitSemicolons(
  inner: string,
): { text: string; start: number }[] {
  const parts: { text: string; start: number }[] = [];
  let start = 0;

  for (let i = 0; i <= inner.length; i += 1) {
    if (i === inner.length || inner[i] === ';') {
      parts.push({ text: inner.slice(start, i), start });
      start = i + 1;
    }
  }

  return parts;
}

/**
 * Parse the inside of a `[...]` group, as `parse_bracket` does.
 *
 * Returns `undefined` when the group holds no `@key`, so the caller treats it
 * as ordinary text. `offset` is where `inner` starts in the document; the keys
 * that come back carry document offsets, so a caller can map a cursor position
 * back to a key without knowing how the group was split.
 */
export function parseBracketGroup(
  inner: string,
  offset = 0,
): BracketItem[] | undefined {
  if (!inner.includes('@')) {
    return undefined;
  }

  const items: BracketItem[] = [];
  let sawMarker = false;

  for (const part of splitSemicolons(inner)) {
    const raw = part.text;
    const trimmed = raw.trim();
    const at = trimmed.indexOf('@');

    if (at < 0) {
      if (trimmed.length > 0) {
        items.push({ kind: 'text', text: trimmed });
      }
      continue;
    }

    // `trim()` moves the start; track it so key offsets stay exact.
    const trimmedStart = part.start + (raw.length - raw.trimStart().length);
    const keyFrom = trimmedStart + at + 1;

    let keyTo = keyFrom;
    while (keyTo < inner.length && isKeyChar(inner[keyTo] as string)) {
      keyTo += 1;
    }

    const key = inner.slice(keyFrom, keyTo);
    if (key.length === 0) {
      items.push({ kind: 'text', text: trimmed });
      continue;
    }

    let prefix = trimmed.slice(0, at).trim();
    const suppressAuthor = prefix.endsWith('-');
    if (suppressAuthor) {
      prefix = prefix.slice(0, -1).trimEnd();
    }

    const rest = trimmed.slice(at + 1 + key.length);
    const suffix = rest.trimStart().startsWith(',')
      ? rest.trimStart().slice(1).trim()
      : rest.trim();

    sawMarker = true;

    const keyStart = offset + keyFrom;
    const keyEnd = offset + keyTo;

    if (isLabelKey(key) && !suppressAuthor) {
      items.push({
        kind: 'reference',
        prefix,
        key,
        suffix,
        keyStart,
        keyEnd,
      });
    } else {
      items.push({
        kind: 'citation',
        prefix,
        key,
        suffix,
        suppressAuthor,
        keyStart,
        keyEnd,
      });
    }
  }

  return sawMarker ? items : undefined;
}

/** A place where a label or a BibTeX key is used. */
export interface Usage {
  /** Which kind of key this is. */
  kind: 'reference' | 'citation';
  /** The label or BibTeX key. */
  key: string;
  /**
   * Start of the written token. For a bare reference that includes the `@`,
   * the way `find_bare_reference` reports it, so that the whole `@eq:x` is
   * one target for hover and go-to-definition.
   */
  start: number;
  /** End of the written token. */
  end: number;
  /** How the use is written, for hover. */
  form: 'bare' | 'bracket' | 'latex';
}

const LATEX_CITE =
  /\\(?:cite|citep|citet|citealp|citeauthor|citeyear|citeyearpar|autocite|parencite|textcite|footcite|supercite)\*?(?:\[[^\]]*\])*\{([^}]*)\}/g;
const LATEX_REF =
  /\\(?:ref|eqref|cref|Cref|autoref|pageref|nameref)\{([^}]*)\}/g;

/** Raw LaTeX usages (`\cite`, `\ref`, `\cref`, ...) with optional `baseOffset`. */
function findLatexUsages(text: string, baseOffset = 0): Usage[] {
  const out: Usage[] = [];

  for (const match of text.matchAll(LATEX_CITE)) {
    const inner = match[1] as string;
    const base = baseOffset + (match.index ?? 0) + match[0].indexOf('{') + 1;
    let offset = 0;
    for (const raw of inner.split(',')) {
      const key = raw.trim();
      if (key.length > 0) {
        const start = base + offset + raw.indexOf(key);
        out.push({ kind: 'citation', key, start, end: start + key.length, form: 'latex' });
      }
      offset += raw.length + 1;
    }
  }

  for (const match of text.matchAll(LATEX_REF)) {
    const inner = match[1] as string;
    const base = baseOffset + (match.index ?? 0) + match[0].indexOf('{') + 1;
    let offset = 0;
    for (const raw of inner.split(',')) {
      const key = raw.trim();
      if (key.length > 0) {
        const start = base + offset + raw.indexOf(key);
        out.push({ kind: 'reference', key, start, end: start + key.length, form: 'latex' });
      }
      offset += raw.length + 1;
    }
  }

  return out;
}

/**
 * Find every label and citation use in a Markdown document.
 *
 * Code is masked first -- a fenced block or a code span is an example, not a
 * reference -- while raw LaTeX fenced blocks (`{=latex}` / `{=tex}`) are
 * scanned for `\cite{...}` and `\ref`/`\cref{...}` usages, and bracketed groups
 * are read before bare references so `[@eq:x]` counts once.
 */
export function findUsages(text: string): Usage[] {
  const { masked, rawLatex } = scanCode(text);
  const out: Usage[] = [];
  const blanked = masked.split('');

  // Bracketed groups: `[@key]`, `[see @key, p. 33]`, `[@a; @b]`.
  for (let i = 0; i < masked.length; i += 1) {
    if (masked[i] !== '[') {
      continue;
    }

    const close = masked.indexOf(']', i + 1);
    if (close < 0) {
      continue;
    }

    const inner = text.slice(i + 1, close);
    const items = parseBracketGroup(inner, i + 1);
    if (items === undefined) {
      continue;
    }

    for (const item of items) {
      if (item.kind === 'citation') {
        out.push({
          kind: 'citation',
          key: item.key,
          start: item.keyStart,
          end: item.keyEnd,
          form: 'bracket',
        });
      } else if (item.kind === 'reference') {
        out.push({
          kind: 'reference',
          key: item.key,
          start: item.keyStart,
          end: item.keyEnd,
          form: 'bracket',
        });
      }
    }

    for (let j = i; j <= close; j += 1) {
      blanked[j] = ' ';
    }

    i = close;
  }

  for (const bare of findBareReferences(blanked.join(''))) {
    out.push({
      kind: 'reference',
      key: bare.label,
      start: bare.start,
      end: bare.end,
      form: 'bare',
    });
  }

  out.push(...findLatexUsages(masked));
  for (const block of rawLatex) {
    out.push(...findLatexUsages(maskLatexComments(block.body), block.bodyStart));
  }

  return out.sort((a, b) => a.start - b.start);
}

/**
 * The use that `offset` sits in, if any.
 *
 * A bare reference's range includes its `@`, so a cursor on either the `@` or
 * the key finds the same reference; the end is inclusive, so a cursor just
 * past the last character still does.
 */
export function usageAt(text: string, offset: number): Usage | undefined {
  return findUsages(text).find(
    (usage) => offset >= usage.start && offset <= usage.end,
  );
}

/** The key a citation spells, and where the key itself is written. */
export interface CitationAt {
  /** The citation key, e.g. `hughes:00`. */
  key: string;
  /** Offset of the key's first character. */
  start: number;
  /** Offset just past the key's last character. */
  end: number;
}

/**
 * The citation the cursor is in, or nothing when it is in no citation.
 *
 * A citation is the one use whose subject is not in the document: a label
 * resolves to where it is written, and a key resolves to an entry in a
 * bibliography the editor only reads. So this is what says whether the word
 * under the cursor is something a panel can be opened on, and it answers only
 * for a citation -- a bare `@eq:x` is a reference and belongs to the jump the
 * definition provider already does.
 *
 * The range is the key's own, so a caller can select it: it begins after the
 * `[@` or `\cite{` and ends before a page locator, which the key does not
 * include.
 */
export function citationAt(text: string, offset: number): CitationAt | undefined {
  const usage = usageAt(text, offset);
  if (usage === undefined || usage.kind !== 'citation') {
    return undefined;
  }

  // A bracketed usage's range is the key but for its `@`; a LaTeX usage's is
  // the key inside the command's `{...}`. The key is what both must give back.
  const written = text.slice(usage.start, usage.end);
  const at = written.lastIndexOf(usage.key);
  if (at < 0) {
    return undefined;
  }

  return {
    key: usage.key,
    start: usage.start + at,
    end: usage.start + at + usage.key.length,
  };
}

/** How a label is defined in the source. */
export type DefinitionForm =
  | 'attribute'
  | 'fence-label'
  | 'latex-label';

/** A label definition. */
export interface LabelDefinition {
  /** The label text, e.g. `eq:momentum-balance`. */
  label: string;
  /** The namespace, when the label has one from the allow-list. */
  prefix?: string;
  /** Where the label text starts. */
  start: number;
  /** Where the label text ends. */
  end: number;
  /** How it was written. */
  form: DefinitionForm;
  /** A heading, a caption or an image's alt text, when the source has one. */
  detail?: string;
}

/** Raw LaTeX fenced block (`{=latex}` / `{=tex}`) preserved for LaTeX scanning. */
export interface RawLatexBlock {
  /** Body text inside the fence (between opening and closing fence lines). */
  body: string;
  /** Document offset where `body` starts. */
  bodyStart: number;
}

/** The result of masking code: the text, fence info strings, and raw LaTeX blocks. */
export interface CodeScan {
  /** `text` with fenced blocks and code spans replaced by spaces. */
  masked: string;
  /**
   * Each fenced block's info string -- the attribute block, over as many lines
   * as it takes -- with the document offset it starts at. The string is a
   * contiguous slice of `text`, so a match's offset within it is a document
   * offset once added to `infoStart`.
   */
  fences: { info: string; infoStart: number }[];
  /** Closed raw LaTeX fenced blocks (`{=latex}` or `{=tex}`). */
  rawLatex: RawLatexBlock[];
}

/** Does `info` open a raw LaTeX fenced block (`{=latex}`, `{=tex}`, etc.)? */
function isRawLatexFence(info: string): boolean {
  const trimmed = info.trim();
  const inner =
    trimmed.startsWith('{') && trimmed.endsWith('}')
      ? trimmed.slice(1, -1).trim()
      : trimmed;
  return /^=[ \t]*(?:latex|tex)$/i.test(inner);
}

/** Replace unescaped `%` comments to end-of-line with spaces, keeping offsets 1:1. */
function maskLatexComments(body: string): string {
  const out = body.split('');
  let i = 0;

  while (i < body.length) {
    if (body[i] === '%') {
      let backslashes = 0;
      for (let k = i - 1; k >= 0 && body[k] === '\\'; k -= 1) {
        backslashes += 1;
      }
      if (backslashes % 2 === 0) {
        while (i < body.length && body[i] !== '\n') {
          out[i] = ' ';
          i += 1;
        }
        continue;
      }
    }
    i += 1;
  }

  return out.join('');
}

/** Scan balanced `{...}` starting at `openBrace`, returning inner content or undefined. */
function readBalancedGroup(text: string, openBrace: number): string | undefined {
  if (text[openBrace] !== '{') {
    return undefined;
  }

  let depth = 0;
  let i = openBrace;
  while (i < text.length) {
    const ch = text[i] as string;
    if (ch === '\\' && i + 1 < text.length) {
      i += 2;
      continue;
    }
    if (ch === '{') {
      depth += 1;
    } else if (ch === '}') {
      depth -= 1;
      if (depth === 0) {
        return text.slice(openBrace + 1, i);
      }
    }
    i += 1;
  }

  return undefined;
}

/** Extract the nearest `\caption{...}` text around `labelOffset` in a raw LaTeX block. */
function extractLatexCaption(cleanBody: string, labelOffset: number): string | undefined {
  const captions: { start: number; text: string }[] = [];
  const cmd = '\\caption';
  let pos = 0;

  while (pos < cleanBody.length) {
    const at = cleanBody.indexOf(cmd, pos);
    if (at < 0) {
      break;
    }
    const afterCmd = at + cmd.length;
    if (afterCmd < cleanBody.length && /[A-Za-z]/.test(cleanBody[afterCmd] as string)) {
      pos = afterCmd;
      continue;
    }

    let cursor = afterCmd;
    while (cursor < cleanBody.length && /\s/.test(cleanBody[cursor] as string)) {
      cursor += 1;
    }

    // Optional `[short caption]` before `{full caption}`.
    if (cleanBody[cursor] === '[') {
      let brackets = 0;
      let braces = 0;
      while (cursor < cleanBody.length) {
        const ch = cleanBody[cursor] as string;
        if (ch === '\\' && cursor + 1 < cleanBody.length) {
          cursor += 2;
          continue;
        }
        if (ch === '{') {
          braces += 1;
        } else if (ch === '}' && braces > 0) {
          braces -= 1;
        } else if (ch === '[' && braces === 0) {
          brackets += 1;
        } else if (ch === ']' && braces === 0) {
          brackets -= 1;
          if (brackets === 0) {
            cursor += 1;
            break;
          }
        }
        cursor += 1;
      }
      while (cursor < cleanBody.length && /\s/.test(cleanBody[cursor] as string)) {
        cursor += 1;
      }
    }

    if (cleanBody[cursor] === '{') {
      const inner = readBalancedGroup(cleanBody, cursor);
      if (inner !== undefined) {
        const normalized = inner.replace(/\s+/g, ' ').trim();
        if (normalized.length > 0) {
          captions.push({ start: at, text: normalized });
        }
      }
    }

    pos = afterCmd;
  }

  if (captions.length === 0) {
    return undefined;
  }

  let best: string | undefined;
  for (const cap of captions) {
    if (cap.start <= labelOffset) {
      best = cap.text;
    } else {
      break;
    }
  }
  return best ?? captions[0]?.text;
}

/** Are the braces in `s` balanced, ignoring those inside quotes? */
function bracesBalanced(s: string): boolean {
  let depth = 0;
  let quoted = false;
  let escaped = false;

  for (const c of s) {
    if (escaped) {
      escaped = false;
      continue;
    }
    if (c === '\\') {
      escaped = true;
    } else if (c === '"') {
      quoted = !quoted;
    } else if (c === '{' && !quoted) {
      depth += 1;
    } else if (c === '}' && !quoted) {
      depth -= 1;
      if (depth === 0) {
        return true;
      }
    }
  }

  return false;
}

/** The marker character and run length of a fence line, if it is one. */
function fenceMarker(line: string): { marker: string; run: number; indent: number } | undefined {
  const trimmed = line.trimStart();
  const indent = line.length - trimmed.length;
  if (indent > 3) {
    return undefined;
  }

  const marker = trimmed[0];
  if (marker !== '`' && marker !== '~') {
    return undefined;
  }

  let run = 0;
  while (trimmed[run] === marker) {
    run += 1;
  }

  return run >= 3 ? { marker, run, indent } : undefined;
}

/** Does `line` close a fence opened with `marker` and `run`? */
function closesFence(line: string, marker: string, run: number): boolean {
  const trimmed = line.trimStart();
  let count = 0;
  while (trimmed[count] === marker) {
    count += 1;
  }
  return count >= run && trimmed.slice(count).trim().length === 0;
}

/** Lines with their offsets, so a scan can report document positions. */
function lines(text: string): { text: string; start: number; end: number }[] {
  const out: { text: string; start: number; end: number }[] = [];
  let start = 0;

  while (start < text.length) {
    let end = text.indexOf('\n', start);
    end = end < 0 ? text.length : end + 1;
    out.push({ text: text.slice(start, end), start, end });
    start = end;
  }

  return out;
}

/**
 * Mask fenced blocks and code spans, keeping the document's offsets intact.
 *
 * The info string of a fenced block is *not* masked: it is where the
 * preprocessor's `label="tbl:..."` lives, so it is returned separately for the
 * definition scan to read while references inside the block are ignored.
 */
export function scanCode(text: string): CodeScan {
  const all = lines(text);
  const masked = text.split('');
  const fences: { info: string; infoStart: number }[] = [];
  const rawLatex: RawLatexBlock[] = [];
  let i = 0;

  while (i < all.length) {
    const line = all[i] as { text: string; start: number; end: number };
    const marker = fenceMarker(line.text);

    if (marker === undefined) {
      maskCodeSpans(line, masked);
      i += 1;
      continue;
    }

    // The info string may run over several lines: keep reading a
    // leading attribute block until its braces balance. `buffer` stays a
    // contiguous slice of the document, so its offsets remain document
    // offsets -- it only ever drops leading whitespace.
    const rest = line.text.slice(marker.indent + marker.run);
    const restStart = line.start + marker.indent + marker.run;
    let next = i + 1;
    const infoStart = restStart + (rest.length - rest.trimStart().length);
    let info = rest.trimStart();
    if (info.startsWith('{')) {
      while (!bracesBalanced(info) && next < all.length) {
        info += (all[next] as { text: string }).text;
        next += 1;
      }
    }
    fences.push({ info, infoStart });

    let close = next;
    while (close < all.length && !closesFence((all[close] as { text: string }).text, marker.marker, marker.run)) {
      close += 1;
    }

    if (close >= all.length) {
      // Unterminated: not a fence after all.
      maskCodeSpans(line, masked);
      i += 1;
      continue;
    }

    if (next < close && isRawLatexFence(info)) {
      const bodyStart = (all[next] as { start: number }).start;
      const bodyEnd = (all[close] as { start: number }).start;
      rawLatex.push({ body: text.slice(bodyStart, bodyEnd), bodyStart });
    }

    for (let j = line.start; j < (all[close] as { text: string; end: number }).end; j += 1) {
      masked[j] = masked[j] === '\n' ? '\n' : ' ';
    }

    i = close + 1;
  }

  return { masked: masked.join(''), fences, rawLatex };
}

/** Blank single-line code spans in one line. */
function maskCodeSpans(
  line: { text: string; start: number },
  masked: string[],
): void {
  let i = 0;

  while (i < line.text.length) {
    if (line.text[i] !== '`') {
      i += 1;
      continue;
    }

    let run = 0;
    while (line.text[i + run] === '`') {
      run += 1;
    }

    const closer = line.text.indexOf('`'.repeat(run), i + run);
    if (closer < 0) {
      i += run;
      continue;
    }

    for (let j = line.start + i; j < line.start + closer + run; j += 1) {
      masked[j] = ' ';
    }

    i = closer + run;
  }
}

/**
 * Find every label definition in a Markdown document.
 *
 * The forms `xpaper` recognizes: `{#eq:...}` after display mathematics,
 * `{#sec:...}` on a heading, `{#fig:...}` on an image, `label="tbl:..."` in a
 * fence's attribute block, and `\label{...}` for raw LaTeX.
 *
 * Headings without an attribute get an automatic `sec:<slug>` label from the
 * compiler, whereas explicit `{#sec:...}` attributes define stable targets for
 * completion and jump-to-definition.
 */
export function findDefinitions(text: string): LabelDefinition[] {
  const { masked, fences, rawLatex } = scanCode(text);
  const out: LabelDefinition[] = [];

  const push = (definition: LabelDefinition): void => {
    out.push(definition);
  };

  // `{#id}` attribute blocks, in prose.
  const attribute = /\{([^{}]*)\}/g;
  for (const match of masked.matchAll(attribute)) {
    const inner = match[1] as string;
    const hash = inner.indexOf('#');
    if (hash < 0) {
      continue;
    }

    let end = hash + 1;
    while (end < inner.length && isKeyChar(inner[end] as string)) {
      end += 1;
    }

    const token = inner.slice(hash + 1, end);
    if (!isLabelToken(token)) {
      continue;
    }

    const start = (match.index ?? 0) + 1 + hash + 1;
    const lineStart = masked.lastIndexOf('\n', start) + 1;
    const lineEnd = masked.indexOf('\n', start);
    const line = masked.slice(lineStart, lineEnd < 0 ? masked.length : lineEnd);

    push({
      label: token,
      prefix: isLabelKey(token) ? token.slice(0, token.indexOf(':')).toLowerCase() : undefined,
      start,
      end: start + token.length,
      form: 'attribute',
      detail: detailFor(line, token),
    });
  }

  // `label="tbl:..."` in a fenced block's attribute block.
  for (const fence of fences) {
    const match = /\blabel\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s}]+))/.exec(fence.info);
    if (match === null) {
      continue;
    }

    const value = match[1] ?? match[2] ?? match[3] ?? '';
    if (value.length === 0) {
      continue;
    }

    const start = fence.infoStart + (match.index ?? 0) + match[0].indexOf(value);
    const end = start + value.length;
    const detail = captionOf(fence.info);
    const prefix = isLabelKey(value)
      ? value.slice(0, value.indexOf(':')).toLowerCase()
      : undefined;

    push({ label: value, prefix, start, end, form: 'fence-label', detail });
  }

  // `\label{...}` in raw LaTeX (un-fenced prose or `{=latex}` / `{=tex}` blocks).
  for (const match of masked.matchAll(/\\label\{([^{}]+)\}/g)) {
    const raw = match[1] as string;
    const label = raw.trim();
    if (label.length === 0 || label.includes('\\')) {
      continue;
    }

    const start = (match.index ?? 0) + match[0].indexOf('{') + 1 + raw.indexOf(label);
    push({
      label,
      prefix: isLabelKey(label) ? label.slice(0, label.indexOf(':')).toLowerCase() : undefined,
      start,
      end: start + label.length,
      form: 'latex-label',
    });
  }

  for (const block of rawLatex) {
    const clean = maskLatexComments(block.body);
    for (const match of clean.matchAll(/\\label\{([^{}]+)\}/g)) {
      const raw = match[1] as string;
      const label = raw.trim();
      if (label.length === 0 || label.includes('\\')) {
        continue;
      }

      const localIndex = match.index ?? 0;
      const start = block.bodyStart + localIndex + match[0].indexOf('{') + 1 + raw.indexOf(label);
      push({
        label,
        prefix: isLabelKey(label) ? label.slice(0, label.indexOf(':')).toLowerCase() : undefined,
        start,
        end: start + label.length,
        form: 'latex-label',
        detail: extractLatexCaption(clean, localIndex),
      });
    }
  }

  return out.sort((a, b) => a.start - b.start);
}

/** A heading's text without the Markdown that does not reach the slug. */
function plainHeading(title: string): string {
  return title
    .replace(/`([^`]*)`/g, '$1')
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/[*_]/g, '')
    .replace(/\$/g, '')
    .replace(/\{[^{}]*\}\s*$/, '')
    .trim();
}

/** What a definition's line says about it, for hover. */
function detailFor(line: string, token: string): string | undefined {
  const image = /!\[([^\]]*)\]\([^)]*\)\s*\{[^{}]*$/.exec(line.slice(0, line.indexOf(token)));
  if (image !== null) {
    return (image[1] as string).trim();
  }

  const heading = /^#{1,6}[ \t]+(.*)$/.exec(line);
  if (heading !== null) {
    return plainHeading((heading[1] as string).trim());
  }

  return undefined;
}

/** The `caption="..."` of a fence's attribute block, if it has one. */
function captionOf(info: string): string | undefined {
  const match = /\bcaption\s*=\s*"((?:[^"\\]|\\.)*)"/.exec(info);
  return match === null ? undefined : (match[1] as string);
}
