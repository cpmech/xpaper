# xpaper User Reference

Compact command and configuration reference for daily writing.

## Commands

| Command | Purpose |
|---|---|
| `xpaper init [DIR] --journal NAME` | Scaffold a new paper (`elsevier`, `mdpi`, `springer`, `springer-final`, `wiley`) |
| `xpaper discover` | Print discovered sections and appendices |
| `xpaper build [--journal NAME] [--draft] [--tightlist] [--local-bib] [--clean] [--tex-only]` | Build `paper.pdf` beside `xpaper.toml` |
| `xpaper section N [--local-bib] [--fast] [--clean]` | Build one section preview as `section.pdf` |
| `xpaper watch [--section N] [--local-bib] [--fast]` | Rebuild on file save |
| `xpaper pictures [--equations \| --figures] [--local-bib] [--watch]` | Render equation/figure SVG previews under `build/` |
| `xpaper bib-extract [--local-bib] [--shared FILE] [-o FILE]` | Extract cited BibTeX entries into `references.bib` |
| `xpaper clean` | Remove `build/` |

Global flag: `-C <FILE>` / `--config <FILE>` (defaults to `xpaper.toml`).

## Outputs

- `paper.pdf`: full paper written beside `xpaper.toml`.
- `section.pdf`: single-section preview written beside `xpaper.toml`.
- `build/`: generated `.tex`, `.pre.md`, `commands.tex`, `listings-rust.tex`, `references.bib`, staged publisher assets, and engine logs.

## Markdown Dialect

- Headings: `# Heading {#sec:label}` (`#` maps to `\section`, `##` to `\subsection`, etc.; auto-labels use `sec:<slug>`).
- Equations: `$$ ... $$ {#eq:label}` creates a labeled `equation` environment.
- Cross-references: `@sec:label`, `@eq:label`, `@fig:label`, `@tbl:label` (`\cref`); capitalize prefix (`@Eq:label`) for `\Cref`, and append a second colon for panel sub-labels (`@Fig:plot:a` -> `\Cref{fig:plot}a` rendering `Figure 1a`).
- Figures: `![Caption](figures/plot.svg){#fig:plot width=60%}` (add `.wide` for two-column `figure*`; group two or more images in one paragraph followed by `{#fig:id .wide cols=2 caption="..."}` for multi-panel layouts). `.svg` assets are converted to `.pdf` automatically.
- Citations: `[@key]`, `[-@key]`, `[see @a, p. 3; @b]`.
- Code / Table transclusion: fenced blocks with `{include="path/file.tex" lang=tex-table caption="..." label="tbl:id"}` (use `lang=tex-table-wide` or `wide="true"` for two-column `table*`).
- Raw inline/block LaTeX: `` `\macro{arg}`{=latex} `` and ```` ```{=latex} ... ``` ````.

## Log Summary Utility

Inspect warnings, overfull boxes, and first errors in `build/paper.log`:

```sh
python3 tools/log-summary.py build/paper.log
```
