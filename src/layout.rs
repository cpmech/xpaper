//! The layout `xpaper` assumes for a paper's own files.
//!
//! A paper names no paths in `xpaper.toml`: sections are the numbered Markdown
//! files at the root, figures live in `figures/`, bibliography entries live in
//! `references.bib`, and optional custom LaTeX macros live in `macros.tex`.

use std::path::PathBuf;

use crate::config::Sources;

/// The directory holding figures at the paper root.
pub const FIGURES: &str = "figures";

/// Optional per-paper custom LaTeX macro definitions beside `xpaper.toml`.
pub const MACROS: &str = "macros.tex";

/// Optional per-paper BibTeX file beside `xpaper.toml`.
pub const REFERENCES_BIB: &str = "references.bib";

/// biblatex's configuration. biblatex looks for it in the directory it runs in,
/// so a paper that has one has it copied into the build directory.
pub const BIBLATEX_CFG: &str = "biblatex.cfg";

/// The optional files a paper may own beside `xpaper.toml`.
pub fn assumed() -> Sources {
    Sources {
        if_present: vec![PathBuf::from(BIBLATEX_CFG), PathBuf::from(MACROS)],
    }
}
