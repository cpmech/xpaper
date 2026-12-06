//! Rendering a document's equations as pictures, for the editor to show.
//!
//! A `@eq:` completion offers a label and a heading; these rendered equation
//! previews show the exact typeset equation beside its label. One document is
//! typeset from the project's own preamble -- so every macro and font is the
//! one the document itself uses, and nothing has to be re-derived -- with each
//! equation in a `preview` environment, which puts it on a page of its own,
//! cropped to its own size. `pdftocairo` turns each page into an SVG beside the
//! index the extension reads.
//!
//! What is written is a *preview*, not an edit: `build/` is already the
//! directory a build owns, and `watch` ignores it, so a service refreshing these
//! cannot make itself busy.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::builder::{self, BuildOptions};
use crate::config::Config;
use crate::discover;
use crate::pictures;

/// Where the pictures and their index live, inside the build directory.
pub const DIR: &str = "equations";

/// The index the editor reads, inside the build directory.
pub const INDEX: &str = "equations.toml";

/// The document the engine typesets to make the pictures.
const DOCUMENT: &str = "equations.tex";

/// One labeled display equation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equation {
    /// The label a reference names, e.g. `eq:helmholtz`.
    pub label: String,
    /// The mathematics alone, ready for a `preview` of its own.
    pub latex: String,
    /// The Markdown it was written in, relative to the project root.
    pub file: String,
}

/// Render every labeled equation of the project, and write the index.
///
/// Returns the index, which is the file the editor watches for.
pub fn run(root: &Path, config: &Config, options: &BuildOptions) -> Result<PathBuf> {
    let build_dir = builder::resolve_build_dir(root, config, options)?;

    // The generated LaTeX is what this reads, so assemble it first. That is the
    // conversion stage of a build, without an engine pass of its own.
    let tex_only = BuildOptions {
        tex_only: true,
        ..options.clone()
    };
    let assembled = builder::run(root, config, &tex_only)?;

    let text = std::fs::read_to_string(&assembled)
        .with_context(|| format!("cannot read {}", assembled.display()))?;
    let Some((preamble, _)) = builder::split_at_document(&text) else {
        bail!(
            "the assembled document {} has no `\\begin{{document}}`, so there is no \
             preamble to build an equation preview from",
            assembled.display()
        );
    };

    let equations = collect_document(root, config, &build_dir)?;
    let index_path = build_dir.join(INDEX);
    let previous = pictures::read_index(&index_path);
    let dir = build_dir.join(DIR);
    let labels: Vec<&str> = equations
        .iter()
        .map(|equation| equation.label.as_str())
        .collect();
    let names = pictures::picture_names(&labels);

    // What has to be typeset again: an equation whose digest moved, one whose
    // picture is gone, and one that was never rendered. The digest covers the
    // preamble, because a changed macro changes every picture made from it.
    let mut changed = Vec::new();
    let mut entries = Vec::new();

    for (position, equation) in equations.iter().enumerate() {
        let hash = digest(preamble, equation);
        let image = format!("{DIR}/{}", names[position]);
        let path = build_dir.join(&image);
        let known = previous
            .get(&equation.label)
            .filter(|entry| entry.hash == hash && path.is_file());

        if known.is_none() {
            changed.push((position, equation, path));
        }

        let (width, height) = known.map_or((0.0, 0.0), |entry| (entry.width, entry.height));
        entries.push(pictures::Entry {
            label: equation.label.clone(),
            file: equation.file.clone(),
            image,
            hash,
            width,
            height,
        });
    }

    if changed.is_empty() {
        println!("note: {} equation(s) already up to date", entries.len());
    } else {
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("cannot create {}", dir.display()))?;

        let document = build_dir.join(DOCUMENT);
        let equations_document = document_text(preamble, &equations);
        std::fs::write(&document, &equations_document.text)
            .with_context(|| format!("cannot write {}", document.display()))?;

        // One pass, and no bibliography tool: this document references nothing
        // and is not the project's, so it neither needs latexmk's convergence nor
        // may disturb the format cache that belongs to the project's document.
        println!("... typesetting {} equation(s) ...", entries.len());
        if let Err(error) = builder::run_engine_once(config, options, &build_dir, DOCUMENT) {
            // The index is not written, so the editor keeps the pictures it had;
            // what it cannot do is say which equation stopped the run, and one
            // equation half-typed is the ordinary way this happens.
            return Err(stopped_at(
                &build_dir,
                &equations_document,
                &equations,
                error,
            ));
        }

        let pdf = build_dir.join("equations.pdf");
        let workers = pictures::workers(changed.len());
        println!(
            "... cropping {} picture(s), {workers} at a time ...",
            changed.len()
        );
        let pdf = pdf.as_path();
        pictures::each(&changed, workers, |(position, _, svg)| {
            pictures::convert(pdf, position + 1, svg)
        })?;

        for entry in &mut entries {
            let path = build_dir.join(&entry.image);
            if let Some((width, height)) = pictures::picture_size(&path) {
                entry.width = width;
                entry.height = height;
            }
        }
        println!(
            "note: rendered {} of {} equation(s)",
            changed.len(),
            entries.len()
        );
    }

    let index = pictures::Index::new(builder::options_engine(config, options).name(), entries);
    pictures::write_index(&index_path, &index)?;

    Ok(index_path)
}

