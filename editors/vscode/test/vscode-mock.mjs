/**
 * The smallest stand-in for the `vscode` module that lets `activate()` run.
 *
 * The test suite cannot open an editor window, so this mock is how the wiring
 * is exercised: it records what was registered, and the shapes it returns are
 * the ones `@types/vscode` describes, which `tsc` checks. It is deliberately
 * not an emulator: the point is to catch a provider that returns nothing, a
 * range computed from the wrong offsets, or a diagnostic published for the
 * wrong file.
 *
 * Plain JavaScript, because a loader hook has to import it before TypeScript
 * stripping is in play for the test file itself.
 */

export const registered = {
  completion: undefined,
  definition: undefined,
  hover: undefined,
  commands: new Map(),
  diagnostics: undefined,
  messages: [],
  outputs: new Map(),
  terminals: new Map(),
  /** How many terminals have been created, however they are named. */
  terminalsCreated: 0,
  /** Handlers registered for a terminal closing. */
  terminalClosed: [],
  panels: [],
};

export class Position {
  constructor(line, character) {
    this.line = line;
    this.character = character;
  }
}

export class Range {
  constructor(start, end) {
    this.start = start;
    this.end = end;
  }
}

export class Location {
  constructor(uri, range) {
    this.uri = uri;
    this.range = range;
  }
}

export class MarkdownString {
  constructor(value) {
    this.value = value;
  }
}

export class Hover {
  constructor(contents) {
    this.contents = contents;
  }
}

export const CompletionItemKind = { Reference: 18 };

/** The columns a panel may open in: the real enum's two values are enough. */
export const ViewColumn = { Active: -1, Beside: -2 };

export class CompletionItem {
  constructor(label, kind) {
    this.label = label;
    this.kind = kind;
  }
}

export const DiagnosticSeverity = { Warning: 1 };

export class Diagnostic {
  constructor(range, message, severity) {
    this.range = range;
    this.message = message;
    this.severity = severity;
    this.source = undefined;
  }
}

export const Uri = {
  file(path) {
    return { fsPath: path, scheme: 'file', toString: () => `file://${path}` };
  },
  joinPath(uri, ...parts) {
    return Uri.file([uri.fsPath.replace(/\/$/, ''), ...parts].join('/'));
  },
};

/** What a webview panel records, so a test can look at what it was given. */
class WebviewPanel {
  constructor(viewType, title, column, options) {
    this.viewType = viewType;
    this.title = title;
    this.column = column;
    this.options = options;
    this.webview = {
      html: '',
      cspSource: 'vscode-resource:',
      asWebviewUri: (uri) => uri,
      onDidReceiveMessage: (handler) => {
        this.receive = handler;
        return { dispose() {} };
      },
      // What the panel sends down: a test can read it back.
      postMessage: (message) => {
        this.sent.push(message);
        return Promise.resolve(true);
      },
    };
    this.sent = [];
    registered.panels.push(this);
  }

  onDidDispose(handler) {
    this.disposed = handler;
    return { dispose() {} };
  }

  reveal() {}

  dispose() {
    this.disposed?.();
  }
}

const configuration = {
  get(key, fallback) {
    return configured[key] ?? fallback;
  },
};

export const configured = {};

class DiagnosticCollection {
  constructor() {
    this.entries = new Map();
  }
  clear() {
    this.entries.clear();
  }
  set(uri, diagnostics) {
    this.entries.set(uri.fsPath, diagnostics);
  }
  dispose() {
    this.entries.clear();
  }
}

export const workspace = {
  workspaceFolders: [],
  textDocuments: [],
  getConfiguration: () => configuration,
  createFileSystemWatcher: () => ({
    onDidChange: () => ({ dispose() {} }),
    onDidCreate: () => ({ dispose() {} }),
    onDidDelete: () => ({ dispose() {} }),
  }),
  onDidSaveTextDocument: () => ({ dispose() {} }),
  onDidChangeConfiguration: () => ({ dispose() {} }),
};

export const languages = {
  createDiagnosticCollection() {
    registered.diagnostics = new DiagnosticCollection();
    return registered.diagnostics;
  },
  registerCompletionItemProvider(selector, provider) {
    registered.completion = provider;
    return { dispose() {} };
  },
  registerDefinitionProvider(selector, provider) {
    registered.definition = provider;
    return { dispose() {} };
  },
  registerHoverProvider(selector, provider) {
    registered.hover = provider;
    return { dispose() {} };
  },
};

export const commands = {
  registerCommand(id, handler) {
    registered.commands.set(id, handler);
    return { dispose() {} };
  },
};

export const window = {
  activeTextEditor: undefined,
  showInformationMessage(message) {
    registered.messages.push(message);
    return Promise.resolve(undefined);
  },
  showWarningMessage(message) {
    registered.messages.push(message);
    return Promise.resolve(undefined);
  },
  showErrorMessage(message) {
    registered.messages.push(message);
    return Promise.resolve(undefined);
  },
  createWebviewPanel(viewType, title, column, options) {
    return new WebviewPanel(viewType, title, column, options);
  },
  createOutputChannel(name) {
    const written = [];
    registered.outputs.set(name, written);
    return {
      append: (text) => written.push(text),
      appendLine: (text) => written.push(`${text}\n`),
      show() {},
      dispose() {},
    };
  },
  withProgress(_options, task) {
    return task();
  },
  createTerminal(options) {
    registered.terminalsCreated += 1;
    const written = [];
    registered.terminals.set(options?.name ?? 'terminal', written);
    return {
      show() {},
      sendText: (text) => written.push(text),
      dispose() {},
    };
  },
  onDidCloseTerminal(handler) {
    registered.terminalClosed.push(handler);
    return { dispose() {} };
  },
};
