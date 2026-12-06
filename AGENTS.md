# AGENTS.md — Working on `xpaper`

Engineering guide for contributors and coding agents working on `xpaper`.

## Build, Test, and Lint

```sh
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
python3 -m unittest discover -s tools/tests
cd editors/vscode && npm run check && npm test && cd ../..
bash zscripts/check-american-english.bash --allow zscripts/american-english-allow.txt \
  --exclude "*.cls" --exclude "*.sty" --exclude "*.STY" --exclude "*.bst" \
  --exclude "journalnames.tex" --exclude "Cargo.lock" --exclude "package-lock.json" .
bash zscripts/check-no-book-leaks.bash
```

Notes:
- Keep all prose, comments, documentation, identifiers, and test fixtures in **American English**.
- `zscripts/check-no-book-leaks.bash` is a repository invariant in both local work and CI; keep every file, fixture, and commit message compliant.
- `tests/cli.rs` and `tests/config.rs` test engine orchestration using stubbed `latexmk` binaries when TeX Live is unavailable; `tests/springer.rs` runs a full `latexmk` compilation test automatically when `latexmk`, `rsvg-convert`, and `sn-jnl` dependencies (`manyfoot.sty`) are present.

## Architecture Map

- `src/main.rs`: CLI entry point (`discover`, `build`, `section`, `watch`, `pictures`, `init`, `bib-extract`, `clean`).
- `src/config.rs`: `xpaper.toml` schema (`Project`, `Author`, `Affiliation`, `Build`, `Paper`, `Engine`, `Citations`).
- `src/discover.rs`: Numeric section and appendix discovery from `<NN>-*.md`.
- `src/publishers.rs` & `assets/publishers/`: Embedded classes, templates, styles, and backmatter hooks for `elsevier`, `mdpi`, `springer`, and `wiley`.
- `src/paper.rs`: Paper and section-preview assembly, multi-author formatting, backmatter escaping, optional `macros.tex` injection, and single-file submission validation.
- `src/bib.rs`: Staged `references.bib` resolution (`<root>/references.bib` -> `$XDG_DATA_HOME/xpaper/references.bib` -> empty) and `bib-extract`.
- `src/init.rs`: `xpaper init` scaffolding (reading optional `$XDG_CONFIG_HOME/xpaper/author.toml`).
- `src/preprocess/` & `src/markdown/`: Pure-Rust preprocessing (`include=`, `lang=` wrappers, `.svg` -> `.pdf`) and Markdown-to-LaTeX renderer.
- `src/builder.rs`, `src/figures.rs`, `src/equations.rs`, `src/pictures.rs`, `src/watch.rs`: Format caching (`pdflatex -ini`), `latexmk` invocation, SVG conversion/cropping, and file watching.
- `editors/vscode/`: TypeScript/VS Code extension (`xpaper`) providing completions, reference diagnostics, and preview gallery.
