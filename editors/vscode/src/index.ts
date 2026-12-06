/**
 * The workspace index: every label, every use, every bibliography key.
 *
 * The writer has no equivalent: it writes LaTeX and records nothing about what
 * it saw (`src/markdown/writer.rs` used to gather a `DocumentState` that
 * nothing read). So this index is built here, from the sources, rather than
 * from a build or from the compiler. Nothing here touches the filesystem
 * directly: the caller supplies how to read a file, so the index can be tested
 * against fixtures and, in the editor, against whatever is on disk right now.
 */

import { findDefinitions, findUsages, prefixName } from './grammar.ts';
import type { LabelDefinition, Usage } from './grammar.ts';
import { parseBib } from './bib.ts';
import type { BibEntry } from './bib.ts';
import type { Project } from './project.ts';

/** A label definition, and the file that holds it. */
export interface DefinitionEntry extends LabelDefinition {
  /** The absolute path of the file defining it. */
  file: string;
  /** The file's position in the document, for ordering. */
  order: number;
}

/** A use of a label or a BibTeX key, and the file that holds it. */
export interface UseEntry extends Usage {
  /** The absolute path of the file using it. */
  file: string;
  /** The file's position in the document, for ordering. */
  order: number;
}

/** A bibliography key, and the file that defines it. */
export interface BibKey {
  /** The citation key. */
  key: string;
  /** The entry, for completion detail and hover. */
  entry: BibEntry;
  /** The absolute path of the `.bib` file. */
  file: string;
}

/** What one document file contributed. */
export interface FileIndex {
  /** The absolute path. */
  path: string;
  /** The file's position in the document. */
  order: number;
  /** The text the index was built from, which a diagnostic needs to place. */
  text: string;
  /** The labels it defines. */
  definitions: LabelDefinition[];
  /** The labels and keys it uses. */
  usages: Usage[];
}

/** Everything the extension knows about a project. */
export interface WorkspaceIndex {
  /** The project the index was built from. */
  project: Project;
  /** The document's files, in order. */
  files: FileIndex[];
  /** The files by absolute path. */
  byPath: Map<string, FileIndex>;
  /** Label -> the definitions of it. */
  definitions: Map<string, DefinitionEntry[]>;
  /** Label -> the uses of it. */
  references: Map<string, UseEntry[]>;
  /** BibTeX key -> the uses of it. */
  citations: Map<string, UseEntry[]>;
  /** BibTeX key -> the entries defining it. */
  bib: Map<string, BibKey[]>;
  /** Every bibliography key, in file order. */
  bibOrder: BibKey[];
}

/** Read a file, returning `undefined` when it cannot be read. */
export type ReadFile = (path: string) => string | undefined;

/** Build the index for a project. */
export function buildIndex(
  project: Project,
  read: ReadFile,
): WorkspaceIndex {
  const files: FileIndex[] = [];
  const byPath = new Map<string, FileIndex>();
  const definitions = new Map<string, DefinitionEntry[]>();
  const references = new Map<string, UseEntry[]>();
  const citations = new Map<string, UseEntry[]>();

  project.files.forEach((file, order) => {
    const text = read(file.path);
    if (text === undefined) {
      return;
    }

    const index: FileIndex = {
      path: file.path,
      order,
      text,
      definitions: findDefinitions(text),
      usages: findUsages(text),
    };

    files.push(index);
    byPath.set(file.path, index);

    for (const definition of index.definitions) {
      const entry: DefinitionEntry = { ...definition, file: file.path, order };
      const existing = definitions.get(definition.label);
      if (existing === undefined) {
        definitions.set(definition.label, [entry]);
      } else {
        existing.push(entry);
      }
    }

    for (const usage of index.usages) {
      const entry: UseEntry = { ...usage, file: file.path, order };
      const target = usage.kind === 'reference' ? references : citations;
      const existing = target.get(usage.key);
      if (existing === undefined) {
        target.set(usage.key, [entry]);
      } else {
        existing.push(entry);
      }
    }
  });

  const bib = new Map<string, BibKey[]>();
  const bibOrder: BibKey[] = [];

  for (const path of project.bibFiles) {
    const text = read(path);
    if (text === undefined) {
      continue;
    }

    for (const entry of parseBib(text)) {
      const key: BibKey = { key: entry.key, entry, file: path };
      const existing = bib.get(entry.key);
      if (existing === undefined) {
        bib.set(entry.key, [key]);
        bibOrder.push(key);
      } else {
        existing.push(key);
      }
    }
  }

  return {
    project,
    files,
    byPath,
    definitions,
    references,
    citations,
    bib,
    bibOrder,
  };
}