/// Every labeled equation the project's generated LaTeX holds, in document
/// order.
fn collect_document(root: &Path, config: &Config, build_dir: &Path) -> Result<Vec<Equation>> {
    let paper = discover::discover(root, config)?;
    let sources: Vec<(PathBuf, PathBuf)> = paper
        .sections
        .iter()
        .chain(paper.appendices.iter())
        .map(|section| (build_dir.join(&section.tex_name), section.markdown.clone()))
        .collect();

    let mut equations = Vec::new();

    for (tex, markdown) in sources {
        let text = std::fs::read_to_string(&tex)
            .with_context(|| format!("cannot read {}; run a build first", tex.display()))?;
        let file = markdown
            .strip_prefix(root)
            .unwrap_or(&markdown)
            .display()
            .to_string();

        for (label, latex) in collect(&text) {
            equations.push(Equation {
                label,
                latex,
                file: file.clone(),
            });
        }
    }

    Ok(equations)
}

/// The labeled display equations in one generated `.tex` file, in order.
///
/// The writer wraps each of them as `\begin{equation}\protect\phantomsection
/// \label{eq:...}...\end{equation}`, so this reads `xpaper`'s own output rather
/// than deriving the Markdown dialect a second time. Only `eq:` labels are
/// wanted: those are the ones a `@eq:` reference can name, and the only ones
/// the editor asks for a picture of.
pub fn collect(tex: &str) -> Vec<(String, String)> {
    const OPEN: &str = "\\begin{equation}";
    const CLOSE: &str = "\\end{equation}";

    let mut equations = Vec::new();
    let mut rest = tex;

    while let Some(start) = rest.find(OPEN) {
        let after = &rest[start + OPEN.len()..];
        let Some(end) = after.find(CLOSE) else {
            break;
        };
        let body = &after[..end];

        if let Some(label) = label_of(body)
            && label.starts_with("eq:")
        {
            equations.push((label.to_string(), math_of(body).trim().to_string()));
        }

        rest = &after[end + CLOSE.len()..];
    }

    equations
}

/// The label the writer put inside an equation environment, when there is one.
fn label_of(body: &str) -> Option<&str> {
    let at = body.find("\\label{")?;
    let rest = &body[at + "\\label{".len()..];
    let end = rest.find('}')?;
    Some(&rest[..end])
}

/// The mathematics, with the label command left behind.
///
/// What is typeset is the mathematics alone, not the environment: the equations
/// document numbers nothing, so a number taken from it would be a number the
/// document does not have.
fn math_of(body: &str) -> &str {
    let Some(at) = body.find("\\label{") else {
        return body;
    };
    let rest = &body[at + "\\label{".len()..];
    match rest.find('}') {
        Some(end) => &rest[end + 1..],
        None => body,
    }
}

/// The document the engine typesets.
///
/// The project's preamble comes first, unchanged, so that everything the
/// equations are written with is available to them. `tightpage` then crops each
/// `preview` to its own content, which is what makes one page one equation.
fn document_text(preamble: &str, equations: &[Equation]) -> EquationsDocument {
    let mut document = EquationsDocument {
        text: String::with_capacity(preamble.len() + equations.len() * 110),
        starts: Vec::with_capacity(equations.len()),
        line: 1,
    };

    document.push(preamble);
    document.push("\\usepackage[active,tightpage]{preview}\n");
    document.push("\\setlength\\PreviewBorder{2pt}\n");
    document.push("\\begin{document}\n");

    for equation in equations {
        // Where this preview begins, so that the line an engine stops at can be
        // traced back to the equation it stopped in.
        document.starts.push(document.line);
        document.push("\\begin{preview}\n");
        document.push(&mathematics(&equation.latex));
        document.push("\\end{preview}\n");
    }

    document.push("\\end{document}\n");
    document
}

