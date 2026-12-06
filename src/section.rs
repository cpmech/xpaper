//! Building one section of a paper on its own, for previewing while writing.
//!
//! Building a single section typesets the journal's template and that one
//! section into `section.pdf` in the project root, so a PDF viewer can keep
//! the file open while the text is edited.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::builder::{self, BuildOptions};
use crate::config::Config;
use crate::discover::{self, Section};

/// The name a section preview is written under, in the project root.
pub const PREVIEW_PDF: &str = "section.pdf";

/// The name the preview's document is built under, in the build directory.
///
/// Kept separate from `paper.tex` so a section preview does not overwrite the
/// full paper's `.aux` labels or cached pdfLaTeX format.
pub const PREVIEW_TEX: &str = "section.tex";

/// The section a number names, and whether it is an appendix.
///
/// The number is the one the file name carries: `03-general-matrix.md` is
/// section 3, whether it is a main section or an appendix -- appendices are
/// sections of the same paper, and `[paper] appendix-from` only says how they
/// are introduced.
fn by_number(
    sections: &[Section],
    appendices: &[Section],
    wanted: usize,
) -> Result<(Section, bool)> {
    if let Some(section) = sections.iter().find(|section| section.number == wanted) {
        return Ok((section.clone(), false));
    }

    if let Some(section) = appendices.iter().find(|section| section.number == wanted) {
        return Ok((section.clone(), true));
    }

    let names = sections
        .iter()
        .chain(appendices)
        .map(|section| {
            section
                .markdown
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(", ");

    bail!("this paper has no section {wanted}; it has {names}")
}

/// Build one section as a standalone PDF.
pub fn run(root: &Path, config: &Config, options: &BuildOptions, number: &str) -> Result<PathBuf> {
    let Ok(wanted) = number.trim().parse::<usize>() else {
        bail!(
            "{number:?} is not a section number: a paper's sections are numbered by \
             their files, so `3` is `03-...`"
        );
    };

    let paper = discover::discover(root, config)?;
    let (section, appendix) = by_number(&paper.sections, &paper.appendices, wanted)?;

    let build_dir = builder::resolve_build_dir(root, config, options)?;
    builder::prepare_build_dir(&build_dir, root, options.clean)?;

    let mut assembled = crate::paper::preview(
        root,
        config,
        &build_dir,
        options,
        &section,
        appendix,
        PREVIEW_TEX,
    )?;
    assembled.output = Some(PREVIEW_PDF.to_string());

    builder::finish(root, config, options, &build_dir, assembled)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A paper on disk with two sections and an appendix.
    fn paper(root: &Path) -> Config {
        for name in ["01-introduction.md", "02-method.md", "09-appendix-a.md"] {
            std::fs::write(root.join(name), "# A section\n").unwrap();
        }

        toml::from_str(
            "[project]\ntitle = [\"A Paper\"]\n\
             [[authors]]\nname = \"Ada Lovelace\"\n\
             [paper]\njournal = \"elsevier\"\nappendix-from = 9\n",
        )
        .unwrap()
    }

    #[test]
    fn a_number_names_a_section_or_an_appendix() {
        let dir = tempfile::tempdir().unwrap();
        let config = paper(dir.path());
        let paper = discover::discover(dir.path(), &config).unwrap();

        let (section, appendix) = by_number(&paper.sections, &paper.appendices, 2).unwrap();
        assert_eq!(section.tex_name, "02-method.tex");
        assert!(!appendix);

        // An appendix is a section of the same paper, and says that it is one.
        let (section, appendix) = by_number(&paper.sections, &paper.appendices, 9).unwrap();
        assert_eq!(section.tex_name, "09-appendix-a.tex");
        assert!(appendix);
    }

    #[test]
    fn a_number_that_names_nothing_says_what_there_is() {
        let dir = tempfile::tempdir().unwrap();
        let config = paper(dir.path());
        let paper = discover::discover(dir.path(), &config).unwrap();

        let error = format!(
            "{:#}",
            by_number(&paper.sections, &paper.appendices, 7).unwrap_err()
        );
        assert!(error.contains("no section 7"), "{error}");
        assert!(error.contains("01-introduction"), "{error}");
        assert!(error.contains("09-appendix-a"), "{error}");
    }
}
