/**
 * The pictures tab: what a completion list cannot be.
 *
 * A completion list is for a reference you already have in mind; this is for one
 * you do not. The tab draws the pictures the tool has already made beside the
 * caption, so an author can inspect equations visually. `groups` joins
 * the labels the index found with the pictures the tool drew, in document order
 * grouped by section file, and `grid` is the document the panel inserts for them.
 */

import { labelsFor, kindName } from './index.ts';
import type { WorkspaceIndex } from './index.ts';
import { fileLabel } from './complete.ts';

/** One picture, as the panel lists it. */
export interface GalleryItem {
  /** The label a reference names. */
  label: string;
  /** The namespace, for filtering: `eq`, `fig`, ... */
  prefix: string;
  /** How the namespace reads: `Equation`, `Figure`, ... */
  kind: string;
  /** The caption, heading or alt text the source gave it, when it has one. */
  detail?: string;
  /** The picture, relative to the build directory. */
  image: string;
  /** The width it was drawn at, in points. */
  width: number;
  /** The height it was drawn at, in points. */
  height: number;
  /** Where the label starts in that file, for a jump. */
  start: number;
}

/** One file's worth of pictures. */
export interface GalleryGroup {
  /** How the file reads: the section file name. */
  title: string;
  /** The file's absolute path. */
  file: string;
  /** Its pictures, in the order they are written. */
  items: GalleryItem[];
}

/** What a picture's markup needs to resolve its image. */
export interface GalleryAssets {
  /** A picture's relative path, as something the webview may load. */
  imageUri: (image: string) => string;
}

/**
 * The pictures the project has, in document order, grouped by file.
 *
 * Only labels with a picture are listed: a project that has drawn nothing gets an
 * empty gallery rather than a list of everything it could not show. Labels of any
 * kind are welcome -- a table's caption is a picture of a table if the tool ever
 * draws one -- because the tab's job is to show whatever was drawn.
 */
export function groups(index: WorkspaceIndex): GalleryGroup[] {
  const out: GalleryGroup[] = [];
  const byFile = new Map<string, GalleryGroup>();

  for (const definition of labelsFor(index, undefined)) {
    const picture = index.project.pictures.get(definition.label);
    if (picture === undefined) {
      continue;
    }

    let group = byFile.get(definition.file);
    if (group === undefined) {
      group = {
        title: fileLabel(index, definition.file),
        file: definition.file,
        items: [],
      };
      byFile.set(definition.file, group);
      out.push(group);
    }

    group.items.push({
      label: definition.label,
      prefix: definition.prefix ?? '',
      kind: kindName(definition),
      detail: definition.detail,
      image: picture.image,
      width: picture.width,
      height: picture.height,
      start: definition.start,
    });
  }

  return out;
}

/** How many pictures the groups hold. */
export function count(groups: readonly GalleryGroup[]): number {
  return groups.reduce((total, group) => total + group.items.length, 0);
}

/** The namespaces the groups hold, in the order they are first written. */
export function kinds(groups: readonly GalleryGroup[]): string[] {
  const seen: string[] = [];

  for (const group of groups) {
    for (const item of group.items) {
      if (!seen.includes(item.prefix)) {
        seen.push(item.prefix);
      }
    }
  }

  return seen;
}

/** How a namespace reads in the filter: `Equations`, `Figures`. */
export function kindTitle(prefix: string, groups: readonly GalleryGroup[]): string {
  for (const group of groups) {
    for (const item of group.items) {
      if (item.prefix === prefix) {
        return `${item.kind}s`;
      }
    }
  }

  return prefix;
}

/** The pictures as the panel inserts them. */
export function grid(
  groups: readonly GalleryGroup[],
  assets: GalleryAssets,
): string {
  return groups
    .map(
      (group) => `<section class="group" data-file="${escape(group.file)}">
  <h2>${escape(group.title)} <span class="count">${group.items.length}</span></h2>
  <div class="grid">
${group.items.map((item) => card(item, assets)).join('\n')}
  </div>
</section>`,
    )
    .join('\n');
}

/** One picture and its label, as a card. */
function card(item: GalleryItem, assets: GalleryAssets): string {
  const text = [item.label, item.detail ?? ''].join(' ');
  const alt = item.detail === undefined ? item.label : `${item.label}: ${item.detail}`;

  return `    <div class="card" data-label="${escape(item.label)}" data-kind="${escape(
    item.prefix,
  )}" data-text="${escape(text)}">
      <img loading="lazy" src="${escape(assets.imageUri(item.image))}" alt="${escape(
        alt,
      )}" title="Insert @${escape(item.label)}">
      <div class="meta">
        <code>@${escape(item.label)}</code>
        ${item.detail === undefined ? '' : `<span class="detail">${escape(item.detail)}</span>`}
        <button class="reveal" title="Go to where it is written">go to definition</button>
      </div>
    </div>`;
}

/** Text as it may sit inside an HTML attribute or an element. */
function escape(text: string): string {
  return text
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}
