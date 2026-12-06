/**
 * The panel: one webview with the pictures on one tab and the bibliography on
 * the other.
 *
 * A completion list answers "what is the key of the thing I mean"; a panel
 * answers "which of these is the thing I mean", and that question is asked of
 * two different subjects -- an equation or a figure to refer to, and a work to
 * cite. One panel with two tabs rather than two panels: an author keeps it open
 * beside the section, and that is one window, not two. `html` is the document
 * the panel is given, and everything that decides what it says lives in
 * `pictures.ts` and `references.ts`, so this file is the shell and the page's
 * own behavior: the tabs, the search, and what a click posts back. It also
 * answers the one message the extension sends down -- `reveal-key`, which puts
 * a citation's work on screen -- because only the page knows what is rendered.
 */

import type { ReferencesItem, ReferencesView } from './references.ts';
import { card as referenceCard, view as referenceView } from './references.ts';
import type { GalleryAssets, GalleryGroup } from './pictures.ts';
import { kinds, kindTitle, grid as pictureGrid } from './pictures.ts';

/** One card counts as visible only when its tab is the chosen one. */
const CARD = '.view:not([hidden]) .card';

/** What the panel's document needs. */
export interface PanelAssets extends GalleryAssets {
  /** The webview's own resource source, for the policy. */
  cspSource: string;
  /** A one-use token for the script. */
  nonce: string;
}

/** What the panel shows, and which tab it opens on. */
export interface PanelOptions {
  /** The tab to open: the pictures, or the bibliography. */
  view: 'pictures' | 'references';
  /** The project's title, for the window and the page. */
  project: string;
  /** How to reach a picture the page shows. */
  assets: PanelAssets;
  /** Every work of the bibliography. */
  references: readonly ReferencesItem[];
  /** The pictures the project has drawn, grouped by section file. */
  groups: readonly GalleryGroup[];
}

/** The document the panel shows. */
export function html(options: PanelOptions): string {
  const { view, project, assets, references } = options;
  const groups = options.groups;
  const pictureCount = groups.reduce((total, group) => total + group.items.length, 0);
  const uncited = references.filter((item) => !item.cited).length;

  const kindButtons = kinds(groups)
    .map(
      (prefix) =>
        `<button class="kind" data-kind="${escape(prefix)}">${escape(
          kindTitle(prefix, groups),
        )}</button>`,
    )
    .join('');

  const viewButtons: { id: string; how: ReferencesView; label: string }[] = [
    { id: 'author', how: 'author', label: 'Author A–Z' },
    { id: 'year', how: 'year', label: 'Year' },
    { id: 'uncited', how: 'uncited', label: `Uncited (${uncited})` },
  ];

  // Both tabs are in the document, and the one that is not chosen is hidden:
  // switching costs nothing and needs no round trip to the extension host. With
  // scripts disabled the tabs cannot switch, so the page says which one it is on.
  const sections = (['pictures', 'references'] as const)
    .map((tab) => {
      const active = tab === view;
      const body =
        tab === 'pictures'
          ? pictureGrid(groups, assets)
          : viewButtons
              .map((button) =>
                referenceGrid(
                  references,
                  button.how,
                  button.id,
                  active && button.how === 'author',
                ),
              )
              .join('\n');
      const empty =
        tab === 'references'
          ? ''
          : '  <p class="empty">Nothing drawn yet: run “xpaper: Draw the equation and figure previews”.</p>';

      return `<div class="view" data-view="${tab}"${active ? '' : ' hidden'}>
${body}
${empty}
</div>`;
    })
    .join('\n');

  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src ${
    assets.cspSource
  } data:; style-src ${assets.cspSource} 'unsafe-inline'; script-src 'nonce-${
    assets.nonce
  }';">
