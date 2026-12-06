/**
 * The VS Code glue.
 *
 * Everything worth testing lives elsewhere: the grammar in `grammar.ts`, the
 * project in `project.ts`, the index in `index.ts`, the completion logic in
 * `complete.ts`. This file keeps the index up to date, translates a position
 * into an offset, and turns plain results into VS Code objects. When something
 * here goes wrong it is usually a wiring mistake, which is what a manual smoke
 * test is for.
 */

import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, relative } from 'node:path';

import * as vscode from 'vscode';

import { usageAt, citationAt } from './grammar.ts';
import { completionAt, completionsFor, pictureMarkup } from './complete.ts';
import { buildIndex, kindName, problems } from './index.ts';
import type { WorkspaceIndex } from './index.ts';
import { citationDocumentation } from './bib.ts';
import { findConfig, loadProject } from './project.ts';
import { groups, count } from './pictures.ts';
import { references } from './references.ts';
import { html as panelHtml } from './panel.ts';
import type { Project } from './project.ts';

/** A project, and the index of it. */
interface Entry {
  /** The absolute path of `xpaper.toml`. */
  configPath: string;
  /** The index of everything the document reaches. */
  index: WorkspaceIndex;
}

/** How the extension reads a file: the buffer if it is open, else the disk. */
function read(path: string): string | undefined {
  const open = vscode.workspace.textDocuments.find(
    (document) => document.uri.fsPath === path,
  );
  if (open !== undefined) {
    return open.getText();
  }

  try {
    return readFileSync(path, 'utf8');
  } catch {
    return undefined;
  }
}

/** A position in `text`, for a diagnostic or a definition. */
function positionOf(text: string, offset: number): vscode.Position {
  const before = text.slice(0, offset);
  const lineStart = before.lastIndexOf('\n') + 1;
  return new vscode.Position(before.split('\n').length - 1, offset - lineStart);
}

function rangeOf(text: string, start: number, end: number): vscode.Range {
  return new vscode.Range(positionOf(text, start), positionOf(text, end));
}

/** The index of the live project, and the diagnostics it produces. */
class Indexer {
  private entries: Entry[] = [];
  private readonly diagnostics =
    vscode.languages.createDiagnosticCollection('xpaper');
  private readonly reported = new Set<string>();
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** Rebuild every project of the workspace, and republish the diagnostics. */
  refresh(): void {
    this.entries = [];

    if (vscode.workspace.getConfiguration('xpaper').get<boolean>('enabled', true)) {
      for (const configPath of this.configs()) {
        const load = loadProject(configPath);

        if (load.ok) {
          this.entries.push({
            configPath,
            index: buildIndex(load.project, read),
          });
        } else if (!this.reported.has(configPath)) {
          // Once per session per project: a broken configuration would
          // otherwise complain on every save.
          this.reported.add(configPath);
          void vscode.window.showWarningMessage(`xpaper: ${load.error}`);
        }
      }
    }

    this.publish();
  }

  /** Rebuild soon, collapsing a burst of file events into one pass. */
  schedule(): void {
    if (this.timer !== undefined) {
      clearTimeout(this.timer);
    }
    this.timer = setTimeout(() => {
      this.timer = undefined;
      this.refresh();
    }, 250);
  }

  /** The project a document belongs to, by the longest matching root. */
  entryFor(document: vscode.TextDocument): Entry | undefined {
    const path = document.uri.fsPath;
    let best: Entry | undefined;

    for (const entry of this.entries) {
      const root = entry.index.project.root;
      if (
        (path === root || path.startsWith(`${root}/`)) &&
        (best === undefined || root.length > best.index.project.root.length)
      ) {
        best = entry;
      }
    }

    return best;
  }

  /** The index of the document's project. */
  indexFor(document: vscode.TextDocument): WorkspaceIndex | undefined {
    return this.entryFor(document)?.index;
  }

  /** The index of the project a command should act on. */
  indexForActive(): WorkspaceIndex | undefined {
    const project = this.projectForActive();

    return project === undefined
      ? undefined
      : this.entries.find((entry) => entry.index.project === project)?.index;
  }

