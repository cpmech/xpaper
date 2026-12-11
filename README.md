# xpaper

`xpaper` compiles research papers from Markdown (with LaTeX mathematics, cross-references, code listings, and BibTeX citations) into publication-ready PDFs for multiple journal profiles.

## Features

- **Pure-Rust Markdown-to-LaTeX writer:** converts numbered Markdown sections and appendices into LaTeX using only `pulldown-cmark` and built-in syntax extensions (no external Pandoc or Haskell toolchain required).
- **Embedded publisher profiles:** ships ready-to-compile templates, classes, styles, and BibTeX styles for:
  - `elsevier` (`cas-sc.cls`)
  - `mdpi` (`Definitions/mdpi.cls`, supporting `submit` and `accept` modes)
  - `springer` (`sn-jnl.cls`, single-file submission mode with flat figures and inlined macros)
  - `springer-final` (`springer-final.cls`, two-column final journal layout matching *Computational Mechanics*)
  - `wiley` (`USG.cls`)
- **Explicit multi-author metadata:** renders `[[authors]]` and `[[affiliations]]` cleanly in each publisher's native format directly from `xpaper.toml`.
- **Self-contained bibliography support:** reads `<project>/references.bib` first, falls back to `$XDG_DATA_HOME/xpaper/references.bib`, and extracts cited keys into a standalone `references.bib` with `xpaper bib-extract`.
- **Optional per-paper macros:** loads `<project>/macros.tex` when present (via `\input{macros.tex}` or inlined in single-file submission profiles like Springer).
- **Fast preview and figure tooling:** `xpaper section N` builds a single section (with `--fast` single-pass mode and cached `pdflatex` formats), `xpaper watch` rebuilds on save, and `xpaper pictures` renders equation and figure SVG thumbnails for editor integration.

## Installation

### Prerequisites

- Rust toolchain (`cargo`, edition 2024)
- TeX Live with `latexmk`, `pdflatex` (or `xelatex`), and `bibtex`
- `rsvg-convert` (`librsvg`) for converting SVG figures to PDF
- `pdftocairo` (`poppler-utils`) for `xpaper pictures`

**Arch Linux (`pacman`):**

```sh
sudo pacman -S \
  texlive-basic texlive-bin texlive-binextra \
  texlive-latex texlive-latexrecommended texlive-latexextra \
  texlive-fontsrecommended texlive-fontsextra \
  texlive-mathscience texlive-pictures texlive-plaingeneric \
  librsvg poppler
```

Optional: add `texlive-xetex` for `engine = "xelatex"`, add `texlive-bibtexextra biber` for `biblatex`, or install `texlive-meta librsvg poppler` for the full TeX Live collection.

**Ubuntu / Debian (`apt`):**

```sh
sudo apt update && sudo apt install -y \
  latexmk \
  texlive-latex-base texlive-latex-recommended texlive-latex-extra \
  texlive-fonts-recommended texlive-fonts-extra \
  texlive-science texlive-pictures \
  librsvg2-bin poppler-utils
```

Optional: add `texlive-xetex` for `engine = "xelatex"`, add `texlive-bibtex-extra biber` for `biblatex`, or install `texlive-full librsvg2-bin poppler-utils` for the full TeX Live distribution.

### Build and install

```sh
cargo build --release
cp target/release/xpaper ~/.local/bin/xpaper
```

(Adjust destination if `CARGO_TARGET_DIR` is customized in your environment.)

## Quick Start

Compile the bundled Elsevier example paper:

```sh
cd example
xpaper build
```

Or initialize a new paper repository:

```sh
xpaper init my-paper --journal elsevier
cd my-paper
xpaper discover
xpaper build
```

Optional user defaults:

- `~/.config/xpaper/author.toml` (or `$XDG_CONFIG_HOME/xpaper/author.toml`): default `[[authors]]` and `[[affiliations]]` blocks copied by `xpaper init`.
- `~/.local/share/xpaper/references.bib` (or `$XDG_DATA_HOME/xpaper/references.bib`): default BibTeX library staged by `xpaper build` and read by `xpaper bib-extract`. Pass `--local-bib` to use `<root>/references.bib` instead.

## Configuration (`xpaper.toml`)

```toml
[project]
title = "Comparative Analysis of Solvers"
short-title = "Solver Comparison"
abstract = "Concise summary of contributions."
keywords = ["numerical methods", "solvers"]

[[authors]]
name = "Ada M. Lovelace"
orcid = "0000-0001-2345-6789"
email = "a.lovelace@example.org"
affiliations = [1]
corresponding = true

[[affiliations]]
id = 1
department = "Department of Computing"
organization = "Example University"
city = "London"
state = "LDN"
postcode = "WC1E"
country = "United Kingdom"

[build]
engine = "pdflatex" # or "xelatex"

[paper]
journal = "elsevier" # elsevier | mdpi | springer | springer-final | wiley
appendix-from = 6    # numbered sections >= 6 enter the appendix environment
```

Additional `[paper]` options:

- `year = 2027` (publication/copyright year; defaults to current year + 1)
- `mdpi-journal = "applsci"` and `mdpi-status = "submit"` (`"submit"` or `"accept"`)
- `springer-style = "sn-mathphys-num"`, `springer-options = ["referee"]`, and `springer-journal = "Computational Mechanics"`
- `funding`, `data-availability`, `code-availability`, `author-contributions`, `ethics-approval`, `conflicts-of-interest`

## Project Layout

```text
my-paper/
  xpaper.toml           # project configuration
  01-introduction.md    # numbered Markdown sections in numeric order
  02-methodology.md
  06-appendix.md        # sections >= appendix-from become appendices
  macros.tex            # optional LaTeX macro definitions
  references.bib        # optional local BibTeX database (used only when `--local-bib` is passed)
  figures/              # SVG, PDF, PNG, JPEG images
  build/                # generated .tex, staged assets, logs, and intermediate files
  paper.pdf             # final compiled paper
```

## License

MIT — see [LICENSE](LICENSE).