<title>${escape(project)} references</title>
<style>
  :root { color-scheme: light dark; }
  [hidden] { display: none !important; }
  body {
    font-family: var(--vscode-font-family);
    font-size: var(--vscode-font-size);
    color: var(--vscode-foreground);
    background: var(--vscode-editor-background);
    margin: 0;
    padding: 0 1rem 3rem;
  }
  header {
    position: sticky;
    top: 0;
    z-index: 1;
    background: var(--vscode-editor-background);
    padding: 0.75rem 0 0.5rem;
    border-bottom: 1px solid var(--vscode-panel-border, rgba(128,128,128,0.35));
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }
  .tabs { display: flex; gap: 0.25rem; }
  .tab {
    font: inherit;
    color: var(--vscode-foreground);
    background: none;
    border: 1px solid transparent;
    border-bottom: 2px solid transparent;
    border-radius: 3px 3px 0 0;
    padding: 0.25rem 0.6rem;
    cursor: pointer;
    opacity: 0.75;
  }
  .tab[aria-selected="true"] {
    opacity: 1;
    border-bottom-color: var(--vscode-focusBorder, #007fd4);
  }
  input[type="search"] {
    flex: 1 1 14rem;
    padding: 0.3rem 0.5rem;
    color: var(--vscode-input-foreground);
    background: var(--vscode-input-background);
    border: 1px solid var(--vscode-input-border, transparent);
    border-radius: 3px;
  }
  button, .reveal {
    font: inherit;
    color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
    background: var(--vscode-button-secondaryBackground, transparent);
    border: 1px solid var(--vscode-panel-border, rgba(128,128,128,0.35));
    border-radius: 3px;
    padding: 0.2rem 0.5rem;
    cursor: pointer;
  }
  button.kind[aria-pressed="true"], button.order[aria-pressed="true"] {
    color: var(--vscode-button-foreground);
    background: var(--vscode-button-background);
  }
  .count { opacity: 0.6; font-weight: normal; font-size: 0.85em; }
  h2 {
    font-size: 0.95em;
    text-transform: none;
    margin: 1.5rem 0 0.5rem;
    opacity: 0.85;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
    gap: 0.75rem;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.5rem;
    border: 1px solid var(--vscode-panel-border, rgba(128,128,128,0.35));
    border-radius: 4px;
    background: var(--vscode-editorWidget-background, transparent);
    cursor: pointer;
  }
  .view[data-view="pictures"] .card { cursor: default; }
  .card:hover { border-color: var(--vscode-focusBorder, #007fd4); }
  .card.revealed {
    border-color: var(--vscode-focusBorder, #007fd4);
    box-shadow: 0 0 0 1px var(--vscode-focusBorder, #007fd4);
    scroll-margin-top: 5rem;
  }
  .card img {
    width: 100%;
    height: auto;
    background: #ffffff;
    border-radius: 2px;
    cursor: pointer;
  }
  .card .meta { display: flex; flex-direction: column; gap: 0.15rem; }
  .card code { font-family: var(--vscode-editor-font-family); font-size: 0.9em; }
  .card .title { font-weight: 600; }
  .card .line { opacity: 0.85; font-size: 0.9em; }
  .card .detail { opacity: 0.8; font-size: 0.9em; }
  .card .doi {
    color: var(--vscode-textLink-foreground);
    font-size: 0.85em;
    word-break: break-all;
  }
  .card .reveal {
    align-self: flex-start;
    font-size: 0.85em;
    border: none;
    background: none;
    padding: 0;
    color: var(--vscode-textLink-foreground);
    text-decoration: underline;
  }
  .empty { opacity: 0.7; }
  noscript { opacity: 0.7; font-size: 0.9em; }
</style>
</head>
<body>
<header>
  <div class="tabs" role="tablist">
    <button class="tab" role="tab" data-tab="pictures" aria-selected="${
      view === 'pictures'
    }">Pictures</button>
    <button class="tab" role="tab" data-tab="references" aria-selected="${
      view === 'references'
    }">References</button>
  </div>
  <input type="search" id="search" placeholder="Search keys, titles, authors, venues, years and DOIs" autofocus>
  <span id="orders">
    <button class="kind" data-kind="">All</button>
    ${kindButtons}
    ${viewButtons
      .map(
        (button) =>
          `<button class="order" data-order="${button.id}">${button.label}</button>`,
      )
      .join('')}
  </span>
  <span class="count" id="shown">${pictureCount}</span>
  <button id="refresh" title="Draw the pictures again, if they are stale">Refresh</button>
</header>
<noscript class="empty">Scripts are off: the tab that is showing is the only one, and search does nothing.</noscript>
${sections}
<script nonce="${assets.nonce}">
  const vscode = acquireVsCodeApi();
  const search = document.getElementById('search');
  const shown = document.getElementById('shown');
  const tabButtons = [...document.querySelectorAll('button.tab')];
  const kindButtons = [...document.querySelectorAll('button.kind')];
  const orderButtons = [...document.querySelectorAll('button.order')];
  const cards = [...document.querySelectorAll('.card')];
  const sections = [...document.querySelectorAll('.view')];
  let view = ${JSON.stringify(view)};
  let kind = '';
  let order = 'author';

  function apply() {
    const needle = search.value.trim().toLowerCase();
    let visible = 0;

    for (const card of cards) {
      const own = card.closest('.view').dataset.view;
      const filterable = card.dataset.kind !== undefined || card.dataset.cited !== undefined;
      const matches =
        own === view &&
        (!filterable ||
          (order !== 'uncited' || card.dataset.cited === 'false') &&
          (view !== 'pictures' || kind === '' || card.dataset.kind === kind)) &&
        (needle === '' || card.dataset.text.toLowerCase().includes(needle));
      card.hidden = !matches;
      if (matches) visible += 1;
    }

    // A heading whose cards are all filtered out is noise.
    for (const group of document.querySelectorAll('.group')) {
      const any = [...group.querySelectorAll('.card')].some((card) => !card.hidden);
      group.hidden = !any;
    }

    shown.textContent = visible;
  }

  function show(next) {
    view = next;
    for (const section of sections) {
      section.hidden = section.dataset.view !== view;
    }
    for (const button of tabButtons) {
      button.setAttribute('aria-selected', String(button.dataset.tab === view));
    }
    for (const button of kindButtons) {
      button.hidden = view !== 'pictures';
    }
    for (const button of orderButtons) {
      button.hidden = view !== 'references';
    }
    apply();
  }

  // The extension asks for this when a command is run on a citation: the work
  // is put on the tab that holds it, under no filter, and scrolled to. It is a
  // message rather than the fresh document a re-render would give, because a
  // re-render would drop whatever the author had typed in the search box.
  function goToKey(key) {
    const card = [...document.querySelectorAll('.view[data-view="references"] .card')]
      .find((candidate) => candidate.dataset.key === key);
    if (card === undefined) return;

    if (order !== 'author') {
      order = 'author';
      for (const button of orderButtons) {
        button.setAttribute('aria-pressed', String(button.dataset.order === 'author'));
      }
      const section = document.querySelector('.view[data-view="references"]');
      for (const group of section.querySelectorAll('.group')) {
        group.hidden = group.dataset.order !== 'author';
      }
    }
    if (search.value !== '') {
      search.value = '';
    }
    if (view !== 'references') {
      show('references');
      search.focus();
    } else {
      apply();
    }

    // The nearest block leaves a card that is already on screen where it is,
    // and the header is sticky, so the margin keeps it from being scrolled
    // under.
    card.scrollIntoView({ block: 'nearest' });
    card.classList.add('revealed');
    setTimeout(() => card.classList.remove('revealed'), 2500);
  }

  for (const button of tabButtons) {
    button.addEventListener('click', () => show(button.dataset.tab));
  }

  for (const button of kindButtons) {
    button.addEventListener('click', () => {
      kind = button.dataset.kind ?? '';
      for (const other of kindButtons) {
        other.setAttribute('aria-pressed', String(other === button));
      }
      apply();
    });
  }

  for (const button of orderButtons) {
    button.addEventListener('click', () => {
      order = button.dataset.order ?? 'author';
      for (const other of orderButtons) {
        other.setAttribute('aria-pressed', String(other === button));
      }
      const section = document.querySelector('.view[data-view="references"]');
      for (const group of section.querySelectorAll('.group')) {
        group.hidden = group.dataset.order !== order;
      }
      apply();
    });
  }

  search.addEventListener('input', apply);

  document.getElementById('refresh').addEventListener('click', () => {
    vscode.postMessage({ type: 'refresh' });
  });

  document.body.addEventListener('click', (event) => {
    const card = event.target.closest('.card');
    if (card === null) return;

    if (event.target.closest('.reveal') !== null) {
      vscode.postMessage({ type: 'reveal', label: card.dataset.label });
    } else if (event.target.closest('.doi') !== null) {
      return;
    } else if (card.dataset.key !== undefined) {
      vscode.postMessage({ type: 'insert', key: card.dataset.key });
    } else {
      vscode.postMessage({ type: 'insert', label: card.dataset.label });
    }
  });

  window.addEventListener('message', (event) => {
    if (event.data?.type === 'reveal-key' && typeof event.data.key === 'string') {
      goToKey(event.data.key);
    }
  });

  show(view);
</script>
</body>
</html>
`;
}

/** One order's grid of cards, so the tab can switch without a round trip. */
function referenceGrid(
  items: readonly ReferencesItem[],
  how: ReferencesView,
  id: string,
  active: boolean,
): string {
  const pages = referenceView(items, how);

  if (pages.length === 0) {
    return `<div class="group order" data-order="${escape(
      id,
    )}"${active && how === 'author' ? '' : ' hidden'}>
  <p class="empty">Nothing here.</p>
</div>`;
  }

  return pages
    .map(
      (page, index) =>
        `<section class="group order" data-order="${escape(
          id,
        )}" data-page="${index}" data-title="${escape(page.title)}"${
          active && how === 'author' ? '' : ' hidden'
        }>
  <h2>${escape(page.title)} <span class="count">${page.page.length}</span></h2>
  <div class="grid">
${page.page.map(referenceCard).join('\n')}
  </div>
</section>`,
    )
    .join('\n');
}

/** Text as it may sit inside an HTML attribute or an element. */
function escape(text: string): string {
  return text
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}