  /**
   * The project a command should act on.
   *
   * The active file's project when it has one, and the only project of the
   * workspace when there is exactly one; anything else would be a guess about
   * which document a command meant.
   */
  projectForActive(): Project | undefined {
    const active = vscode.window.activeTextEditor?.document;
    if (active !== undefined) {
      const entry = this.entryFor(active);
      if (entry !== undefined) {
        return entry.index.project;
      }
    }

    return this.entries.length === 1 ? this.entries[0]?.index.project : undefined;
  }

  /** What the index found, for the reindex command. */
  summary(): string {
    if (this.entries.length === 0) {
      return 'xpaper: no project found in this workspace';
    }

    return this.entries
      .map((entry) => {
        const project = entry.index.project;
        const name = project.title.length > 0 ? project.title : project.root;
        const references = [...entry.index.references.values()].flat().length;
        const citations = [...entry.index.citations.values()].flat().length;
        return (
          `${name}: ${entry.index.definitions.size} labels, ` +
          `${references} references, ${citations} citations, ` +
          `${entry.index.bibOrder.length} bibliography keys`
        );
      })
      .join('; ');
  }

  /** Replace every diagnostic with what the index says now. */
  private publish(): void {
    this.diagnostics.clear();

    const configuration = vscode.workspace.getConfiguration('xpaper');
    const options = {
      unresolvedReferences: configuration.get<boolean>(
        'diagnostics.unresolvedReferences',
        true,
      ),
      unresolvedCitations: configuration.get<boolean>(
        'diagnostics.unresolvedCitations',
        true,
      ),
    };

    for (const entry of this.entries) {
      const byFile = new Map<string, vscode.Diagnostic[]>();

      for (const problem of problems(entry.index, options)) {
        const file = entry.index.byPath.get(problem.file);
        if (file === undefined) {
          continue;
        }

        const diagnostic = new vscode.Diagnostic(
          rangeOf(file.text, problem.start, problem.end),
          problem.message,
          vscode.DiagnosticSeverity.Warning,
        );
        diagnostic.source = 'xpaper';

        const existing = byFile.get(problem.file);
        if (existing === undefined) {
          byFile.set(problem.file, [diagnostic]);
        } else {
          existing.push(diagnostic);
        }
      }

      for (const [path, items] of byFile) {
        this.diagnostics.set(vscode.Uri.file(path), items);
      }
    }
  }

  /** The configuration files of this workspace, without repeats. */
  private configs(): string[] {
    const found = new Set<string>();

    const consider = (directory: string): void => {
      const config = findConfig(directory);
      if (config !== undefined) {
        found.add(config);
      }
    };

    for (const folder of vscode.workspace.workspaceFolders ?? []) {
      consider(folder.uri.fsPath);
    }

    // A project inside another folder is still a project.
    for (const document of vscode.workspace.textDocuments) {
      if (document.uri.scheme === 'file') {
        consider(dirname(document.uri.fsPath));
      }
    }

    return [...found];
  }

  dispose(): void {
    this.diagnostics.dispose();
  }
}

/** The index, so a provider can find what a document belongs to. */
let indexer: Indexer;

/** Where a drawing run writes what it is doing. */
let picturesOutput: vscode.OutputChannel;

/** The terminal the pictures watcher runs in, while it is running. */
let picturesTerminal: vscode.Terminal | undefined;

/** Which tab the panel is showing. */
type PanelView = 'pictures' | 'references';

/** The panel, when it is open: one window with a tab per subject. */
let panel: vscode.WebviewPanel | undefined;

/** Which tab the panel was last asked to show, so a re-render keeps it. */
let panelView: PanelView = 'pictures';

/**
 * Show the panel on a tab: the project's pictures, or its bibliography.
 *
 * A panel rather than a side bar: an author keeps it open beside the section, and
 * a panel can be closed without losing the editor's layout. Clicking a picture
 * inserts its reference at the cursor; clicking a work inserts its citation key;
 * the one link per card goes where the card says.
 *
 * Returns how many cards the tab put in the panel, which is what a caller --
 * including the real-editor test -- can check without looking at the window.
 */