/// The document the engine typesets, and where each equation sits in it.
struct EquationsDocument {
    /// The LaTeX itself.
    text: String,
    /// The line each preview starts at, one per equation, in the same order.
    starts: Vec<usize>,
    /// The line the next text will start on, counting from one.
    line: usize,
}

impl EquationsDocument {
    /// Add text, keeping count of the line the next one will start on.
    fn push(&mut self, text: &str) {
        self.text.push_str(text);
        self.line += text.matches('\n').count();
    }

    /// The equation a line of the document belongs to.
    ///
    /// The last preview that starts at or before the line: an error inside a body
    /// belongs to the preview holding it.
    fn equation_at(&self, line: usize) -> Option<usize> {
        self.starts.iter().rposition(|start| *start <= line)
    }
}

/// Environments that only exist in display mathematics.
///
/// A body holding one cannot be set as inline mathematics, so it takes the
/// full-width form rather than failing to build.
const DISPLAY_ONLY: &[&str] = &[
    "split", "multline", "gather", "align", "alignat", "flalign", "eqnarray",
];

/// One equation as a box the size of the equation.
///
/// What the writer put inside the `equation` environment was already
/// mathematics, and a `preview` is a paragraph, so it needs delimiters. Inline
/// mathematics is the point: its box is the mathematics' own size, so a picture
/// of `\xi - k\nabla^2\xi = a` is a picture of that equation rather than of a
/// whole line with the equation somewhere in the middle of it. `\displaystyle`
/// keeps the appearance of display mathematics, where the equation is set -- the
/// limits above a sum, the fractions at their full size.
///
/// A body carrying a display-only environment keeps `\[...\]`, which is a line
/// wide: correct, and wider than it needs to be.
fn mathematics(latex: &str) -> String {
    let display_only = DISPLAY_ONLY.iter().any(|env| {
        latex.contains(&format!("\\begin{{{env}}}"))
            || latex.contains(&format!("\\begin{{{env}*}}"))
    });

    if display_only {
        format!("\\[\n{latex}\n\\]\n")
    } else {
        format!("$\\displaystyle {latex}$\n")
    }
}

/// A digest of everything one picture is made of.
///
/// The preamble is half of it: an equation is unchanged, but a macro it uses may
/// not be, and then the picture has to be made again.
fn digest(preamble: &str, equation: &Equation) -> String {
    pictures::hash(&[preamble.as_bytes(), equation.latex.as_bytes()])
}

/// The failure to report when the engine would not typeset the equations.
///
/// `-file-line-error` puts the line of the file it stopped in at the front of the
/// message, and the document is `xpaper`'s own, so the line names the equation
/// -- which is what an author needs to hear, since the usual cause is an
/// equation typed half way through.
fn stopped_at(
    build_dir: &Path,
    document: &EquationsDocument,
    equations: &[Equation],
    error: anyhow::Error,
) -> anyhow::Error {
    let log = build_dir.join("equations.log");

    let named = stopped_line(&log)
        .and_then(|line| document.equation_at(line))
        .and_then(|position| equations.get(position));

    let Some(equation) = named else {
        return error;
    };

    anyhow::anyhow!(
        "the equation `{}` ({}) did not typeset, and the pictures are the ones from \
         the last run (see {}):{}",
        equation.label,
        equation.file,
        log.display(),
        builder::explain(&log)
    )
}

