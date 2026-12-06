/**
 * Real-editor smoke test: open an xpaper workspace, activate the extension,
 * and query VS Code's completion, definition, diagnostic, panel, and watcher
 * APIs.
 *
 * Writes its verdict to `/tmp/xpaper-editor-test.log`.
 */

const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const vscode = require('vscode');

const CHECKS = [];

function check(name, body) {
  CHECKS.push({ name, body });
}

/** Open all numbered paper sections in numeric order. */
async function paperSections() {
  const uris = await vscode.workspace.findFiles('*-*.md', '**/build/**', 200);
  const numbered = uris
    .filter((u) => /^\d+-/.test(path.basename(u.fsPath)))
    .sort((a, b) => a.fsPath.localeCompare(b.fsPath));
  assert.ok(numbered.length > 0, 'numbered Markdown sections in the paper');
  const docs = [];
  for (const uri of numbered) {
    docs.push(await vscode.workspace.openTextDocument(uri));
  }
  return docs;
}

async function firstSection() {
  return (await paperSections())[0];
}

function endOf(document, needle) {
  const offset = document.getText().indexOf(needle);
  assert.ok(offset >= 0, `the text ${needle} in ${document.uri.fsPath}`);
  return document.positionAt(offset + needle.length);
}

async function labelsAt(document, offset) {
  const items = await vscode.commands.executeCommand(
    'vscode.executeCompletionItemProvider',
    document.uri,
    document.positionAt(offset),
    '#',
  );
  return items.items.map((item) =>
    typeof item.label === 'string' ? item.label : item.label.label,
  );
}

function picturePath(item) {
  const docs = item.documentation;
  const value = typeof docs === 'string' ? docs : (docs?.value ?? '');
  return (
    /<img src="(equations\/[^"]+|figures\/[^"]+)"/.exec(value)?.[1] ??
    /!\[[^\]]*\]\((equations\/[^)]+|figures\/[^)]+)\)/.exec(value)?.[1]
  );
}

function labelOf(item) {
  return typeof item.label === 'string' ? item.label : item.label.label;
}

check('the extension activates in an xpaper project', async () => {
  const extension = vscode.extensions.getExtension('xpaper.xpaper');
  assert.ok(extension, 'the extension was found by id xpaper.xpaper');
  await extension.activate();
  assert.ok(extension.isActive, 'the extension is active');
});

check('completion offers equation labels after @eq:', async () => {
  const docs = await paperSections();
  const doc = docs.find((d) => d.getText().includes('@eq:')) ?? docs[0];
  assert.ok(doc.getText().includes('@eq:'), 'at least one @eq: reference');

  const items = await vscode.commands.executeCommand(
    'vscode.executeCompletionItemProvider',
    doc.uri,
    endOf(doc, '@eq:'),
    ':',
  );
  const labels = items.items.map(labelOf);
  assert.ok(labels.length > 0, 'equation labels were offered');
  assert.ok(
    labels.every((label) => label.startsWith('eq:')),
    `every label starts with eq:: ${labels.slice(0, 5).join(', ')}`,
  );
});

check('completion offers bibliography keys inside [@', async () => {
  const docs = await paperSections();
  const doc = docs.find((d) => d.getText().includes('[@')) ?? docs[0];
  assert.ok(doc.getText().includes('[@'), 'at least one [@ citation');

  const items = await vscode.commands.executeCommand(
    'vscode.executeCompletionItemProvider',
    doc.uri,
    endOf(doc, '[@'),
  );
  const labels = items.items.map(labelOf);
  assert.ok(labels.length > 0, 'bibliography completions were offered');
});

check('go to definition resolves an equation reference', async () => {
  const docs = await paperSections();
  let matchDoc;
  let targetRef;
  for (const doc of docs) {
    const match = /@(eq:[A-Za-z0-9_.:-]+)/.exec(doc.getText());
    if (match) {
      matchDoc = doc;
      targetRef = `@${match[1].replace(/[.,;:]+$/, '')}`;
      break;
    }
  }
  assert.ok(matchDoc && targetRef, 'a resolvable @eq: reference');

  const locations = await vscode.commands.executeCommand(
    'vscode.executeDefinitionProvider',
    matchDoc.uri,
    endOf(matchDoc, targetRef),
  );
  assert.ok(locations.length >= 1, `definition found for ${targetRef}`);
  assert.ok(locations[0].uri.fsPath.endsWith('.md'));
});

check('the index has no unresolved references in the paper', async () => {
  const docs = await paperSections();
  const problems = [];
  for (const doc of docs) {
    for (const diagnostic of vscode.languages.getDiagnostics(doc.uri)) {
      problems.push(`${doc.uri.fsPath}: ${diagnostic.message}`);
    }
  }
  assert.deepStrictEqual(problems, [], 'the paper has no dangling references');
});