function openPanel(view: PanelView): number {
  const index = indexer.indexForActive();
  if (index === undefined) {
    void vscode.window.showWarningMessage(
      'xpaper: open a file of the project whose references are wanted',
    );
    return 0;
  }

  panelView = view;

  if (panel === undefined) {
    panel = vscode.window.createWebviewPanel(
      'xpaper.gallery',
      'xpaper references',
      vscode.ViewColumn.Beside,
      {
        enableScripts: true,
        retainContextWhenHidden: true,
        localResourceRoots: [vscode.Uri.file(index.project.buildDir)],
      },
    );

    panel.onDidDispose(() => {
      panel = undefined;
    });

    panel.webview.onDidReceiveMessage(
      (message: { type?: string; label?: string; key?: string }) => {
        if (message.type === 'reveal' && typeof message.label === 'string') {
          void revealLabel(index, message.label);
        } else if (message.type === 'insert') {
          // A reference to a label, or a citation key: both land at the cursor.
          const text =
            typeof message.label === 'string'
              ? `@${message.label}`
              : typeof message.key === 'string'
                ? `[@${message.key}]`
                : undefined;
          if (text !== undefined) {
            void insertAtCursor(text);
          }
        }
      },
    );
  }

  const render = (): void => {
    if (panel === undefined) {
      return;
    }
    panel.title = `${index.project.title} references`;
    panel.webview.html = panelHtml({
      view: panelView,
      project: index.project.title,
      assets: {
        cspSource: panel.webview.cspSource,
        nonce: String(Math.random()).slice(2),
        imageUri: (image) =>
          panel === undefined
            ? image
            : panel.webview
                .asWebviewUri(
                  vscode.Uri.joinPath(vscode.Uri.file(index.project.buildDir), image),
                )
                .toString(),
      },
      references: references(index),
      groups: groups(index),
    });
  };

  render();
  panel.reveal(vscode.ViewColumn.Beside, true);

  return view === 'references' ? references(index).length : count(groups(index));
}

/** Put text where the cursor is. */
async function insertAtCursor(text: string): Promise<void> {
  const editor = vscode.window.activeTextEditor;
  if (editor === undefined) {
    void vscode.window.showWarningMessage('xpaper: open a section to insert into');
    return;
  }

  await editor.edit((edit) => edit.insert(editor.selection.active, text));
}

/**
 * Show the work cited under the cursor, on the panel's references tab.
 *
 * This is the way back from a citation: the panel finds a work and inserts its
 * key. The key is resolved from the document text the index was built from, so
 * it is the same reading of `[@...]` that completion, hover, and diagnostics
 * use.
 *
 * The page is asked to reveal the card rather than being handed a fresh
 * document, because a re-render would drop whatever the author had typed in the
 * search box.
 */
function findWork(): number {
  const editor = vscode.window.activeTextEditor;
  if (editor === undefined) {
    void vscode.window.showWarningMessage(
      'xpaper: put the cursor on a citation to find its work',
    );
    return 0;
  }

  const document = editor.document;
  const text = document.getText();
  const citation = citationAt(text, document.offsetAt(editor.selection.active));
  if (citation === undefined) {
    void vscode.window.showWarningMessage(
      'xpaper: put the cursor on a citation key such as [@hughes:00]',
    );
    return 0;
  }

  const shown = openPanel('references');
  if (panel === undefined) {
    return 0;
  }

  // The page has just been handed its document and may not have attached its
  // listener yet, so the ask is deferred by a moment.
  setTimeout(() => {
    void panel?.webview.postMessage({ type: 'reveal-key', key: citation.key });
  }, 100);

  return shown;
}

/** Show where a label is written. */
async function revealLabel(index: WorkspaceIndex, label: string): Promise<void> {
  const definition = index.definitions.get(label)?.[0];
  if (definition === undefined) {
    return;
  }

  const document = await vscode.workspace.openTextDocument(
    vscode.Uri.file(definition.file),
  );
  const position = document.positionAt(definition.start);
  await vscode.window.showTextDocument(document, {
    selection: new vscode.Range(position, position),
  });
}

/**
 * Keep the pictures fresh while writing, in a terminal.
 *
 * A terminal rather than a hidden process: this one runs until it is stopped,
 * and an author should be able to watch it and to interrupt it.
 */