/** Labels in the order a reader meets them, the current file's first. */
export function labelsFor(
  index: WorkspaceIndex,
  currentFile: string | undefined,
): DefinitionEntry[] {
  const all = [...index.definitions.values()].flat();
  return all.sort((a, b) => {
    const aLocal = a.file === currentFile ? 0 : 1;
    const bLocal = b.file === currentFile ? 0 : 1;
    return aLocal - bLocal || a.order - b.order || a.start - b.start;
  });
}

/** A label's namespace name, e.g. "Equation", or "Label" when it has none. */
export function kindName(definition: DefinitionEntry): string {
  return definition.prefix === undefined
    ? 'Label'
    : (prefixName(definition.prefix) ?? 'Label');
}

/** A one-line description of a label, for a completion item's detail. */
export function describeLabel(
  definition: DefinitionEntry,
  project: Project,
): string {
  const file = project.files.find((candidate) => candidate.path === definition.file);
  const where = file === undefined ? definition.file : file.name;

  return definition.detail === undefined
    ? `${kindName(definition)} — ${where}`
    : `${kindName(definition)} — ${definition.detail}`;
}

/** A problem the index can see without a build. */
export interface Problem {
  /** The file the problem is in. */
  file: string;
  /** Where the problem starts. */
  start: number;
  /** Where it ends. */
  end: number;
  /** What to say. */
  message: string;
}

/** Which problems to report. */
export interface ProblemOptions {
  /** Report a reference that no label defines. */
  unresolvedReferences: boolean;
  /** Report a citation that no `.bib` entry defines. */
  unresolvedCitations: boolean;
}

/** The Levenshtein distance between two strings, for a "did you mean". */
function editDistance(a: string, b: string): number {
  const previous = Array.from({ length: b.length + 1 }, (_, i) => i);

  for (let i = 1; i <= a.length; i += 1) {
    let diagonal = previous[0] as number;
    previous[0] = i;

    for (let j = 1; j <= b.length; j += 1) {
      const above = previous[j] as number;
      const cost = a[i - 1] === b[j - 1] ? 0 : 1;
      previous[j] = Math.min(
        (previous[j - 1] as number) + 1,
        above + 1,
        diagonal + cost,
      );
      diagonal = above;
    }
  }

  return previous[b.length] as number;
}

/** The closest known keys to one that resolves to nothing. */
function suggestions(key: string, candidates: string[]): string {
  const limit = Math.max(2, Math.floor(key.length / 4));
  const near = candidates
    .map((candidate) => ({
      candidate,
      distance: editDistance(key.toLowerCase(), candidate.toLowerCase()),
    }))
    .filter((entry) => entry.distance <= limit)
    .sort((a, b) => a.distance - b.distance || a.candidate.localeCompare(b.candidate))
    .slice(0, 3)
    .map((entry) => entry.candidate);

  return near.length === 0 ? '' : ` Did you mean ${near.join(', ')}?`;
}

/**
 * The problems a build would meet: a reference with no label, a citation with
 * no `.bib` entry, and a label written twice.
 *
 * Only labels written in the source are considered. A heading with no
 * attribute defines nothing that the two converters agree on, so it is not a
 * target, and `labelsFor` will not offer it.
 */
export function problems(
  index: WorkspaceIndex,
  options: ProblemOptions = {
    unresolvedReferences: true,
    unresolvedCitations: true,
  },
): Problem[] {
  const out: Problem[] = [];
  const labels = [...index.definitions.keys()];

  if (options.unresolvedReferences) {
    for (const [key, uses] of index.references) {
      if (index.definitions.has(key)) {
        continue;
      }
      // One message per key, however many times it is used.
      const message = `no label defines ${key}.${suggestions(key, labels)}`;
      for (const use of uses) {
        out.push({ file: use.file, start: use.start, end: use.end, message });
      }
    }
  }

  // Without a bibliography in reach, every citation would be a false alarm.
  if (options.unresolvedCitations && index.bibOrder.length > 0) {
    const keys = index.bibOrder.map((entry) => entry.key);
    for (const [key, uses] of index.citations) {
      if (index.bib.has(key)) {
        continue;
      }
      const message = `no .bib entry for ${key}.${suggestions(key, keys)}`;
      for (const use of uses) {
        out.push({ file: use.file, start: use.start, end: use.end, message });
      }
    }
  }

  for (const [label, definitions] of index.definitions) {
    if (definitions.length < 2) {
      continue;
    }

    for (const duplicate of definitions.slice(1)) {
      out.push({
        file: duplicate.file,
        start: duplicate.start,
        end: duplicate.end,
        message: `${label} is already defined in ${definitions[0]?.file ?? 'another file'}`,
      });
    }
  }

  return out;
}