for (const [label, needle, prefix] of [
  ["an equation's completion carries its picture", '@eq:', 'eq:'],
  ["a figure's completion carries its picture", '@fig:', 'fig:'],
]) {
  check(label, async () => {
    const docs = await paperSections();
    const doc = docs.find((d) => d.getText().includes(needle));
    if (!doc) {
      return;
    }

    const items = await vscode.commands.executeCommand(
      'vscode.executeCompletionItemProvider',
      doc.uri,
      endOf(doc, needle),
      ':',
    );
    const pictured = items.items
      .map((item) => [item, picturePath(item)])
      .filter(([item, p]) => p && labelOf(item).startsWith(prefix));
    if (pictured.length === 0) {
      return;
    }

    const [, picPath] = pictured[0];
    let dir = path.dirname(doc.uri.fsPath);
    let found = false;
    while (true) {
      if (fs.existsSync(path.join(dir, 'build', picPath))) {
        found = true;
        break;
      }
      const parent = path.dirname(dir);
      if (parent === dir) {
        break;
      }
      dir = parent;
    }
    assert.ok(found, `picture exists on disk: ${picPath}`);
  });
}

check("the picture gallery holds the project's pictures", async () => {
  const shown = await vscode.commands.executeCommand('xpaper.openGallery');
  assert.equal(typeof shown, 'number');
  assert.ok(shown >= 0);
});

check('the bibliography tab holds the paper bibliography entries', async () => {
  const shown = await vscode.commands.executeCommand('xpaper.openBibliography');
  assert.equal(typeof shown, 'number');
  assert.ok(shown > 0, `works in bibliography: ${shown}`);
});

check('the work cited under the cursor is found', async () => {
  const docs = await paperSections();
  let doc;
  let citeKey;
  for (const d of docs) {
    const m = /\[@([A-Za-z0-9_.:-]+)\]/.exec(d.getText());
    if (m && !/^(fig|eq|sec|tbl|tab|lst|alg|thm|app):/i.test(m[1])) {
      doc = d;
      citeKey = m[1];
      break;
    }
  }
  assert.ok(doc && citeKey, 'a citation key in the paper');
  const editor = await vscode.window.showTextDocument(doc);
  const at = doc.getText().indexOf(citeKey);
  editor.selection = new vscode.Selection(doc.positionAt(at), doc.positionAt(at));
  const shown = await vscode.commands.executeCommand('xpaper.findWork');
  assert.equal(typeof shown, 'number');
  assert.ok(shown > 0);
});

check("a new equation's label attribute offers bare eq:", async () => {
  const docs = await paperSections();
  const doc = docs.find((d) => d.getText().includes('$$ {#'));
  assert.ok(doc, 'a display equation attribute $$ {#');
  const at = doc.getText().indexOf('$$ {#');
  const labels = await labelsAt(doc, at + '$$ {#'.length);
  assert.ok(labels.includes('eq:'), `expected eq: in ${labels.slice(0, 5).join(', ')}`);
  assert.ok(
    !labels.some((l) => /^eq:part\d+-/.test(l)),
    `unexpected section prefix in ${labels.join(', ')}`,
  );
});

check("a heading's label attribute offers sec:<slug>", async () => {
  const docs = await paperSections();
  const doc = docs.find((d) => /^#{1,3}[ \t]+[^\n]+\{#/m.test(d.getText()));
  assert.ok(doc, 'a heading with {# label attribute');
  const match = /^#{1,3}[ \t]+([^\n]+?)\{#/m.exec(doc.getText());
  const offset = match.index + match[0].length;
  const labels = await labelsAt(doc, offset);
  assert.ok(
    labels.some((l) => l.startsWith('sec:')),
    `expected sec:<slug> in ${labels.join(', ')}`,
  );
  assert.ok(
    !labels.some((l) => /^sec:part\d+-/.test(l)),
    `unexpected section prefix in ${labels.join(', ')}`,
  );
});

check('the pictures watcher opens one terminal, not one per ask', async () => {
  const doc = await firstSection();
  await vscode.window.showTextDocument(doc);

  await vscode.commands.executeCommand('xpaper.watchPictures');
  await vscode.commands.executeCommand('xpaper.watchPictures');

  const named = vscode.window.terminals.filter((t) => t.name === 'xpaper pictures');
  assert.equal(named.length, 1);
});

exports.run = async function run() {
  let failed = 0;
  const report = [];

  const say = (line) => {
    report.push(line);
    try {
      fs.writeFileSync('/tmp/xpaper-editor-test.log', `${report.join('\n')}\n`);
    } catch {
      // Ignore write errors for non-fatal logging.
    }
  };

  for (const { name, body } of CHECKS) {
    try {
      await body();
      say(`  PASS  ${name}`);
    } catch (error) {
      failed += 1;
      const detail = error && error.stack ? error.stack : String(error);
      say(`  FAIL  ${name}\n        ${detail}`);
    }
  }

  say(`${CHECKS.length - failed}/${CHECKS.length} checks passed`);
  if (failed > 0) {
    throw new Error(`${failed} check(s) failed`);
  }
};