function watchPictures(): void {
  const project = indexer.projectForActive();
  if (project === undefined) {
    void vscode.window.showWarningMessage(
      'xpaper: open a file of the project whose pictures are wanted',
    );
    return;
  }

  // One watcher per window. A second terminal would run a second `xpaper
  // pictures --watch` over the same project, and each one's pictures are a
  // change the other sees: the tool leaves the build directory out of its
  // watch, so this guard prevents duplicate watchers cleanly.
  if (picturesTerminal !== undefined) {
    picturesTerminal.show(true);
    void vscode.window.showInformationMessage(
      'xpaper: the pictures watcher is already running',
    );
    return;
  }

  const terminal = vscode.window.createTerminal({
    name: 'xpaper pictures',
    cwd: project.root,
  });
  picturesTerminal = terminal;
  terminal.show(true);
  terminal.sendText('xpaper pictures --watch');
}

/**
 * How large to draw a picture, as a multiple of the size it was rendered at.
 *
 * One is what the picture is; a pane is narrow and most equations are short, so
 * a little more than one is easier to read. A picture wider than the pane is
 * fitted to it whatever this says.
 */
function pictureScale(): number {
  const scale = vscode.workspace
    .getConfiguration('xpaper')
    .get<number>('pictures.scale', 1);

  return typeof scale === 'number' && Number.isFinite(scale) && scale > 0 ? scale : 1;
}

/**
 * Run `xpaper pictures`, which draws every labeled equation and figure.
 *
 * The extension does not do the drawing itself: an equation has to be typeset
 * with the project's own preamble, and a figure is the image the build already
 * made, so it is the tool's job.
 */
function drawPictures(): void {
  const project = indexer.projectForActive();
  if (project === undefined) {
    void vscode.window.showWarningMessage(
      'xpaper: open a file of the project whose pictures are wanted',
    );
    return;
  }

  picturesOutput.show(true);
  picturesOutput.appendLine(`xpaper pictures in ${project.root}`);

  void vscode.window.withProgress(
    {
      location: vscode.ProgressLocation.Notification,
      title: 'xpaper: drawing the pictures',
    },
    () =>
      new Promise<void>((done) => {
        const run = spawn('xpaper', ['pictures'], { cwd: project.root });

        run.stdout.on('data', (data: Buffer) => picturesOutput.append(data.toString()));
        run.stderr.on('data', (data: Buffer) => picturesOutput.append(data.toString()));

        run.on('error', (error) => {
          picturesOutput.appendLine(String(error));
          void vscode.window.showErrorMessage(
            `xpaper: could not run \`xpaper pictures\` (${error.message}); is xpaper on the PATH?`,
          );
          done();
        });

        run.on('close', (code) => {
          indexer.refresh();
          if (code === 0) {
            void vscode.window.showInformationMessage('xpaper: the pictures are drawn');
          } else {
            void vscode.window.showErrorMessage(
              `xpaper: drawing the pictures failed (exit ${code}); see the xpaper pictures output`,
            );
          }
          done();
        });
      }),
  );
}

