//! Finding the sections and appendices that make up a paper.
//!
//! A paper's sections are the numbered Markdown files at its root, in numeric
//! order (`10-` follows `9-`). Unnumbered files (`README.md`, `notes.md`) are
//! ignored, and `[paper] appendix-from` marks where appendices begin.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::config::Config;

/// A section file of a paper.
#[derive(Clone, Debug)]
pub struct Section {
    /// The Markdown source, relative to the project root.
    pub markdown: PathBuf,
    /// The generated `.tex` name, e.g. `05-introduction.tex`.
    pub tex_name: String,
    /// The number the file name carries, e.g. `5` for `05-introduction.md`.
    pub number: usize,
}

/// A discovered paper: main sections and optional appendices.
#[derive(Clone, Debug)]
pub struct Paper {
    /// The main sections, in numeric order.
    pub sections: Vec<Section>,
    /// The appendix sections, in numeric order.
    pub appendices: Vec<Section>,
}

/// The `.tex` file name for a Markdown file: `05-intro.md` -> `05-intro.tex`.
fn tex_name_for(path: &Path) -> Result<String> {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .with_context(|| format!("{} has no file name", path.display()))?;

    Ok(format!("{stem}.tex"))
}

/// Discover a paper's section and appendix files.
pub fn discover(root: &Path, config: &Config) -> Result<Paper> {
    let appendix_from = config.paper.appendix_from;

    let mut sections = Vec::new();
    let mut appendices = Vec::new();
    for (number, markdown) in numbered_markdown(root)? {
        let relative = markdown.strip_prefix(root).unwrap_or(&markdown);
        let section = Section {
            tex_name: tex_name_for(relative)?,
            markdown,
            number,
        };

        if appendix_from.is_some_and(|from| number >= from) {
            appendices.push(section);
        } else {
            sections.push(section);
        }
    }

    if sections.is_empty() {
        bail!(
            "a paper needs numbered sections at its root, like `01-introduction.md`; \
             {} has none",
            root.display()
        );
    }

    Ok(Paper {
        sections,
        appendices,
    })
}

/// The numbered Markdown files in a directory, by number and then name.
///
/// `05-introduction.md` is the fifth section; `README.md`, `sandbox.md` and the
/// rest are not numbered, so they are not part of the document. The number is
/// read as a number, so `10-` follows `9-` rather than `1-`.
fn numbered_markdown(dir: &Path) -> Result<Vec<(usize, PathBuf)>> {
    let mut out = Vec::new();

    for entry in std::fs::read_dir(dir)
        .with_context(|| format!("cannot read directory {}", dir.display()))?
    {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }

        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((number, rest)) = name.split_once('-') else {
            continue;
        };
        if rest.is_empty() || !name.ends_with(".md") {
            continue;
        }
        let Ok(number) = number.parse::<usize>() else {
            continue;
        };

        out.push((number, entry.path()));
    }

    out.sort();
    Ok(out)
}