/// The line the engine stopped at, from the log it wrote.
fn stopped_line(log: &Path) -> Option<usize> {
    let text = std::fs::read_to_string(log).ok()?;

    for line in text.lines() {
        let Some(at) = line.find(DOCUMENT) else {
            continue;
        };
        let rest = &line[at + DOCUMENT.len()..];
        let Some(rest) = rest.strip_prefix(':') else {
            continue;
        };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();

        if let Ok(number) = digits.parse() {
            return Some(number);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn equation(label: &str, latex: &str) -> Equation {
        Equation {
            label: label.to_string(),
            latex: latex.to_string(),
            file: "01-intro.md".to_string(),
        }
    }

    #[test]
    fn an_equation_is_read_from_the_writers_own_output() {
        // Exactly what the writer emits for `$$e = mc^2$${#eq:energy}`, and for
        // an equation it numbered without a label.
        let tex = "\\begin{equation}\\protect\\phantomsection\\label{eq:energy}e = mc^2\\end{equation}\n\
                   \\begin{equation}1 + 1 = 2\\end{equation}\n\
                   \\begin{equation}\\protect\\phantomsection\\label{sec:not-an-equation}x\\end{equation}";

        assert_eq!(
            collect(tex),
            vec![("eq:energy".to_string(), "e = mc^2".to_string())]
        );
    }

    #[test]
    fn the_mathematics_is_what_follows_the_label() {
        // The environment's own number is not wanted: an equation previewed
        // alone would take its number from a document that numbers nothing.
        let tex = "\\begin{equation}\\protect\\phantomsection\\label{eq:x}\\frac{a}{b} + c\\end{equation}";
        let collected = collect(tex);

        assert_eq!(collected[0].1, "\\frac{a}{b} + c");
    }

    #[test]
    fn one_preview_holds_one_equation_in_order() {
        let equations = vec![equation("eq:a", "a"), equation("eq:b", "b")];
        let document = document_text("\\documentclass{article}\n", &equations);
        let text = &document.text;

        assert_eq!(text.matches("\\begin{preview}").count(), 2);
        assert_eq!(text.matches("\\end{preview}").count(), 2);
        // The document's order is what names the pages: page N is equation N.
        let first = text
            .find("\\begin{preview}\n$\\displaystyle a$")
            .expect("the first");
        let second = text
            .find("\\begin{preview}\n$\\displaystyle b$")
            .expect("the second");
        assert!(first < second, "the document keeps the document's order");
        assert!(text.contains("\\usepackage[active,tightpage]{preview}"));
        assert!(text.starts_with("\\documentclass{article}"));
        assert!(text.ends_with("\\end{document}\n"));
    }

    #[test]
    fn the_line_the_engine_stopped_at_names_an_equation() {
        // A one-line preamble, then `preview`, `PreviewBorder` and
        // `\begin{document}`: the first preview is on line five and its body on
        // line seven, and the second preview starts on line eight.
        let equations = vec![equation("eq:a", "a"), equation("eq:b", "b")];
        let document = document_text("\\documentclass{article}\n", &equations);

        assert_eq!(document.starts, vec![5, 8]);
        assert_eq!(document.equation_at(5), Some(0));
        assert_eq!(document.equation_at(7), Some(0), "a line inside the body");
        assert_eq!(document.equation_at(8), Some(1));
        assert_eq!(document.equation_at(99), Some(1), "past the last preview");
        assert_eq!(document.equation_at(4), None, "the preamble is no equation");
    }

    #[test]
    fn the_log_names_the_line_the_engine_stopped_at() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("equations.log");
        std::fs::write(
            &log,
            "This is XeTeX\n(./equations.tex\n./equations.tex:42: Undefined control sequence.\nl.42 \\foo\n",
        )
        .unwrap();

        assert_eq!(stopped_line(&log), Some(42));

        // A log that names no line is no failure to report, and neither is a log
        // that is not there.
        std::fs::write(&log, "no line here\n").unwrap();
        assert_eq!(stopped_line(&log), None);
        assert_eq!(stopped_line(&dir.path().join("missing.log")), None);
    }

    #[test]
    fn an_equation_is_a_box_the_size_of_the_equation() {
        // Inline mathematics, so that a picture is the equation rather than a
        // line with the equation somewhere in the middle of it, and
        // `\displaystyle` for the appearance the equation has on the page.
        assert_eq!(mathematics("e = mc^2"), "$\\displaystyle e = mc^2$\n");
    }

    #[test]
    fn a_body_that_needs_display_mathematics_keeps_it() {
        // `split` cannot be set inline, so this one is a line wide: correct, and
        // wider than it needs to be.
        let body = "\\begin{split}a &= b \\\\ c &= d\\end{split}";

        assert!(mathematics(body).starts_with("\\["));
        assert!(!mathematics(body).contains("\\displaystyle"));
    }

    #[test]
    fn a_changed_equation_changes_the_digest_and_a_changed_preamble_too() {
        let first = equation("eq:x", "x + 1");
        let second = equation("eq:x", "x + 2");

        assert_ne!(
            digest("\\newcommand{\\a}{1}", &first),
            digest("\\newcommand{\\a}{1}", &second)
        );
        assert_ne!(
            digest("\\newcommand{\\a}{1}", &first),
            digest("\\newcommand{\\a}{2}", &first)
        );
        assert_eq!(digest("p", &first), digest("p", &first));
    }
}