export function activate(context: vscode.ExtensionContext): void {
  indexer = new Indexer();
  indexer.refresh();
  picturesOutput = vscode.window.createOutputChannel('xpaper pictures');

  const markdown = { language: 'markdown' } as const;

  const completions = vscode.languages.registerCompletionItemProvider(
    markdown,
    {
      provideCompletionItems(document, position) {
        const index = indexer.indexFor(document);
        if (index === undefined) {
          return undefined;
        }

        const text = document.getText();
        const request = completionAt(text, document.offsetAt(position));
        if (request === undefined) {
          return undefined;
        }

        const range = rangeOf(text, request.replace.start, request.replace.end);

        return completionsFor(
          request,
          index,
          document.uri.fsPath,
          pictureScale(),
        ).map(
          (item) => {
            const completion = new vscode.CompletionItem(
              item.label,
              vscode.CompletionItemKind.Reference,
            );
            completion.insertText = item.insertText;
            completion.detail = item.detail;
            const docs = new vscode.MarkdownString(item.documentation);
            // An equation's picture is named relative to the build directory,
            // which is where `xpaper pictures` writes it: without a base the
            // editor would look for it beside this extension. The HTML is what
            // carries the size the setting asks for, and a markdown image is
            // drawn at its own size instead.
            docs.baseUri = vscode.Uri.file(`${index.project.buildDir}/`);
            docs.supportHtml = true;
            completion.documentation = docs;
            completion.sortText = item.sortText;
            // The range is what an insertion replaces, so a key with a full
            // stop after it keeps the full stop.
            completion.range = range;
            return completion;
          },
        );
      },
    },
    // `#` is the trigger for a label attribute, because it is the last
    // character of `{#`: after a closing `$$` it offers `eq:`, and after a
    // heading it offers `sec:<slug>`. It also fires on a `#` that opens no
    // attribute, where nothing is offered.
    '@',
    '#',
  );

  const definitions = vscode.languages.registerDefinitionProvider(markdown, {
    provideDefinition(document, position) {
      const index = indexer.indexFor(document);
      if (index === undefined) {
        return undefined;
      }

      const usage = usageAt(document.getText(), document.offsetAt(position));
      if (usage === undefined || usage.kind !== 'reference') {
        return undefined;
      }

      const targets = index.definitions.get(usage.key) ?? [];
      return targets.map((target) => {
        const file = index.byPath.get(target.file);
        return new vscode.Location(
          vscode.Uri.file(target.file),
          file === undefined
            ? new vscode.Position(0, 0)
            : rangeOf(file.text, target.start, target.end),
        );
      });
    },
  });

  const hover = vscode.languages.registerHoverProvider(markdown, {
    provideHover(document, position) {
      const index = indexer.indexFor(document);
      if (index === undefined) {
        return undefined;
      }

      const usage = usageAt(document.getText(), document.offsetAt(position));
      if (usage === undefined) {
        return undefined;
      }

      if (usage.kind === 'citation') {
        const entry = index.bib.get(usage.key)?.[0];
        return entry === undefined
          ? undefined
          : new vscode.Hover(
              new vscode.MarkdownString(
                citationDocumentation(entry.entry, entry.file),
              ),
            );
      }

      const target = index.definitions.get(usage.key)?.[0];
      if (target === undefined) {
        return undefined;
      }

      const picture = pictureMarkup(
        index.project.pictures.get(target.label),
        target.label,
        pictureScale(),
      );
      const markdown = new vscode.MarkdownString(
        `**${kindName(target)}** \`${target.label}\`\n\n` +
          (picture === '' ? '' : `${picture}\n\n`) +
          (target.detail === undefined ? '' : `${target.detail}\n\n`) +
          `_file:${relative(index.project.root, target.file)}_`,
      );
      markdown.baseUri = vscode.Uri.file(`${index.project.buildDir}/`);
      markdown.supportHtml = true;
      return new vscode.Hover(markdown);
    },
  });

  const reindex = vscode.commands.registerCommand('xpaper.reindex', () => {
    indexer.refresh();
    void vscode.window.showInformationMessage(indexer.summary());
  });

  const draw = vscode.commands.registerCommand('xpaper.drawPictures', () =>
    drawPictures(),
  );

  const watch = vscode.commands.registerCommand('xpaper.watchPictures', () =>
    watchPictures(),
  );

  const openPictures = vscode.commands.registerCommand('xpaper.openGallery', () =>
    openPanel('pictures'),
  );

  const openBibliography = vscode.commands.registerCommand(
    'xpaper.openBibliography',
    () => openPanel('references'),
  );

  const find = vscode.commands.registerCommand('xpaper.findWork', () => findWork());

  const watcher = vscode.workspace.createFileSystemWatcher('**/*.{md,bib,toml}');
  watcher.onDidChange(() => indexer.schedule());
  watcher.onDidCreate(() => indexer.schedule());
  watcher.onDidDelete(() => indexer.schedule());

  const saved = vscode.workspace.onDidSaveTextDocument(() => indexer.schedule());
  const configuration = vscode.workspace.onDidChangeConfiguration(() =>
    indexer.schedule(),
  );

  // The watcher is over when its terminal is: closing it lets the command start
  // one again.
  const terminalClosed = vscode.window.onDidCloseTerminal((terminal) => {
    if (terminal === picturesTerminal) {
      picturesTerminal = undefined;
    }
  });

  context.subscriptions.push(
    indexer,
    picturesOutput,
    completions,
    definitions,
    hover,
    reindex,
    draw,
    watch,
    openPictures,
    openBibliography,
    find,
    watcher,
    saved,
    configuration,
    terminalClosed,
  );
}

export function deactivate(): void {
  // The subscriptions above are disposed by VS Code.
}
