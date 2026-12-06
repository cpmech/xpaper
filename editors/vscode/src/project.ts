/**
 * Reading an xpaper project from `xpaper.toml` and numbered section files.
 *
 * The order of files follows `src/discover.rs`: numbered Markdown files at
 * the project root sorted numerically, with `[paper] appendix-from` marking
 * where appendices start.
 */

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';

import { parse } from 'smol-toml';

/** One Markdown file that is part of the paper. */
export interface ProjectFile {
  /** The absolute path of the Markdown source. */
  path: string;
  /** The section's file name, e.g. `01-introduction.md`. */
  name: string;
  /** Whether this file is a main section or an appendix. */
  section: 'section' | 'appendix';
}

/** The picture of what a reference names: an equation or a figure. */
export interface Picture {
  /** Where it is, relative to the build directory. */
  image: string;
  /** How wide it was rendered, in points. */
  width: number;
  /** How tall it was rendered, in points. */
  height: number;
}

/** Everything the extension needs to know about one xpaper project. */
export interface Project {
  /** The directory holding `xpaper.toml`. */
  root: string;
  /** The configuration file itself. */
  configPath: string;
  /** The paper title, for messages and webview titles. */
  title: string;
  /** The paper's numbered Markdown files, in order. */
  files: ProjectFile[];
  /** Bibliography files resolved for this paper. */
  bibFiles: string[];
  /** The picture of each labeled equation and figure, by label. */
  pictures: Map<string, Picture>;
  /** The build directory, where generated artifacts live. */
  buildDir: string;
  /** Files the configuration names that do not exist. */
  missing: string[];
}

/** The result of reading a project: a project, or why there is none. */
export type ProjectLoad =
  | { ok: true; project: Project }
  | { ok: false; error: string };

function table(value: unknown): Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

function readTitle(value: unknown): string {
  if (typeof value === 'string') {
    return value.trim();
  }
  if (Array.isArray(value)) {
    return value
      .filter((item): item is string => typeof item === 'string')
      .map((s) => s.trim())
      .filter((s) => s.length > 0)
      .join(' ');
  }
  return '';
}

function isFile(path: string): boolean {
  try {
    return statSync(path).isFile();
  } catch {
    return false;
  }
}

/**
 * Find the `xpaper.toml` that governs `startDir`, searching upwards.
 */
export function findConfig(startDir: string): string | undefined {
  let dir = resolve(startDir);

  for (;;) {
    const candidate = join(dir, 'xpaper.toml');
    if (isFile(candidate)) {
      return candidate;
    }

    const parent = dirname(dir);
    if (parent === dir) {
      return undefined;
    }
    dir = parent;
  }
}

/** Read a project from `xpaper.toml`. */
export function loadProject(configPath: string): ProjectLoad {
  const absolute = resolve(configPath);

  let source: string;
  try {
    source = readFileSync(absolute, 'utf8');
  } catch (error) {
    return { ok: false, error: `cannot read ${absolute}: ${String(error)}` };
  }

  let document: Record<string, unknown>;
  try {
    document = table(parse(source));
  } catch (error) {
    return { ok: false, error: `cannot parse ${absolute}: ${String(error)}` };
  }

  const root = dirname(absolute);
  const project = table(document['project']);
  const title = readTitle(project['title']);
  const missing: string[] = [];

  const appendixFrom = positiveInteger(table(document['paper'])['appendix-from']);
  const numbered = numberedMarkdown(root);
  const files: ProjectFile[] = numbered.map(({ number: order, path }) => ({
    path,
    name: basename(path),
    section:
      appendixFrom !== undefined && order >= appendixFrom ? 'appendix' : 'section',
  }));

  const buildDir = resolve(root, BUILD_DIR);

  return {
    ok: true,
    project: {
      root,
      configPath: absolute,
      title,
      files,
      bibFiles: bibliography(root, buildDir),
      pictures: picturesIn(buildDir),
      buildDir,
      missing,
    },
  };
}

/** Where xpaper builds, relative to the project root. */
const BUILD_DIR = 'build';

/** A positive integer, when the configuration gives one. */
function positiveInteger(value: unknown): number | undefined {
  return typeof value === 'number' && Number.isInteger(value) && value > 0
    ? value
    : undefined;
}

/**
 * The numbered Markdown files in a directory, sorted numerically then by name.
 */
function numberedMarkdown(dir: string): { number: number; path: string }[] {
  const out: { number: number; path: string }[] = [];

  let entries: string[];
  try {
    entries = readdirSync(dir);
  } catch {
    return out;
  }

  for (const entry of entries) {
    if (!entry.endsWith('.md')) {
      continue;
    }
    const dash = entry.indexOf('-');
    if (dash <= 0 || dash === entry.length - 4) {
      continue;
    }
    const order = Number(entry.slice(0, dash));
    if (!Number.isInteger(order) || order <= 0) {
      continue;
    }
    const path = join(dir, entry);
    if (isFile(path)) {
      out.push({ number: order, path });
    }
  }

  out.sort((a, b) => a.number - b.number || a.path.localeCompare(b.path));
  return out;
}

/**
 * Bibliography files for the project: `<root>/references.bib` and/or
 * `<buildDir>/references.bib` when present on disk.
 */
function bibliography(root: string, buildDir: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const candidate of [
    resolve(root, 'references.bib'),
    resolve(buildDir, 'references.bib'),
  ]) {
    if (!seen.has(candidate) && isFile(candidate)) {
      seen.add(candidate);
      out.push(candidate);
    }
  }
  return out;
}

/**
 * The picture of each labeled equation and figure, by label.
 */
function picturesIn(buildDir: string): Map<string, Picture> {
  const pictures = new Map<string, Picture>();

  for (const index of ['equations.toml', 'figures.toml']) {
    let text: string;
    try {
      text = readFileSync(resolve(buildDir, index), 'utf8');
    } catch {
      continue;
    }

    let parsed: unknown;
    try {
      parsed = parse(text);
    } catch {
      continue;
    }

    const entries = table(parsed)['pictures'];
    if (!Array.isArray(entries)) {
      continue;
    }

    for (const entry of entries) {
      const row = table(entry);
      const label = row['label'];
      const image = row['image'];

      if (typeof label !== 'string' || typeof image !== 'string') {
        continue;
      }
      if (!isFile(resolve(buildDir, image))) {
        continue;
      }

      pictures.set(label, {
        image,
        width: measurement(row['width']),
        height: measurement(row['height']),
      });
    }
  }

  return pictures;
}

/** A size an index states, or nothing, which leaves the picture its own. */
function measurement(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : 0;
}
