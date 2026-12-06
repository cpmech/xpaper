# xpaper references

Complete, jump to, hover over, and diagnose references and citations in an
[xpaper](../../README.md) project. It activates when the workspace holds an
`xpaper.toml`, and it needs no configuration: the workspace layout already
names the sections and bibliography.

| Feature | Coverage |
|---|---|
| **Complete** | after `@`, inside `[@...]`, in `\cite{}` / `\ref{}`, `eq:` after `$$ {#`, and `sec:<heading-slug>` after `{#` on a heading |
| **Show** | rendered equation or figure preview in the completion item documentation and hover once `xpaper pictures` has run |
| **Jump** | Ctrl/Cmd-click or F12 on `@fig:plot`, `[@eq:energy]`, or `\ref{...}` to open its definition |
| **Browse** | open `xpaper: Open the picture gallery` and `xpaper: Open the bibliography` in a webview panel |
| **Diagnose** | warn about unresolved references and missing `.bib` entries |

## Settings

| Setting | Default | Description |
|---|---|---|
| `xpaper.enabled` | `true` | Index `xpaper` projects in this workspace |
| `xpaper.pictures.scale` | `1` | Scale multiplier for equation/figure previews in completion and hover panes |
| `xpaper.diagnostics.unresolvedReferences` | `true` | Warn about a reference that no label defines |
| `xpaper.diagnostics.unresolvedCitations` | `true` | Warn about a citation that no `.bib` entry defines |

## Commands

- `xpaper.reindex` (`xpaper: Rebuild the reference index`)
- `xpaper.drawPictures` (`xpaper: Draw the equation and figure previews`)
- `xpaper.watchPictures` (`xpaper: Keep the pictures fresh while writing`)
- `xpaper.openGallery` (`xpaper: Open the picture gallery`)
- `xpaper.openBibliography` (`xpaper: Open the bibliography`)
- `xpaper.findWork` (`xpaper: Find the work cited under the cursor`)

## Development and Verification

```sh
npm install
npm run check
npm test
npm run package
```

To run the real-editor smoke test against a paper workspace:

```sh
npm run test:editor -- /path/to/paper
```
